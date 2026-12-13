"""Coarse Overpass requests and local geometric proofs for place claims.

No request contains a tour ID, a named waypoint or the coordinates of a track.
Cells use a fixed grid, with fewer columns at higher latitudes.
"""

import math
import re
from collections import defaultdict
from collections.abc import Iterable, Iterator
from dataclasses import dataclass
from itertools import chain, pairwise

import shapely as sh
from shapely.affinity import affine_transform
from shapely.geometry.base import BaseGeometry
from shapely.ops import nearest_points

from .geometry import Geometry
from .models import Evidence

# Keep services out of title evidence. A nearby shop is useful during a ride
# without necessarily being a destination, or even open on the day of travel.
FACILITIES = {
    "drinking_water": "Drinking water",
    "water_point": "Water point",
    "bicycle_repair_station": "Bicycle repair station",
    "bicycle": "Bike shop",
    "ferry_terminal": "Ferry terminal",
    "cafe": "Café",
    "bakery": "Bakery",
    "restaurant": "Restaurant",
    "supermarket": "Supermarket",
    "convenience": "Convenience store",
    "fast_food": "Fast food",
    "station": "Railway station",
    "halt": "Railway halt",
    "shelter": "Shelter",
    "toilets": "Toilets",
    "bicycle_rental": "Bicycle rental",
}
_FILTERS = {
    # OSM key: evidence kind, maximum offset (metres), accepted values
    "place": ("place", 1200, "city|town|village|hamlet|suburb|quarter|neighbourhood|island"),
    "historic": ("landmark", 250, "castle|fort|monastery|ruins|monument|manor|archaeological_site"),
    "tourism": ("landmark", 150, "viewpoint|attraction|museum"),
    "water": ("natural", 250, "lake"),
    "natural": ("natural", 250, "peak|saddle|ridge|cliff|water|beach|wood|volcano|valley"),
    "landuse": ("natural", 200, "forest"),
    "man_made": ("landmark", 150, "bridge|lighthouse|windmill|watermill"),
    "waterway": ("natural", 150, "river|canal|waterfall"),
    "leisure": ("natural", 200, "park|nature_reserve"),
    "boundary": ("natural", 250, "national_park"),
    "mountain_pass": ("natural", 150, "yes"),
    "amenity": (
        "facility",
        25,
        "drinking_water|water_point|bicycle_repair_station|ferry_terminal|cafe|restaurant|fast_food|shelter|toilets|bicycle_rental",
    ),
    "shop": ("facility", 25, "bicycle|bakery|supermarket|convenience"),
    "railway": ("facility", 25, "station|halt"),
}
_TERRAIN = {
    "forest": "forested",
    "wood": "forested",
    "residential": "urban",
    "commercial": "urban",
    "farmland": "rural",
    "meadow": "rural",
}
_M_PER_DEGREE = math.pi * 6_371_008.8 / 180


def label(value: object) -> str:
    if not isinstance(value, str):
        return ""
    text = " ".join(value.split())
    if not any(c.isalpha() for c in text) or len(text) > 160:
        return ""
    if re.search(r"https?://|@|\b(?:hl[ps]?|poi|special|cnw):\S+|\d+\.\d{4,}", text, re.I):
        return ""
    return text


def point(lat: object, lon: object) -> tuple[float, float]:
    if (
        not isinstance(lat, (int, float))
        or not isinstance(lon, (int, float))
        or isinstance(lat, bool)
        or isinstance(lon, bool)
        or not -90 <= lat <= 90
        or not -180 <= lon <= 180
    ):
        raise ValueError("Invalid feature location")
    return float(lat), float(lon)


@dataclass(frozen=True, order=True)
class Cell:
    columns: int
    row: int
    col: int

    @property
    def bounds(self) -> tuple[float, float, float, float]:
        return (
            self.col / self.columns,
            self.row / 22,
            (self.col + 1) / self.columns,
            (self.row + 1) / 22,
        )


