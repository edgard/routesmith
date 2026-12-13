"""Komoot I/O. Validate the parts of kompy's permissive responses we rely on."""

import hashlib
import json
import math
import os
import re
from collections.abc import Callable, Iterator, Sequence
from contextlib import contextmanager
from copy import deepcopy
from dataclasses import dataclass, replace
from datetime import UTC
from typing import Any, Self

import gpxpy
import gpxpy.gpx
import keyring
import kompy
import requests
from kompy.constants.urls import KomootUrl
from requests.adapters import HTTPAdapter

from . import geometry, maps
from .models import Detail, Highlight, Place, Point, Stop, Tour, Track

_KEY = ("routesmith", "komoot")
_HIGHLIGHT = re.compile(r"hl[ps]?:([1-9][0-9]*)")
_RESOURCES = ("coordinates", "way_types", "surfaces", "directions")
_EDITABLE = frozenset(
    "id description type name status date sport source routing_version constitution query "
    "duration distance elevation_up elevation_down kcal_active kcal_resting start_point summary "
    "difficulty tour_information path segments _embedded".split()
)
_READ_ONLY = frozenset(
    "changed_at map_image map_image_preview vector_map_image vector_map_image_preview "
    "potential_route_update _links".split()
)


class KomootError(RuntimeError):
    """Safe to display. Neither login URLs nor upstream error bodies are safe."""


class KomootTransportError(KomootError):
    """A missing response leaves the outcome of a write unknown."""


class KomootRejectedEdit(KomootError):
    """Komoot returned an explicit bad request for a metadata save."""


def _rejected_edit(method: str, body: str) -> KomootRejectedEdit:
    # kompy may truncate the body. Only return fixed messages, even for JSON.
    message = "Komoot rejected the route update (HTTP 400)."
    if method == "PUT":
        try:
            data = json.loads(body)
        except ValueError:
            data = None
        reason = data.get("message") if isinstance(data, dict) else None
        if isinstance(reason, str) and re.search(
            r"\bcnw:\d+\b.{0,30}?\bname\b.{0,100}?\b30\s+characters\b", reason, re.IGNORECASE
        ):
            message += " Custom waypoint names can have at most 30 characters."
    return KomootRejectedEdit(message)


@contextmanager
def _guard(operation: str) -> Iterator[None]:
    try:
        yield
    except KomootError:
        raise
    except kompy.KomootAPIError as error:
        raise KomootError(f"Komoot {operation} failed (HTTP {error.status_code}).") from None
    except kompy.KomootTimeoutError:
        raise KomootTransportError(f"Komoot {operation} timed out.") from None
    except kompy.KomootConnectionError:
        raise KomootTransportError(f"Could not reach Komoot during {operation}.") from None
    except Exception:
        raise KomootError(f"Komoot {operation} failed.") from None


def login(email: str, password: str) -> str:
    """Save and verify the Komoot account ID and token after interactive login."""
    with _guard("login"), kompy.KomootConnector(email, password) as client:
        record = json.dumps({"username": client.username, "token": client.token})
        with _guard("keyring write"):
            keyring.set_password(*_KEY, record)
            # A disabled keyring can silently accept writes and discard them.
            if keyring.get_password(*_KEY) != record:
                raise KomootError("Keyring did not retain the Komoot login.")
        return client.username


def _connect(session: requests.Session) -> kompy.KomootConnector:
    username, token = os.getenv("KOMOOT_USERNAME"), os.getenv("KOMOOT_TOKEN")
    email, password = os.getenv("KOMOOT_EMAIL"), os.getenv("KOMOOT_PASSWORD")
    if (username and token) or (email and password):
        return kompy.KomootConnector.from_env(session=session)
    if username or token or email or password:
        # Don't silently switch accounts if the environment is incomplete.
        raise KomootError(
            "Set KOMOOT_USERNAME and KOMOOT_TOKEN, or KOMOOT_EMAIL and KOMOOT_PASSWORD."
        )
    with _guard("keyring lookup"):
        record = keyring.get_password(*_KEY)
        if not record:
            raise KomootError(
                "Run routesmith login --komoot or set KOMOOT_USERNAME and KOMOOT_TOKEN."
            )
        data = json.loads(record)
        return kompy.KomootConnector.from_token(data["username"], data["token"], session=session)


