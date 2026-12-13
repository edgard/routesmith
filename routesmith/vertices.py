"""Reversible planner-leg changes at existing Komoot coordinate indices."""

from dataclasses import replace

from .anchors import insertable
from .models import Detail, Stop


def project(detail: Detail, indices: set[int]) -> Detail:
    if not indices:
        return detail
    if not indices <= insertable(detail) or any(
        not any(a < i < b for a, b in detail.routed_legs) for i in indices
    ):
        raise RuntimeError("Cannot insert a stop outside a verified routed leg")
    stops = [*detail.stops, *(Stop(i, detail.track[0][i]) for i in indices)]
    return replace(detail, stops=tuple(sorted(stops, key=lambda s: s.index)))


def _leg(a: int, b: int) -> dict:
    return {"type": "Routed", "from": a, "to": b}


def _row(doc: dict, index: int) -> dict:
    point = doc["_embedded"]["coordinates"]["items"][index]
    return {"index": index, "location": {k: point[k] for k in ("lat", "lng", "alt") if k in point}}


def split(doc: dict, index: int) -> None:
    stops, legs = doc["path"], doc["segments"]
    if len(legs) != len(stops) - 1:
        raise RuntimeError("Unexpected planner leg count")
    for pos, (first, last) in enumerate(zip(stops, stops[1:])):
        a, b = first["index"], last["index"]
        if a < index < b and legs[pos] == _leg(a, b):
            legs[pos : pos + 1] = [_leg(a, index), _leg(index, b)]
            stops.insert(pos + 1, _row(doc, index))
            return
    raise RuntimeError("Cannot split this planner leg")


def join(doc: dict, index: int) -> None:
    stops, legs = doc["path"], doc["segments"]
    (pos,) = [i for i, s in enumerate(stops) if s["index"] == index]
    if (
        len(legs) != len(stops) - 1
        or not 0 < pos < len(stops) - 1
        or stops[pos] != _row(doc, index)
    ):
        raise RuntimeError("Inserted waypoint no longer matches")
    a, b = stops[pos - 1]["index"], stops[pos + 1]["index"]
    if legs[pos - 1 : pos + 1] != [_leg(a, index), _leg(index, b)]:
        raise RuntimeError("Inserted planner legs changed")
    legs[pos - 1 : pos + 1] = [_leg(a, b)]
    stops.pop(pos)