def cells(geo: Geometry) -> set[Cell]:
    """Every point is within 500 m of a sample. Include the largest search radius too."""
    result = set()
    margin = 1750 / _M_PER_DEGREE
    endpoints = (fix for segment in geo.track for fix in (segment[0], segment[-1]))
    for lat, lon in chain(geo.sample(1000), endpoints):
        for row in range(
            max(-1980, math.floor(22 * (lat - margin))),
            min(1980, math.floor(22 * (lat + margin)) + 1),
        ):
            scale = math.cos(math.radians((row + 0.5) / 22))
            columns = max(1, round(22 * scale))
            span = min(180.0, margin / scale)
            for col in range(
                math.floor((lon - span) * columns), math.floor((lon + span) * columns) + 1
            ):
                width = columns * 180
                result.add(Cell(columns, row, (col + width) % (2 * width) - width))
    return result


def batches(missing: set[Cell]) -> Iterator[list[Cell]]:
    """One bounded box per group of up to 16 adjacent cells."""
    pending = missing.copy()
    while pending:
        anchor = min(pending)
        batch = sorted(
            c
            for c in pending
            if c.columns == anchor.columns
            and c.row < anchor.row + 4
            and anchor.col <= c.col < anchor.col + 4
        )
        pending.difference_update(batch)
        yield batch


def query(batch: list[Cell]) -> str:
    west, south, east, north = zip(*(c.bounds for c in batch), strict=True)
    bbox = f"{min(south):.6f},{min(west):.6f},{max(north):.6f},{max(east):.6f}"
    clauses = []
    for key, (kind, _, values) in _FILTERS.items():
        named = "" if kind == "facility" else '["name"]'
        clauses.append(f'nwr{named}["{key}"~"^({values})$"];')
    # Only large land-use areas for terrain context. Bounding the output avoids
    # downloading a whole river basin or national park for a short nearby ride.
    clauses.append(
        'way["landuse"~"^(forest|residential|commercial|farmland|meadow)$"](if:length()>1000);'
    )
    return (
        f"[out:json][timeout:35][bbox:{bbox}];(" + "".join(clauses) + f");out body geom({bbox}) qt;"
    )


def _lines(nodes: list, area: bool) -> list:
    """An out geom(bbox) response can use nulls outside the request window."""
    if not isinstance(nodes, list):
        raise ValueError("Invalid line data")
    runs = []
    current = []
    for node in [*nodes, None]:
        if node is None:
            if area and len(nodes) != len(current):
                return []
            if len(current) >= 2:
                runs.append(sh.LineString(current))
            current = []
        else:
            current.append(point(node["lat"], node["lon"])[::-1])
    return runs


def _shape(item: dict, category: str) -> BaseGeometry | None:
    if item["type"] == "node":
        return sh.Point(*point(item["lat"], item["lon"])[::-1])
    tags = item["tags"]
    if item["type"] == "way":
        area = tags.get("area") == "yes" or (
            tags.get("area") != "no"
            and category not in {"river", "canal", "ridge", "cliff", "valley", "bridge"}
        )
        lines = _lines(item["geometry"], area)
        if not area:
            return sh.MultiLineString(lines) if lines else None
        return sh.Polygon(lines[0]) if lines and lines[0].is_ring else None

    # Assemble complete multipolygon rings, including holes. Never connect
    # missing members across a gap, or rely on an object's bounding-box center.
    area = tags.get("type") in ("multipolygon", "boundary")
    if not area and tags.get("type") != "waterway":
        return None
    outer, inner = [], []
    for member in item["members"]:
        if not isinstance(member, dict):
            raise ValueError("Invalid relation member")
        if member.get("type") == "node":
            continue
        if member.get("type") != "way" or "geometry" not in member:
            if area:
                return None
            continue
        lines = _lines(member["geometry"], area)
        if area and (not lines or member.get("role") not in ("outer", "inner", "")):
            return None
        (inner if member.get("role") == "inner" else outer).extend(lines)
    if not outer:
        return None
    if not area:
        return sh.MultiLineString(outer)
    shells = sh.get_parts(sh.line_merge(sh.MultiLineString(outer)))
    if not all(ring.is_ring for ring in shells):
        return None
    result = sh.build_area(sh.MultiLineString(outer))
    if inner:
        holes = sh.get_parts(sh.line_merge(sh.MultiLineString(inner)))
        if not all(ring.is_ring for ring in holes):
            return None
        excluded = sh.build_area(sh.MultiLineString(inner))
        if not result.contains(excluded):
            return None
        result = result.difference(excluded)
    return result