def _check_transfer(response: requests.Response, **_: Any) -> None:
    if response.status_code == 206:
        raise KomootError("Komoot returned a partial response.")
    # Never replay a mutation or interpret a login page's 404 as tour deletion.
    if response.is_redirect and not response.url.endswith(".gpx"):
        raise KomootError("Komoot unexpectedly redirected an API request.")


@contextmanager
def _inspect(session: requests.Session, check: Callable[[dict[str, Any]], None]) -> Iterator[None]:
    """Observe raw counts before kompy skips malformed entries during parsing."""

    def observe(response: requests.Response, **_: Any) -> None:
        if response.status_code == 200:
            check(response.json())

    hooks = session.hooks["response"]
    hooks.append(observe)
    try:
        yield
    finally:
        hooks.remove(observe)


@dataclass
class _Listing:
    pages: int = 0
    rows: int = 0
    expected_pages: int | None = None
    expected_rows: int | None = None

    def observe(self, payload: dict[str, Any]) -> None:
        page = payload["page"]
        pages, rows = page["totalPages"], page.get("totalElements")
        items = payload.get("_embedded", {}).get("tours", [])
        if (
            type(pages) is not int
            or pages < 0
            or type(page["number"]) is not int
            or (rows is not None and (type(rows) is not int or rows < 0))
            or not isinstance(items, list)
        ):
            raise KomootError("Invalid Komoot tour page.")
        if (
            page["number"] != self.pages
            or (self.pages > 0 and (pages, rows) != (self.expected_pages, self.expected_rows))
            or (not items and (pages > 1 or rows != 0))
            or (items and self.pages >= pages)
            or ("next" in payload.get("_links", {}) and self.pages + 1 >= pages)
        ):
            raise KomootError("Inconsistent Komoot tour pages. Refresh the listing.")
        self.expected_pages, self.expected_rows = pages, rows
        self.pages += 1
        self.rows += len(items)

    def verify(self, tours: list[kompy.Tour]) -> None:
        if (
            self.pages != max(1, self.expected_pages or 0)
            or self.rows != len(tours)
            or (self.expected_rows is not None and self.rows != self.expected_rows)
            or len({tour.id for tour in tours}) != len(tours)
        ):
            raise KomootError("Incomplete or duplicated Komoot tour listing. Refresh the listing.")


def _owned(item: kompy.Tour, account: str) -> bool:
    if item.creator:
        return item.creator.username == account
    if "creator" in item.raw.get("_embedded", {}):
        raise KomootError("Invalid Komoot tour owner.")
    # Komoot can omit the creator on the authenticated user's own tours.
    return True


def _tour(item: kompy.Tour) -> Tour:
    if item.id <= 0 or item.name is None:
        raise KomootError("Invalid Komoot tour identity.")
    revision = item.changed_at
    distance = item.distance or 0.0
    if not math.isfinite(distance) or distance < 0:
        raise KomootError("Invalid Komoot tour distance.")
    return Tour(
        item.id,
        item.name,
        str(item.sport) if isinstance(item.sport, kompy.SupportedActivities) else "",
        revision.astimezone(UTC).isoformat() if revision and revision.tzinfo else "",
        distance,
        str(item.status or ""),
    )


def _labels(
    shares: Sequence[kompy.Surface | kompy.WayType], segments: list[kompy.AnnotatedSegment]
) -> tuple[str, ...]:
    labels = [
        f"{str(x.type).split('#')[-1]} {x.amount:.1%}"
        for x in sorted(shares, key=lambda x: -x.amount)
        if x.amount
    ]
    return tuple(labels) or tuple(dict.fromkeys(s.element.split("#")[-1] for s in segments))


