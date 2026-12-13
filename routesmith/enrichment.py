"""Gather route evidence for titles, briefings and waypoints."""

import hashlib
import math
import os
import time
from collections import defaultdict
from collections.abc import Callable, Iterator
from dataclasses import asdict, replace
from email.utils import parsedate_to_datetime
from urllib.parse import urlsplit

import requests

from . import maps, wikidata
from .ai import usable_place
from .anchors import Anchor, Library, eligible, insertable, match, stop_budget
from .cache import NOMINATIM_NEXT_CALL, Cache
from .geometry import Geometry
from .maps import label as _label, point as _point
from .models import Detail, Evidence, Highlight, Point, Track
from .rider import PAVED, analyze, surroundings

_OVERPASS = "https://overpass.private.coffee/api/interpreter"
_NEXTGIS = "https://overpass.nextgis.com"
_USER_AGENT = "Routesmith/2.2 (https://github.com/edgard/routesmith)"
_MAP_NAMES = {"overpass": "Overpass", "nextgis": "NextGIS"}


class MapUnavailable(RuntimeError):
    """A map provider could not supply the coverage required for this operation."""


def _check_map_error(name: str, message: str) -> None:
    """Some Overpass failures arrive as HTTP 200 HTML or a partial JSON response."""
    info = message[:4096].lower()
    if "unix_socket" in info and "no such file" in info:
        raise MapUnavailable(f"{name} database unavailable")
    if "query timed out" in info:
        raise MapUnavailable(f"{name} timed out")


def _rank(
    features: list[Evidence], length: float, farthest: float, summits: tuple[float, ...]
) -> Iterator[Evidence]:
    """Reserve places at key locations, then spread names across the ride."""

    def distance(e: Evidence, station: float) -> float:
        return math.hypot((e.along_m or 0) - station, e.offset_m or 0)

    places = [e for e in features if e.kind == "place"]
    if places:
        for station in (0, length, farthest):
            nearest = min(places, key=lambda e: (distance(e, station), e.source))
            if distance(nearest, station) <= 1500:
                yield nearest
        # A named settlement at the crest can otherwise disappear from
        # the shortlist when the ride also passes many urban neighbourhoods.
        for top in summits:
            nearby = [
                e
                for e in places
                if e.along_m is not None
                and abs(e.along_m - top) <= 750
                and e.offset_m is not None
                and e.offset_m <= 100
                and e.category in {"city", "town", "village"}
            ]
            if nearby:
                yield min(nearby, key=lambda e: (distance(e, top), e.source))

    buckets: dict[tuple[int, bool], list[Evidence]] = defaultdict(list)
    for e in features:
        section = min(7, int(8 * (e.along_m or 0) / length))
        buckets[section, e.kind == "place"].append(e)
    for group in buckets.values():
        group.sort(
            key=lambda e: (
                -bool(set(e.relations) & {"to", "via", "from", "along"}),
                e.offset_m or 0,
                e.source,
            )
        )
    for rank in range(max(map(len, buckets.values()), default=0)):
        for key in sorted(buckets):
            if rank < len(buckets[key]):
                yield buckets[key][rank]


def _cache_key(provider: str, *parts: str) -> str:
    digest = hashlib.sha256("\n".join(parts).encode()).hexdigest()
    return f"geo-v1:{provider}:{digest}"


def _retry_delay(header: str) -> float:
    try:
        if header.isdecimal():
            return float(header)
        return parsedate_to_datetime(header).timestamp() - time.time()
    except (ValueError, TypeError, OverflowError):
        raise RuntimeError("Provider requested a later retry") from None