def features(data: object, batch: list[Cell]) -> dict[Cell, list[dict]]:
    """Only store a validated, complete response. Keep no unrelated OSM fields."""
    if (
        not isinstance(data, dict)
        or data.get("remark")
        or data.get("error")
        or not isinstance(data.get("elements"), list)
    ):
        raise RuntimeError("Incomplete Overpass response")
    boxes = sh.STRtree([sh.box(*cell.bounds) for cell in batch])
    result: dict[Cell, list[dict]] = {cell: [] for cell in batch}
    for item in data["elements"]:
        if not isinstance(item, dict):
            raise RuntimeError("Invalid Overpass element")
        kind, identifier, tags = item.get("type"), item.get("id"), item.get("tags")
        if (
            kind not in ("node", "way", "relation")
            or type(identifier) is not int
            or identifier <= 0
            or not isinstance(tags, dict)
        ):
            raise RuntimeError("Invalid Overpass feature")
        name = label(tags.get("name"))
        category = tags.get("landuse", "")
        key = "landuse"
        for candidate, (_, _, values) in _FILTERS.items():
            if tags.get(candidate) in values.split("|"):
                category = candidate if candidate == "mountain_pass" else tags[candidate]
                key = candidate
                break
        else:
            name = ""
        if not isinstance(category, str):
            raise RuntimeError("Invalid Overpass category")
        if category in FACILITIES:
            if (
                tags.get("access", "yes") not in ("yes", "permissive", "public")
                or tags.get("bicycle") == "no"
                or any(tags.get(k) == "yes" for k in ("disused", "abandoned", "construction"))
                or tags.get("opening_hours") in ("off", "closed")
                or (
                    category in ("drinking_water", "water_point")
                    and tags.get("drinking_water", "yes") != "yes"
                )
            ):
                continue
            if "name" not in tags:
                name = FACILITIES[category]
        if not name and category not in _TERRAIN:
            continue
        try:
            geom = _shape(item, category)
            if geom is None or geom.is_empty or not geom.is_valid:
                continue
            if geom.bounds[2] - geom.bounds[0] > 180:
                # Never turn a crossing of the antimeridian into a world-spanning polygon.
                continue
            record = {
                "source": f"OSM {kind}/{identifier}",
                "name": name,
                "key": key,
                "category": category,
                "geometry": geom.wkb_hex,
            }
            # Only the object itself, never a brand, operator or namesake.
            qid = tags.get("wikidata")
            if isinstance(qid, str) and re.fullmatch(r"Q[1-9][0-9]{0,11}", qid):
                record["wikidata"] = qid
            for hit in boxes.query(geom, predicate="intersects"):
                result[batch[hit]].append(record)
        except (ValueError, KeyError, TypeError, sh.errors.GEOSException):
            raise RuntimeError("Invalid Overpass geometry") from None
    return result


def _parallel(track: sh.LineString, target: BaseGeometry) -> bool:
    """Verify a continuous kilometre within 150 m, with aligned local headings.

    The nearest point on the feature must progress with the route. An isolated
    bridge crossing or winding around a single point cannot establish this.
    """
    if track.length < 1000 or target.length < 850:
        return False
    for part in sh.get_parts(track.intersection(target.buffer(150))):
        if part.length < 1000:
            continue
        length = 0.0
        for a, b in pairwise(sh.segmentize(part, 25).coords):
            p, q = sh.Point(a), sh.Point(b)
            start, end = nearest_points(p, target)[1], nearest_points(q, target)[1]
            span = p.distance(q)
            dot = (b[0] - a[0]) * (end.x - start.x) + (b[1] - a[1]) * (end.y - start.y)
            if dot < 0.85 * span * span or start.distance(end) > 1.25 * span:
                length = 0.0
            else:
                length += span
                if length >= 1000:
                    return True
    return False