def _shares(
    shares: Sequence[kompy.Surface | kompy.WayType],
    segments: list[kompy.AnnotatedSegment],
    stations: tuple[float, ...],
) -> tuple[tuple[str, float], ...]:
    """Keep fractions numeric. Missing summaries can be measured by segment distance."""
    totals: dict[str, float] = {}
    if shares:
        for item in shares:
            if not 0 <= item.amount <= 1:
                return ()
            key = str(item.type).split("#")[-1]
            totals[key] = totals.get(key, 0) + item.amount
        if sum(totals.values()) > 1.01:
            return ()
    else:
        end = 0
        for part in segments:
            limits = part.segment_boundaries
            start = limits.start_index_point
            if not end <= start < limits.end_index_point < len(stations):
                return ()
            end = limits.end_index_point
            key = part.element.split("#")[-1]
            totals[key] = totals.get(key, 0) + (stations[end] - stations[start]) / stations[-1]
    return tuple(sorted(totals.items(), key=lambda pair: (-pair[1], pair[0])))


def path_digest(raw: dict[str, Any]) -> str:
    """Include opaque Komoot fields when checking a path for unintended changes."""
    data = json.dumps([raw.get("path"), raw.get("segments")], sort_keys=True)
    return hashlib.sha256(data.encode()).hexdigest()


def _location(value: object) -> Point:
    if not isinstance(value, dict):
        raise ValueError("Missing Komoot location.")
    return maps.point(value.get("lat"), value.get("lng"))


def _place(data: dict, key: str) -> Place:
    ident, category, name = data.get("id"), data.get("category"), data.get("name")
    if (
        not isinstance(ident, str)
        or not re.fullmatch(r"[a-zA-Z0-9_-]{1,48}", ident)
        or type(category) is not int
        or category <= 0
        or not isinstance(name, str)
        or not name.strip()
        or not name.isprintable()
    ):
        raise KomootError("Invalid Komoot place.")
    return Place("poi:" + ident, name, _location(data[key]), category)


def _highlight(ref: str, data: dict[str, Any]) -> Highlight:
    match = _HIGHLIGHT.fullmatch(ref)
    kind = data.get("type")
    name = data.get("base_name") or data.get("name")
    if (
        not match
        or str(data.get("id")) != match[1]
        or kind not in ("highlight_point", "highlight_segment")
        or (ref.startswith("hlp:") and kind != "highlight_point")
        or (ref.startswith("hls:") and kind != "highlight_segment")
        or not isinstance(name, str)
        or not name.strip()
    ):
        raise ValueError("Invalid Komoot Highlight.")
    location = data.get("mid_point") or data.get("start_point")
    return Highlight(
        name.strip(),
        _location(location) if location is not None else None,
        kind,
        data.get("poor_quality", False) is not False,
        data.get("flagged", False) is not False,
    )


def _metadata(stop: Stop, data: dict[str, Any]) -> Stop:
    """Keep verbatim waypoint fields locally. Do not copy creator, tips or account data."""
    name = data.get("name")
    description = data.get("description")
    category = data.get("category")
    if (
        (name is not None and not isinstance(name, str))
        or (description is not None and not isinstance(description, str))
        or (category is not None and type(category) is not int)
        or (name and stop.name and name != stop.name)
        or (description and stop.description and description != stop.description)
        or (category is not None and stop.category not in (None, category))
    ):
        raise ValueError("Inconsistent Komoot waypoint metadata.")
    return replace(
        stop,
        name=name or stop.name,
        description=description or stop.description,
        category=stop.category if category is None else category,
        protected=stop.protected or bool(name or description or category is not None),
    )


def _timeline_stop(stop: Stop, event: dict[str, Any], geo: geometry.Geometry) -> Stop:
    kind = event["type"]
    data = event["_embedded"]["reference"]
    if not isinstance(data, dict):
        raise ValueError("Missing timeline reference.")
    if kind == "highlight":
        highlight = _highlight(stop.reference, data)
        if (highlight.kind == "highlight_segment") != (stop.end_index is not None):
            raise ValueError("Inconsistent Highlight bounds.")
        return replace(stop, highlight=highlight, protected=True)
    if kind == "poi":
        if (
            not isinstance(data.get("id"), str)
            or not data["id"]
            or stop.reference != f"poi:{data['id']}"
        ):
            raise ValueError("Mismatched Komoot POI.")
    elif kind != "point" or (
        stop.reference and not stop.reference.startswith(("special:", "cnw:"))
    ):
        raise ValueError("Unexpected timeline entry.")
    location = _location(data.get("location"))
    if stop.end_index is not None or (
        location != stop.location and not geo.at_stop(stop.index, location)
    ):
        raise ValueError("Misplaced timeline entry.")
    if stop.reference.startswith("cnw:") and (
        (stop.name and data.get("name") != stop.name)
        or (stop.description and data.get("description") != stop.description)
        or (stop.category is not None and data.get("category") != stop.category)
    ):
        raise ValueError("Missing custom waypoint information.")
    return _metadata(
        replace(stop, protected=True, poi_location=location if kind == "poi" else None), data
    )


