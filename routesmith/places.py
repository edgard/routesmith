"""Resolve a selected OSM stop to a native Komoot place without moving a track point."""

import math
from dataclasses import asdict
from typing import Protocol, runtime_checkable

import shapely as sh

from . import maps
from .ai import _safe
from .anchors import Anchor, _gap, _single_visit, warned
from .cache import Cache
from .claims import title_key
from .geometry import _distance
from .models import Detail, Place, Point, Stop


@runtime_checkable
class PlacePort(Protocol):
    def place_tile(self, layer: int, x: int, y: int) -> list[Place]: ...
    def place(self, ref: str) -> Place: ...


# Planner layer and card category are distinct. Unknown types stay custom notes.
_TYPES = {
    "bicycle_repair_station": (23, {245}),
    "bicycle": (23, {6}),
    "bakery": (5, {80}),
    "restaurant": (5, {40, 41}),
    "cafe": (5, {40, 41}),
    "supermarket": (21, {89}),
    "convenience": (21, {83}),
    "shelter": (24, {178}),
    "toilets": (16, {73}),
    "drinking_water": (15, {164}),
    "station": (13, {219}),
    "park": (6, {49}),
    "fort": (4, {18}),
    "viewpoint": (3, {14}),
}
NATIVE_CATEGORIES = {
    kind: frozenset(codes) for kind, (_, codes) in _TYPES.items() if kind in maps.FACILITIES
}
SERVICE_CATEGORIES = frozenset().union(*NATIVE_CATEGORIES.values())


def tile(point: Point) -> tuple[int, int]:
    lat, lon = point
    return (
        math.floor((lon + 180) / 360 * 16384),
        math.floor((1 - math.asinh(math.tan(math.radians(lat))) / math.pi) * 8192),
    )


def _tiles(point: Point) -> list[tuple[int, int]]:
    """Include both sides of any tile boundary within the 25 m matching radius."""
    lat, lon = point
    if abs(lat) > 85:
        return []
    dy = 25 / 111000
    dx = dy / math.cos(math.radians(lat))
    return sorted(
        {tile((lat + a, (lon + b + 180) % 360 - 180)) for a in (-dy, dy) for b in (-dx, dx)}
    )


def fits(detail: Detail, stop: Stop, place: Place) -> bool:
    return (
        len(detail.track) == 1
        and 0 < stop.index < len(detail.track[0]) - 1
        and _distance(stop.location, place.point) <= 25
        and _distance(detail.track[0][stop.index], place.point) <= 25
        and _single_visit(detail.track, place.point, radius_m=25)
        and not any(s.index != stop.index and s.reference == place.reference for s in detail.stops)
    )


class NativePlaces:
    """Optional discovery. An unavailable tile cannot turn into a guessed native ID."""

    def __init__(self, cache: Cache, remote: PlacePort):
        self.cache = cache
        self.remote = remote
        self.failures = 0

    def _cards(self, layer: int, x: int, y: int) -> list[Place]:
        key = f"komoot-places-v1:{layer}:{x}:{y}"
        hit = self.cache.get_geo(key)
        if isinstance(hit, list):
            try:
                return [Place(**{**row, "point": maps.point(*row["point"])}) for row in hit]
            except (TypeError, KeyError, ValueError):
                pass
        rows = self.remote.place_tile(layer, x, y)
        self.cache.put_geo(key, [asdict(p) for p in rows])
        return rows

    def resolve(self, detail: Detail, anchor: Anchor, records: list[dict]) -> Place | None:
        kind = _TYPES.get(anchor.category)
        if kind is None or self.failures >= 3 or warned(detail, anchor.index):
            return None
        layer, categories = kind
        stop = next((s for s in detail.stops if s.index == anchor.index), None)
        if stop is None:
            return None
        # A map pin must match the selected object, not just be close to the route.
        features = [
            r
            for r in records
            if r.get("category") == anchor.category and r.get("name") == anchor.name
        ]
        point = sh.Point(*stop.location[::-1])
        nearby = {r["source"] for r in features if _gap(point, sh.from_wkb(r["geometry"])) <= 25}
        if nearby != {anchor.source}:
            return None
        shapes = [sh.from_wkb(r["geometry"]) for r in features if r["source"] == anchor.source]
        key = title_key(anchor.name)
        generic = len(categories) == 1 and key == title_key(
            maps.FACILITIES.get(anchor.category, "")
        )
        try:
            cards = {card for x, y in _tiles(stop.location) for card in self._cards(layer, x, y)}
            candidates = [
                card
                for card in cards
                if card.category in categories
                and _safe(card.name)
                and (generic or title_key(card.name) == key)
                and _distance(stop.location, card.point) <= 25
                and any(_gap(sh.Point(*card.point[::-1]), shape) <= 3 for shape in shapes)
            ]
            if len(candidates) != 1 or not fits(detail, stop, candidates[0]):
                return None
            hint = candidates[0]
            card = self.remote.place(hint.reference)
            if (
                card.reference != hint.reference
                or card.category != hint.category
                or not _safe(card.name)
                or title_key(card.name) != title_key(hint.name)
                or _distance(card.point, hint.point) > 1
                or not fits(detail, stop, card)
            ):
                return None
            return card
        except RuntimeError:
            self.failures += 1
            return None