class Corridor:
    """Spatial index of real edges, preserving station order at repeated crossings."""

    def __init__(self, geo: Geometry) -> None:
        self.geo = geo
        lat, lon = geo.start
        self.xscale = _M_PER_DEGREE * math.cos(math.radians(lat))
        self.edges: list[sh.LineString] = []
        self.starts: list[float] = []
        self.breaks = set()
        index = 0
        for segment in geo.track:
            self.breaks.add(len(self.edges))
            points = [
                (math.remainder(x - lon, 360) * self.xscale, (y - lat) * _M_PER_DEGREE)
                for y, x in segment
            ]
            for a, b in pairwise(points):
                if a != b:
                    self.edges.append(sh.LineString([a, b]))
                    self.starts.append(geo.stations[index])
                index += 1
            index += 1
        self.tree = sh.STRtree(self.edges)
        self.land: dict[str, list] = defaultdict(list)

    def _visits(self, shape: BaseGeometry, radius: float) -> Iterator[tuple[int, int]]:
        hits = sorted(self.tree.query(shape, predicate="dwithin", distance=radius))
        if not hits:
            return
        start = prev = int(hits[0])
        for raw in hits[1:]:
            idx = int(raw)
            if (
                idx != prev + 1
                or idx in self.breaks
                or shape.distance(sh.Point(self.edges[idx].coords[0])) > radius
            ):
                yield start, prev
                start = idx
            prev = idx
        yield start, prev

    def _evidence(self, item: dict, shape: BaseGeometry) -> Iterator[Evidence]:
        category = item["category"]
        kind, radius, _ = _FILTERS[item["key"]]
        area = shape.geom_type in ("Polygon", "MultiPolygon")
        if area and category in _TERRAIN and self.tree.query(shape, predicate="intersects").size:
            self.land[_TERRAIN[category]].append(shape)
        if not item["name"]:
            return
        for first, last in self._visits(shape, radius):
            path = sh.LineString(
                [self.edges[first].coords[0]] + [e.coords[-1] for e in self.edges[first : last + 1]]
            )
            projected, feature = nearest_points(path, shape)
            offset = projected.distance(feature)
            along = self.starts[first] + path.project(projected)
            relations = ["near"]
            if offset <= 100:
                relations.append("past")
            if area:
                if first == 0 and shape.contains(sh.Point(path.coords[0])):
                    relations.append("from")
                    along = 0
                if last == len(self.edges) - 1 and shape.contains(sh.Point(path.coords[-1])):
                    relations.append("to")
                    along = self.geo.length_m
                if (
                    "from" not in relations
                    and "to" not in relations
                    and path.relate_pattern(shape, "1********")
                ):
                    relations.append("via")
                if category == "lake" and offset > 0 and _parallel(path, shape.boundary):
                    relations.append("along")
            elif shape.geom_type in ("LineString", "MultiLineString") and _parallel(path, shape):
                relations.append("along")
            yield Evidence(
                "",
                kind,
                item["name"],
                item["source"],
                along,
                offset,
                category,
                tuple(relations),
                item["source"],
            )

    def project(self, records: Iterable[dict]) -> list[Evidence]:
        by_id: dict[str, dict[str, dict]] = defaultdict(dict)
        for record in records:
            if record["category"] in FACILITIES:
                continue
            by_id[record["source"]][record["geometry"]] = record
        results = []
        lat, lon = self.geo.start
        for key in sorted(by_id):
            variants = by_id[key]
            item = next(iter(variants.values()))
            shapes = []
            for wkb, part in variants.items():
                if part["category"] != item["category"] or part["name"] != item["name"]:
                    continue
                shape = sh.from_wkb(wkb)
                shift = round((lon - shape.centroid.x) / 360) * 360
                shapes.append(
                    affine_transform(
                        shape,
                        (
                            self.xscale,
                            0,
                            0,
                            _M_PER_DEGREE,
                            (shift - lon) * self.xscale,
                            -lat * _M_PER_DEGREE,
                        ),
                    )
                )
            # Clipped waterways may span several cache cells from different requests.
            shape = sh.union_all(shapes) if len(shapes) > 1 else shapes[0]
            results.extend(self._evidence(item, shape))
        for terrain, regions in self.land.items():
            covered = sh.union_all(regions)
            hits = self.tree.query(covered, predicate="intersects")
            distance = sum(covered.intersection(self.edges[i]).length for i in hits)
            share = distance / self.geo.length_m
            if share >= 0.4:
                results.append(
                    Evidence(
                        "", "terrain", terrain, f"OSM land use ({share:.0%})", category=terrain
                    )
                )
        return results