def _paired_poi(item: kompy.Tour, geo: geometry.Geometry, pos: int) -> bool:
    """Recognize one POI followed by an empty planner point on the very same sample."""
    path = item.raw["path"]
    legs = item.raw.get("segments")
    if not (
        0 < pos < len(path) - 2
        and isinstance(legs, list)
        and len(legs) == len(item.segments or []) == len(path) - 1
    ):
        return False
    poi, point = path[pos : pos + 2]
    index = poi["index"]
    return (
        set(poi) == {"index", "location", "reference", "referenceKey"}
        and poi["reference"].startswith("poi:")
        and point == {"index": index, "location": poi["location"]}
        and 0 < index < len(geo.track[0]) - 1
        and _location(poi["location"]) == geo.track[0][index]
        and legs[pos] == {"type": "Routed", "from": index, "to": index}
    )


def _stops(item: kompy.Tour, geo: geometry.Geometry) -> tuple[tuple[Stop, ...], bool]:
    """Only trust a complete timeline joined to the original path by coordinate index."""
    path = item.raw.get("path")
    if not isinstance(path, list) or not path or len(path) != len(item.path or []):
        return (), False
    stops: list[Stop] = []
    by_index: dict[int, int] = {}
    ambiguous: set[int] = set()
    try:
        for entry in path:
            index = entry["index"]
            end = entry.get("end_index")
            ref = entry.get("reference", "")
            if (
                type(index) is not int
                or (end is not None and type(end) is not int)
                or not isinstance(ref, str)
                or entry.get("referenceKey", ref.partition(":")[0]) != ref.partition(":")[0]
            ):
                return (), False
            stop = Stop(
                index,
                _location(entry["location"]),
                reference=ref,
                end_index=end,
                protected=bool(entry.keys() - {"index", "location"}),
            )
            if index in by_index:
                ambiguous.add(index)
            by_index[index] = len(stops)
            stops.append(_metadata(stop, entry))
    except (AttributeError, KeyError, TypeError, ValueError):
        return (), False

    if len(ambiguous) == 1 and len(stops) == len(by_index) + 1:
        index = next(iter(ambiguous))
        pos = by_index[index] - 1
        if _paired_poi(item, geo, pos):
            # Join the sole event to the POI. The normal timeline checks below
            # still require its matching ID and reject a missing or second event.
            by_index[index] = pos
            stops[pos + 1] = replace(stops[pos + 1], protected=True)
            ambiguous.clear()

    timeline = item.raw.get("_embedded", {}).get("timeline")
    try:
        page = timeline["page"]
        events = timeline["_embedded"]["items"]
        if (
            not isinstance(events, list)
            or any(type(page[k]) is not int for k in ("number", "totalPages", "totalElements"))
            or page["number"] != 0
            or page["totalPages"] != 1
            or page["totalElements"] != len(events)
            or "next" in timeline.get("_links", {})
        ):
            return tuple(stops), False
        linked = stops.copy()
        remaining = by_index.copy()
        for event in events:
            index = event["index"]
            if type(index) is not int:
                return tuple(stops), False
            if index in ambiguous:
                # Other visits remain useful as evidence, but an ambiguous
                # path must not be used to authorize a waypoint update.
                continue
            position = remaining.pop(index)
            linked[position] = _timeline_stop(stops[position], event, geo)
    except (AttributeError, KeyError, TypeError, ValueError):
        # Timeline data is optional for naming. A partial response must never
        # make an existing custom waypoint appear available for editing.
        return tuple(stops), False
    missing_metadata = any(
        stops[pos].reference.startswith(("cnw:", "poi:")) for pos in remaining.values()
    )
    return tuple(linked), not (ambiguous or missing_metadata)