class Enricher:
    def __init__(self, cache: Cache, highlight: Callable[[str], Highlight]):
        self.cache = cache
        self.highlight = highlight
        self.overpass = os.getenv("ROUTESMITH_OVERPASS_URL") or _OVERPASS
        self.reverse = os.getenv("ROUTESMITH_NOMINATIM_URL", "").strip()
        host = (urlsplit(self.reverse).hostname or "").rstrip(".")
        self.public = host == "nominatim.openstreetmap.org"
        self.http = requests.Session()
        self.http.headers["User-Agent"] = os.getenv("ROUTESMITH_USER_AGENT") or _USER_AGENT
        self.next_call: dict[str, float] = {}
        self.nextgis_key = os.getenv("ROUTESMITH_NEXTGIS_KEY", "")
        self.wikidata = wikidata.endpoint(
            os.getenv("ROUTESMITH_WIKIDATA_URL", wikidata.DEFAULT).strip()
        )
        self._library: Library | None = None
        self._allow_insert = False
        self.anchor_records: list[dict] = []
        self.culture_unavailable = False
        self._terrain: dict[Track, tuple[Evidence, ...]] = {}
        self.requests = 0
        self.cache_hits = 0
        self.failures: dict[str, int] = defaultdict(int)
        # Keep the actual causes for all affected tours in the current sync.
        self._offline: dict[str, str] = {}
        self._wikidata_retry_at = 0.0
        self.last_error = ""

    def close(self) -> None:
        self.http.close()

    def begin_sync(self) -> None:
        """Retry offline providers on a new run, respecting any Retry-After deadlines."""
        self._offline.clear()
        self._terrain.clear()
        self.failures.clear()
        self.last_error = ""

    def _fetch(self, provider: str, payload: dict[str, str]) -> object:
        reverse = provider == "nominatim"
        get = reverse or provider == "wikidata"
        name = _MAP_NAMES.get(provider, provider)
        url = self.reverse if reverse else self.overpass
        if provider == "wikidata":
            url = self.wikidata
        if provider == "nextgis":
            if not self.nextgis_key or not all(c.isalnum() or c in "-_." for c in self.nextgis_key):
                raise MapUnavailable("Invalid NextGIS credential")
            url = f"{_NEXTGIS}/{self.nextgis_key}/api/interpreter"
        public = reverse and self.public
        interval = (15.1 if public else 1.1) if reverse else 3.0
        reason = ""
        # A healthy backup can serve the same area immediately. Keep normal
        # retries when the primary is our only provider.
        fallback = provider == "overpass" and self.nextgis_key and "nextgis" not in self._offline
        attempts = 1 if fallback else 3
        for attempt in range(attempts):
            due = self.next_call.get(provider, 0)
            if public:
                stored = self.cache.get_geo(NOMINATIM_NEXT_CALL)
                if isinstance(stored, (int, float)):
                    due = max(due, stored)
            wait = due - time.time()
            if wait > 60:
                if not get:
                    raise MapUnavailable(f"{name} rate limited, retry later")
                raise RuntimeError(f"{name} rate limited, retry later")
            if wait > 0:
                time.sleep(wait)
            self.next_call[provider] = time.time() + interval
            if public:
                self.cache.put_geo(NOMINATIM_NEXT_CALL, self.next_call[provider])
            backoff = 2 ** (attempt + 1)
            try:
                self.requests += 1
                response = self.http.request(
                    "GET" if get else "POST",
                    url,
                    params=payload if get else None,
                    data=None if get else payload,
                    headers={"User-Agent": _USER_AGENT} if provider == "wikidata" else None,
                    timeout=(5, 15 if get else 40),
                    allow_redirects=False,
                )
            except requests.Timeout:
                # A full read timeout has already consumed the provider's query
                # budget. Fall back immediately instead of blocking every area.
                if not get:
                    raise MapUnavailable(f"{name} timed out") from None
                reason = "timeout"
            except requests.RequestException as exc:
                # Requests can wrap a body read timeout as a connection error.
                if not get and isinstance(exc, requests.ConnectionError):
                    raise MapUnavailable(f"{name} connection failed") from None
                reason = "connection failed"
            else:
                reason = f"HTTP {response.status_code}"
                if response.status_code == 200:
                    try:
                        data = response.json()
                    except ValueError:
                        # Overpass can return a backend runtime error as HTML
                        # with status 200. Retry on a fresh connection, without
                        # echoing the response body or a URL containing a key.
                        if get or "runtime error" not in response.text[:4096].lower():
                            raise RuntimeError(f"Invalid {name} JSON") from None
                        _check_map_error(name, response.text)
                        reason = "server error"
                        self.http.close()
                    else:
                        if not get and isinstance(data, dict):
                            _check_map_error(name, str(data.get("remark", "")))
                        return data
                elif not get and response.status_code not in (429, 500, 502, 503):
                    raise MapUnavailable(f"{name} unavailable ({reason})")
                elif response.status_code not in (408, 429, 500, 502, 503, 504):
                    raise RuntimeError(f"{provider} HTTP {response.status_code}")
                retry = response.headers.get("Retry-After")
                if retry:
                    backoff = max(backoff, _retry_delay(retry))
            self.next_call[provider] = max(self.next_call[provider], time.time() + backoff)
            if public:
                self.cache.put_geo(NOMINATIM_NEXT_CALL, self.next_call[provider])
        if fallback:
            raise MapUnavailable(f"{name} unavailable ({reason})")
        raise RuntimeError(f"{name} unavailable after three attempts ({reason})")

    def _records(self, geo: Geometry) -> list[dict]:
        self.last_error = ""
        endpoints = {"overpass": self.overpass, "nextgis": _NEXTGIS}
        providers = ["overpass", "nextgis"] if self.nextgis_key else ["overpass"]
        records = []
        missing = maps.cells(geo)

        def key(provider: str, cell: maps.Cell) -> str:
            return _cache_key("osm-area-v2", endpoints[provider], str(cell))

        # A temporary loss of the backup credential doesn't invalidate
        # previously validated map cells. Never send a query without the key.
        for provider in endpoints:
            for cell in sorted(missing):
                hit = self.cache.get_geo(key(provider, cell))
                if isinstance(hit, list):
                    self.cache_hits += 1
                    records.extend(hit)
                    missing.remove(cell)
        for batch in maps.batches(missing):
            causes = []
            for provider in providers:
                if provider in self._offline:
                    causes.append(self._offline[provider])
                    continue
                try:
                    data = self._fetch(provider, {"data": maps.query(batch)})
                    contents = maps.features(data, batch)
                except RuntimeError as error:
                    reason = str(error).replace("Overpass", _MAP_NAMES[provider])
                    causes.append(reason)
                    self.failures[provider] += 1
                    if isinstance(error, MapUnavailable) or self.failures[provider] >= 2:
                        self._offline[provider] = reason
                    continue
                self.failures[provider] = 0
                for cell, features in contents.items():
                    self.cache.put_geo(key(provider, cell), features)
                    records.extend(features)
                break
            else:
                self.last_error = " · ".join(causes)
                if len(self._offline) == len(providers):
                    break
        return records

    def _osm(self, geo: Geometry) -> list[Evidence]:
        records = self._records(geo)
        if not records:
            return []
        evidence = maps.Corridor(geo).project(records)
        if not self.last_error:
            self._terrain[geo.track] = surroundings(geo, evidence)
        return evidence

    def terrain(self, detail: Detail) -> tuple[Evidence, ...]:
        """Only anonymous, measured route context can supplement a title's citations."""
        return self._terrain.get(detail.track, ())

    def _places(self, point: Point, along: float) -> Iterator[Evidence]:
        """Only reverse-geocode key points, never a regular grid or the full track."""
        lat, lon = point
        key = _cache_key("nominatim", self.reverse, f"{lat:.6f},{lon:.6f}")
        labels = self.cache.get_geo(key)
        if isinstance(labels, dict):
            self.cache_hits += 1
        else:
            if self.public and self.cache.read_only:
                return
            try:
                data = self._fetch(
                    "nominatim",
                    {
                        "lat": f"{lat:.6f}",
                        "lon": f"{lon:.6f}",
                        "format": "jsonv2",
                        "zoom": "14",
                        "addressdetails": "1",
                    },
                )
            except RuntimeError:
                return
            if not isinstance(data, dict) or not isinstance(data.get("address"), dict):
                return
            labels = {}
            for options in (
                ("city", "town", "village", "hamlet", "municipality"),
                ("suburb", "quarter", "neighbourhood"),
            ):
                for category in options:
                    if label := _label(data["address"].get(category)):
                        labels[category] = label
                        break
            self.cache.put_geo(key, labels)
        for category, label in labels.items():
            yield Evidence(
                "", "place", label, "Nominatim", along, category=category, relations=("near",)
            )

    def _highlight(self, ref: str, geo: Geometry, indices: set[int]) -> Iterator[Evidence]:
        key = _cache_key("komoot-highlight-v2", ref)
        cached = self.cache.get_geo(key)
        if isinstance(cached, dict):
            self.cache_hits += 1
            item = Highlight(**cached)
        else:
            try:
                item = self.highlight(ref)
            except RuntimeError:
                self.last_error = self.last_error or "Komoot Highlight unavailable"
                return
            self.cache.put_geo(key, asdict(item))
        yield from self._highlight_facts(ref, geo, indices, item)

    def _highlight_facts(
        self, ref: str, geo: Geometry, indices: set[int], item: Highlight
    ) -> Iterator[Evidence]:
        name = _label(item.name)
        if not name or item.poor_quality or item.flagged:
            return
        segment = item.kind == "highlight_segment" or ref.startswith("hls:")
        along = offset = None
        if item.point is not None:
            try:
                point = _point(*item.point)
            except (TypeError, ValueError):
                return
            along, offset = geo.project(point)
            if offset > 300:
                return
            indices = {index for index in indices if geo.at_stop(index, point)}
        category = item.kind if item.kind in ("highlight_point", "highlight_segment") else ""
        relations = ()
        if offset is not None:
            relations = ("near", "past") if not segment and offset <= 100 else ("near",)
        evidence = Evidence(
            "", "highlight", name, "Komoot highlight", along, offset, category, relations, ref
        )
        if indices and not segment and item.point is not None:
            for index in sorted(indices):
                yield self._stop(geo, index, evidence)
        else:
            yield evidence

    @staticmethod
    def _stop(geo: Geometry, index: int, evidence: Evidence) -> Evidence:
        if index < 0 or index >= len(geo.stations):
            return evidence
        relation = "from" if index == 0 else "to" if index == len(geo.stations) - 1 else "via"
        return replace(
            evidence, along_m=geo.stations[index], offset_m=0.0, relations=(relation, "near")
        )

    def local(self, detail: Detail) -> list[Evidence]:
        """Build a local-only profile even for tours outside the target set."""
        return self._local(detail, Geometry(detail.track))

    def _local(self, detail: Detail, geo: Geometry) -> list[Evidence]:
        facts = geo.facts(detail.elevations)
        if geo.shape == "loop":
            farthest, _ = geo.project(geo.farthest)
            facts["farthest"] = f"{farthest / 1000:.1f} km along route"
        evidence = [
            Evidence("", k, v, "Geometry", category=v if k == "terrain" else "")
            for k, v in facts.items()
            if v
        ]

        def shares(pairs: tuple[tuple[str, float], ...], labels: tuple[str, ...]) -> str:
            if pairs:
                return ", ".join(f"{key} {fraction:.1%}" for key, fraction in pairs)
            return ", ".join(labels)

        metadata = {
            "sport": detail.tour.sport,
            "difficulty": detail.difficulty,
            "surface": shares(detail.surface_shares, detail.surfaces),
            "way_type": shares(detail.way_type_shares, detail.way_types),
        }
        for label, kinds, threshold in (("gravel", {"gravel"}, 0.4), ("paved", PAVED, 0.8)):
            if sum(v for k, v in detail.surface_shares if k in kinds) >= threshold:
                evidence.append(Evidence("", "terrain", label, "Komoot surface", category=label))
        for kind, value in (("ascent", detail.ascent_m), ("descent", detail.descent_m)):
            if value is not None and math.isfinite(value) and value >= 0:
                metadata[kind] = f"{value:.0f} m"
        evidence.extend(Evidence("", k, v, "Komoot") for k, v in metadata.items() if v)
        # A custom or unlinked planner point can be a home address or private
        # instruction. Only a timeline-confirmed POI may supply a Komoot name.
        pois = {
            (s.index, s.name.strip())
            for s in detail.stops
            if detail.timeline_complete
            and s.reference.startswith("poi:")
            and s.highlight is None
            and s.end_index is None
            and geo.at_stop(s.index, s.location)
        }
        seen = set()
        for index, waypoint in zip(detail.waypoint_indices, detail.waypoints):
            if (index, waypoint.strip()) not in pois:
                continue
            name = _label(waypoint)
            if name and (name.casefold(), index) not in seen:
                seen.add((name.casefold(), index))
                evidence.append(
                    self._stop(geo, index, Evidence("", "waypoint", name, "Komoot waypoint"))
                )
        # Komoot can list a Highlight only once in the timeline for a route
        # that visits it more than once. Keep each verified visit distinct.
        embedded = {s.reference: s.highlight for s in detail.stops if s.highlight}
        for ref, item in embedded.items():
            indices = {i for reference, i in detail.highlight_indices if reference == ref}
            evidence.extend(self._highlight_facts(ref, geo, indices, item))
        return [replace(e, id=f"e{i}") for i, e in enumerate(evidence, 1)]

    def build(self, detail: Detail) -> list[Evidence]:
        geo = Geometry(detail.track)
        farthest, _ = geo.project(geo.farthest)
        evidence = self._local(detail, geo)
        features = self._osm(geo)
        map_error = self.last_error
        embedded = {s.reference for s in detail.stops if s.highlight}
        for ref in dict.fromkeys(detail.highlights):
            if ref in embedded:
                continue
            indices = {i for reference, i in detail.highlight_indices if reference == ref}
            evidence.extend(self._highlight(ref, geo, indices))
        if self.reverse and (not self.public or detail.tour.visibility == "public"):
            anchors = {geo.start: 0.0, geo.farthest: farthest}
            anchors.setdefault(geo.end, geo.length_m)
            for point, station in anchors.items():
                evidence.extend(self._places(point, station))
        evidence.extend(e for e in features if e.kind == "terrain")
        candidates = [e for e in features if e.kind != "terrain"]
        ride = analyze(detail, geo=geo, evidence=features)
        summits = tuple(c.end_m for c in ride.climbs[:3])
        seen: set[Evidence] = set()
        for feature in _rank(candidates, geo.length_m, farthest, summits):
            if feature not in seen:
                evidence.append(feature)
                seen.add(feature)
            if len(seen) >= 24:
                break
        if self.last_error and not any(map(usable_place, evidence)):
            if map_error:
                raise MapUnavailable(self.last_error)
            raise RuntimeError(self.last_error)
        return [replace(e, id=f"e{i}") for i, e in enumerate(evidence, 1)]

    def prepare_library(self, details: list[Detail], *, allow_insert: bool = False) -> None:
        """Collect shared stretches and existing labels locally, without provider requests."""
        self._library = Library(details)
        self._allow_insert = allow_insert

    def anchors(self, detail: Detail, limit: int | None = None) -> list[Anchor]:
        """Rank verified stops within the remaining budget before looking up Wikidata."""
        self.last_error = ""
        self.anchor_records = []
        self.culture_unavailable = False
        if limit is None:
            limit = stop_budget(detail)
        if limit <= 0:
            return []
        stops = eligible(detail)
        additional = set()
        if self._allow_insert and detail.routed_legs:
            additional = {
                i
                for i in insertable(detail)
                if any(start < i < end for start, end in detail.routed_legs)
            }
        if not stops and not additional:
            return []
        geo = Geometry(detail.track)
        # A duplicated start/end sample can look like an intermediate path index.
        stops = [stop for stop in stops if 0 < geo.stations[stop.index] < geo.length_m]
        if not stops and not additional:
            return []
        records = self._records(geo)
        if self.last_error:
            return []
        if geo.track not in self._terrain:
            relevant = [
                r
                for r in records
                if r.get("key") in {"landuse", "waterway"}
                and r.get("category") in {"river", "canal", "residential", "commercial"}
            ]
            features = maps.Corridor(geo).project(relevant) if relevant else []
            self._terrain[geo.track] = surroundings(geo, features)
        anchors = match(
            detail,
            geo,
            stops,
            records,
            additional=additional,
            library=self._library,
            limit=limit,
            ride=analyze(detail, geo=geo, evidence=self.terrain(detail)),
        )
        # Native place lookup needs the same nearby objects, including competing
        # same-name features. Avoid a second fetch or deserialization of the area.
        selected = {(a.category, a.name) for a in anchors}
        self.anchor_records = [
            row for row in records if (row.get("category"), row.get("name")) in selected
        ]

        def lookup(query: dict[str, str]) -> object:
            if self._wikidata_retry_at > time.time():
                raise MapUnavailable("Wikidata cooling down")
            return self._fetch("wikidata", query)

        try:
            anchors, hits = wikidata.enrich(anchors, self.cache, self.wikidata, lookup)
        except RuntimeError:
            # Optional cultural context cannot invalidate a verified OSM stop
            # or suppress facts confirmed on a previous lookup.
            self.culture_unavailable = True
            now = time.time()
            if self._wikidata_retry_at <= now:
                self._wikidata_retry_at = now + 60
            anchors, hits = wikidata.enrich(anchors, self.cache, self.wikidata, None)
        self.cache_hits += hits
        return anchors