def _routed_legs(raw: dict, stops: tuple[Stop, ...]) -> tuple[tuple[int, int], ...]:
    """Only plain planner legs with known endpoints support reversible splitting."""
    segs = raw.get("segments")
    if not isinstance(segs, list) or len(segs) != len(stops) - 1 or not stops:
        return ()
    result = []
    for a, b, seg in zip(stops, stops[1:], segs):
        if a.index >= b.index or a.end_index is not None or b.end_index is not None:
            continue
        if seg == {"type": "Routed", "from": a.index, "to": b.index}:
            result.append((a.index, b.index))
    return tuple(result)


def _surface_intervals(item: kompy.Tour, count: int) -> tuple[tuple[str, int, int], ...]:
    intervals = []
    last = 0
    for part in item.surface_segments:
        limits = part.segment_boundaries
        start, end = limits.start_index_point, limits.end_index_point
        if not last <= start < end < count:
            return ()
        intervals.append((part.element.split("#")[-1], start, end))
        last = end
    return tuple(intervals)


def _route_info(raw: object, count: int) -> tuple[tuple[str, int, int], ...]:
    """Keep located Komoot planner flags. They are not live traffic or access reports."""
    tags = {
        "FERRY",
        "RESTRICTED",
        "UNSUITABLE",
        "OFF_GRID",
        "STEPS",
        "BICYCLE_DISMOUNT",
        "MISPLACED_WAYPOINT_CHECK",
    }
    flags = set()
    for item in raw if isinstance(raw, list) else ():
        if not isinstance(item, dict) or not isinstance(item.get("type"), str):
            continue
        if item["type"] not in tags or not isinstance(item.get("segments"), list):
            continue
        for segment in item["segments"]:
            if not isinstance(segment, dict):
                continue
            start, end = segment.get("from"), segment.get("to")
            if type(start) is int and type(end) is int and 0 <= start <= end < count:
                flags.add((item["type"], start, end))
    return tuple(sorted(flags, key=lambda row: (row[1], row[2], row[0])))


def _detail(item: kompy.Tour, coords: dict[str, Any]) -> Detail:
    tour = _tour(item)
    points = item.coordinates
    raw = coords["items"]
    # kompy silently discards bad points. Joining the remaining points could
    # turn a route with a detour into an apparent exact match.
    count = len(points)
    page = coords.get("page", {})
    if (
        not isinstance(raw, list)
        or len(raw) != count
        or any(type(p[key]) not in (int, float) for p in raw for key in ("lat", "lng"))
        or "next" in coords.get("_links", {})
        or page.get("number", 0) != 0
        or page.get("totalElements", count) != count
        or page.get("totalPages", 1) != 1
        or any(
            not 0 <= wp.index < count
            or (wp.end_index is not None and not wp.index < wp.end_index <= count)
            for wp in item.path or []
        )
        or any(
            not 0 <= b.start_index_point <= b.end_index_point < count
            for b in (segment.segment_boundaries for segment in item.segments or [])
        )
    ):
        raise KomootError("Incomplete Komoot tour coordinates.")
    track = (tuple((p.lat, p.lon) for p in points),)
    geo = geometry.Geometry(track)
    length = geo.length_m
    if tour.distance_m and abs(length - tour.distance_m) > max(100.0, tour.distance_m * 0.10):
        raise KomootError("Komoot coordinates disagree with the reported route length.")
    stops, timeline_complete = _stops(item, geo)
    indexed = [
        stop for stop in stops if stop.end_index is None and geo.at_stop(stop.index, stop.location)
    ]
    # A linked Highlight must pass moderation and location checks before it
    # becomes evidence. Its path label must not bypass those checks.
    named = [stop for stop in indexed if stop.name.strip() and stop.highlight is None]
    description = item.raw.get("description")
    if description is not None and not isinstance(description, str):
        raise KomootError("Invalid Komoot tour description.")
    update = item.raw.get("potential_route_update")
    refs = [wp.reference for wp in item.path or []]
    refs.extend(segment.reference for segment in item.segments or [])
    surfaces = item.summary.surfaces if item.summary else []
    ways = item.summary.way_types if item.summary else []
    return Detail(
        tour=tour,
        track=track,
        elevations=tuple(
            p.alt if p.alt is not None and math.isfinite(p.alt) else None for p in points
        ),
        ascent_m=item.elevation_up,
        descent_m=item.elevation_down,
        difficulty=str(item.difficulty.grade) if item.difficulty else "",
        surfaces=_labels(surfaces, item.surface_segments),
        way_types=_labels(ways, item.way_type_segments),
        surface_shares=_shares(surfaces, item.surface_segments, geo.stations),
        way_type_shares=_shares(ways, item.way_type_segments, geo.stations),
        stops=stops,
        surface_intervals=_surface_intervals(item, count),
        route_info=_route_info(item.raw.get("tour_information"), count),
        routed_legs=_routed_legs(item.raw, stops) if timeline_complete else (),
        timeline_complete=timeline_complete,
        path_digest=path_digest(item.raw),
        potential_route_update=update if isinstance(update, bool) else None,
        description=description or "",
        waypoints=tuple(stop.name.strip() for stop in named),
        waypoint_indices=tuple(stop.index for stop in named),
        highlights=tuple(dict.fromkeys(ref for ref in refs if ref and _HIGHLIGHT.fullmatch(ref))),
        highlight_indices=tuple(
            (stop.reference, stop.index)
            for stop in indexed
            if _HIGHLIGHT.fullmatch(stop.reference) and not stop.reference.startswith("hls:")
        ),
    )


def _gpx_track(gpx: gpxpy.gpx.GPX) -> Track:
    track = tuple(
        tuple((p.latitude, p.longitude) for p in segment.points)
        for trk in gpx.tracks
        for segment in trk.segments
    )
    geometry.validate(track)
    return track


def _check_edit_payload(tour_id: int, body: dict) -> None:
    """Reject partial replacement documents, including silently paginated sections."""
    embedded = body.get("_embedded")
    if (
        body.keys() - _EDITABLE
        or type(body.get("id")) is not int
        or body["id"] != tour_id
        or body.get("type") != "tour_planned"
        or body.get("status") not in tuple(kompy.PrivacyStatus)
        or body.get("sport") not in tuple(kompy.SupportedActivities)
        or not isinstance(body.get("name"), str)
        or (body.get("description") is not None and not isinstance(body["description"], str))
        or not isinstance(body.get("path"), list)
        or not body["path"]
        or any(
            not isinstance(row, dict) or not {"index", "location"} <= row.keys()
            for row in body["path"]
        )
        or not isinstance(body.get("segments"), list)
        or any(
            not isinstance(row, dict) or not {"from", "to", "type"} <= row.keys()
            for row in body["segments"]
        )
        or not isinstance(embedded, dict)
        or set(embedded) != set(_RESOURCES)
    ):
        raise KomootError("Incomplete or unexpected Komoot tour document.")
    for key in _RESOURCES:
        section = embedded[key]
        items = section["items"]
        page = section.get("page")
        if (
            not isinstance(items, list)
            or any(not isinstance(row, dict) or not row for row in items)
            or (key == "coordinates" and len(items) < 2)
            or "next" in section.get("_links", {})
            or (
                page is not None
                and (
                    any(type(page[k]) is not int for k in ("number", "totalPages", "totalElements"))
                    or page["number"] != 0
                    or page["totalPages"] != 1
                    or page["totalElements"] != len(items)
                )
            )
        ):
            raise KomootError(f"Incomplete Komoot {key} for editing.")


class Komoot:
    def __init__(self, client: kompy.KomootConnector, session: requests.Session):
        self._client = client
        self._session = session
        self.account = client.username

    @classmethod
    def connect(cls) -> Self:
        session = requests.Session()
        session.hooks["response"].append(_check_transfer)
        try:
            with _guard("authentication"):
                return cls(_connect(session), session)
        except BaseException:
            session.close()
            raise

    def close(self) -> None:
        self._client.close()
        self._session.close()  # kompy leaves caller-supplied sessions open.

    def discover(self) -> list[Tour]:
        listing = _Listing()
        with _guard("tour listing"), _inspect(self._session, listing.observe):
            items = self._client.get_tours(
                tour_type=kompy.TourTypes.TOUR_PLANNED, status=None, sort_field="date"
            )
            listing.verify(items)
            if any(not (item.is_planned or item.is_recorded) for item in items):
                raise KomootError("Missing or unknown Komoot tour type.")
            return [_tour(item) for item in items if item.is_planned and _owned(item, self.account)]

    def detail(self, tour_id: int) -> Detail:
        with _guard("tour details"):
            item = self._client.get_tour_by_id(
                tour_id, embedded=["coordinates", "surfaces", "way_types", "timeline"]
            )
            if item.id != tour_id or not item.is_planned or not _owned(item, self.account):
                raise KomootError("Komoot did not return the expected owned planned tour.")
            embedded = item.raw.get("_embedded", {})
            if "coordinates" in embedded:
                return _detail(item, embedded["coordinates"])
            coords: dict[str, Any] = {}
            with _inspect(self._session, coords.update):
                self._client.get_tour_coordinates(item)
            return _detail(item, coords)

    def metadata(self, tour_id: int) -> tuple[Detail, dict]:
        """Read a complete owned planned tour and its editable document in one response."""
        with _guard("metadata read"):
            if type(tour_id) is not int or tour_id <= 0:
                raise KomootError("Invalid Komoot tour identity.")
            item = self._client.get_tour_by_id(tour_id, embedded=[*_RESOURCES, "timeline"])
            raw = item.raw
            embedded = raw["_embedded"]
            if (
                not item.creator
                or not _owned(item, self.account)
                or not item.is_planned
                or item.id != tour_id
                or raw.keys() - _EDITABLE - _READ_ONLY
                or set(embedded) != {*_RESOURCES, "creator", "timeline"}
            ):
                raise KomootError("Unexpected Komoot tour owner or metadata fields.")
            body = {key: value for key, value in raw.items() if key in _EDITABLE}
            body["_embedded"] = {key: embedded[key] for key in _RESOURCES}
            _check_edit_payload(tour_id, body)
            detail = _detail(item, embedded["coordinates"])
            if (
                not detail.timeline_complete
                or not detail.tour.revision
                or not detail.tour.sport
                or not detail.tour.visibility
                or len(item.segments or []) != len(body["segments"])
                or len(item.surface_segments) != len(embedded["surfaces"]["items"])
                or len(item.way_type_segments) != len(embedded["way_types"]["items"])
            ):
                raise KomootError("Incomplete Komoot tour metadata for editing.")
            return detail, deepcopy(body)

    def save_metadata(self, tour_id: int, payload: dict) -> None:
        """Send a description patch or one complete planner document exactly once."""
        with _guard("metadata update"):
            if type(tour_id) is not int or tour_id <= 0:
                raise KomootError("Invalid Komoot tour identity.")
            if payload.keys() == {"description"} and isinstance(payload["description"], str):
                method = "PATCH"
            else:
                _check_edit_payload(tour_id, payload)
                method = "PUT"
            url = KomootUrl.TOUR_URL.format(tour_identifier=tour_id)
            adapter = self._session.get_adapter(url)
            if not isinstance(adapter, HTTPAdapter):
                raise KomootError("Unexpected Komoot transport.")
            # urllib3 may retry connection errors even for non-retryable methods.
            retry = adapter.max_retries
            adapter.max_retries = retry.new(total=0)
            try:
                response = self._client._request(
                    method, url, json=payload, headers={"Accept": "application/hal+json"}
                )
            except kompy.KomootAPIError as error:
                if error.status_code == 400:
                    raise _rejected_edit(method, error.body) from None
                raise
            finally:
                adapter.max_retries = retry
            if response.status_code != 200:
                raise KomootError(f"Unexpected Komoot update status (HTTP {response.status_code}).")

    def exact_track(self, tour_id: int) -> Track:
        """Check segmentation using fresh GPX. JSON coordinates alone lack those boundaries."""
        with _guard("GPX verification"):
            gpx = self._client.get_tour_gpx(tour_id)
            if len(gpx.tracks) != 1 or gpx.routes:
                raise KomootError("Ambiguous GPX geometry for deletion.")
            return _gpx_track(gpx)

    def nearby(self, center: Point, sport: str) -> dict[str, Highlight]:
        """One capped HAL page per coarse area. Discard incomplete or inconsistent areas."""
        if sport not in tuple(kompy.SupportedActivities):
            return {}
        with _guard("Highlight area search"):
            lat, lng = center
            response = self._client._request(
                "GET",
                KomootUrl.HIGHLIGHT_URL.format(highlight_identifier=""),
                params={
                    "center": f"{lat:.2f},{lng:.2f}",
                    "sport": sport,
                    "max_distance": 1650,
                    "limit": 100,
                },
                headers={"Accept": "application/hal+json"},
            )
            data = response.json()
            rows, page = data["_embedded"]["items"], data["page"]
            if (
                not isinstance(rows, list)
                or page["number"] != 0
                or page["totalElements"] != len(rows)
                or page["totalPages"] != int(bool(rows))
                or "next" in data.get("_links", {})
            ):
                return {}
            result = {}
            for raw in rows:
                if (
                    raw.get("type") != "highlight_point"
                    or raw.get("sport") != sport
                    or raw.get("routable") is not True
                    or raw.get("flagged") is not False
                    or raw.get("poor_quality") is not False
                    or type(raw.get("score")) not in (int, float)
                    or not 0.7 <= raw["score"] <= 1
                ):
                    continue
                ref = f"hlp:{raw['id']}"
                item = _highlight(ref, raw)
                if item.point and geometry._distance(center, item.point) <= 1650:
                    if ref in result:
                        raise KomootError("Repeated Highlight in area search.")
                    result[ref] = item
            return result

    def highlight(self, ref: str) -> Highlight:
        match = _HIGHLIGHT.fullmatch(ref)
        if not match:
            raise KomootError("Invalid Komoot highlight reference.")
        with _guard("highlight lookup"):
            result = self._client.get_highlight(match[1])
            return _highlight(ref, result.raw)

    def place(self, ref: str) -> Place:
        """Resolve only a native map reference, never an arbitrary URL or OSM ID."""
        if not re.fullmatch(r"poi:[a-zA-Z0-9_-]{1,48}", ref):
            raise KomootError("Invalid Komoot place reference.")
        with _guard("place lookup"):
            result = self._client._request(
                "GET",
                f"{KomootUrl.API_BASE_URL}/v007/pois/{ref[4:]}",
                headers={"Accept": "application/hal+json"},
            )
            card = _place(result.json(), "location")
            if card.reference != ref:
                raise KomootError("Unexpected Komoot place identity.")
            return card

    def place_tile(self, layer: int, x: int, y: int) -> list[Place]:
        """The public planner groups four adjacent z16 tiles along each axis."""
        if not all(type(v) is int and 0 <= v < 16384 for v in (layer, x, y)):
            raise KomootError("Invalid Komoot place area.")
        with _guard("place search"):
            # Never forward the authenticated API session to the public map host.
            response = requests.get(
                f"https://www.komoot.com/api/mapicons/pois/by_category/T{layer}/16/{x}/{y}.json",
                params={"hl": "en"},
                timeout=(4, 8),
                allow_redirects=False,
            )
            if response.status_code != 200:
                raise KomootError("Komoot place map unavailable.")
            rows = response.json()
            if not isinstance(rows, list) or len(rows) > 1000:
                raise KomootError("Unexpected Komoot place map.")
            return [
                _place(row, "point") for row in rows if isinstance(row, dict) and row.get("name")
            ]

    def rename(self, tour_id: int, title: str) -> bool:
        with _guard("rename"):
            return self._client.change_tour(tour_id, tour_name=title)

    def delete(self, tour_id: int) -> bool:
        with _guard("deletion"):
            return self._client.delete_tour(tour_id)

    def exists(self, tour_id: int) -> bool:
        with _guard("tour verification"):
            try:
                item = self._client.get_tour_by_id(tour_id)
            except kompy.NotFoundError:
                return False
            if item.id != tour_id:
                raise KomootError("Komoot returned a different tour.")
            return True
