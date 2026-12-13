"""One interpretation of a route for naming, ride notes and stop selection.

These are editorial hints. They don't certify speed, difficulty, access or fitness.
Only independently supported measurements and place relations can be published.
"""

import math
from collections.abc import Sequence
from dataclasses import dataclass
from itertools import pairwise

from .geometry import Climb, Geometry
from .models import Detail, Evidence

CHARACTERS = frozenset(
    {
        "endurance",
        "climbing",
        "gravel",
        "mixed",
        "riverside",
        "urban",
        "recovery",
        "road",
        "touring",
    }
)
PAVED = frozenset("asphalt paved concrete paving_stones cobbles cobblestone cobblestones".split())
GRAVEL = frozenset({"gravel", "fine_gravel", "loose_gravel"})
UNPAVED = GRAVEL | frozenset(
    "unpaved unsealed compacted ground dirt earth grass sand mud rock natural natural_surface nature".split()
)


@dataclass(frozen=True)
class Ride:
    distance_km: float
    shape: str
    ascent_m: float | None
    climbing_m_per_km: float | None
    climbs: tuple[Climb, ...]
    unpaved_pct: float | None
    paved_pct: float | None
    traits: tuple[str, ...]

    @property
    def primary(self) -> str:
        return self.traits[0]

    @property
    def loop(self) -> bool:
        return self.shape == "loop"


def _elevation(detail: Detail, geo: Geometry) -> tuple[tuple[float, ...], float | None]:
    heights = tuple(h for h in detail.elevations if h is not None and math.isfinite(h))
    if len(heights) != len(detail.elevations) or len(heights) != len(geo.stations):
        heights = ()
    gain = detail.ascent_m
    if gain is None and heights:
        # Stations coincide at segment boundaries and repeated vertices.
        gain = sum(
            max(0, b - a)
            for (a, b), (start, end) in zip(pairwise(heights), pairwise(geo.stations))
            if end > start
        )
    return heights, gain if gain is not None and math.isfinite(gain) and gain >= 0 else None


def _shares(detail: Detail) -> dict[str, float]:
    shares = dict(detail.surface_shares)
    if (
        len(shares) != len(detail.surface_shares)
        or not all(0 <= f <= 1 for f in shares.values())
        or sum(shares.values()) > 1.001
    ):
        return {}
    return shares


def surroundings(geo: Geometry, evidence: Sequence[Evidence]) -> tuple[Evidence, ...]:
    """Reduce area evidence to traits without introducing extra title landmarks."""
    urban = any(e.kind == "terrain" and e.category == "urban" for e in evidence)
    riverside = any(
        e.kind == "terrain" and e.category == "riverside" and e.source == "OSM corridor"
        for e in evidence
    ) or any(
        e.kind == "natural"
        and e.category in {"river", "canal"}
        and "along" in e.relations
        and e.along_m is not None
        and 0 <= e.along_m <= geo.length_m
        and e.offset_m is not None
        and 0 <= e.offset_m <= 150
        for e in evidence
    )
    return tuple(
        Evidence("", "terrain", kind, "OSM corridor", category=kind)
        for kind, found in (("riverside", riverside), ("urban", urban))
        if found
    )


def analyze(
    detail: Detail, *, geo: Geometry | None = None, evidence: Sequence[Evidence] = ()
) -> Ride:
    geo = geo or Geometry(detail.track)
    reported = detail.tour.distance_m
    meters = reported if math.isclose(reported, geo.length_m, rel_tol=0.01) else geo.length_m
    km = meters / 1000
    heights, gain = _elevation(detail, geo)
    climbs = tuple(geo.climbs(list(heights))) if heights else ()
    if gain is not None and climbs and climbs[0].gain_m > gain:
        climbs = ()
    density = gain / km if gain is not None else None
    shares = _shares(detail)

    def percent(kinds: frozenset[str]) -> float | None:
        # Unknown distance never counts toward a surface. Absence of a bucket
        # only establishes zero when the known materials account for the ride.
        part = sum(v for k, v in shares.items() if k in kinds)
        if not part and sum(v for k, v in shares.items() if k in PAVED | UNPAVED) < 0.999:
            return None
        return min(100.0, part * 100)

    paved, unpaved = percent(PAVED), percent(UNPAVED)
    traits = []
    if km >= 80:
        traits.append("endurance")
    if (density is not None and density >= 10 and (gain or 0) >= 150) or (
        climbs and (climbs[0].gain_m >= 100 or (density or 0) >= 7)
    ):
        traits.append("climbing")
    if (percent(GRAVEL) or 0) >= 20:
        traits.append("gravel")
    elif (unpaved or 0) >= 10:
        traits.append("mixed")
    traits.extend(e.category for e in surroundings(geo, evidence))
    # Prefer low climbing density and continuous smooth surfaces for an easy
    # spin. Do not equate short distance or an absence of data with easy riding.
    smooth = sum(shares.get(k, 0) for k in ("asphalt", "paved", "concrete"))
    if (
        km <= 35
        and density is not None
        and density <= 5
        and smooth >= 0.85
        and not climbs
        and not detail.route_info
        and detail.difficulty.casefold() not in {"hard", "difficult", "expert"}
    ):
        traits.append("recovery")
    if smooth >= 0.9:
        traits.append("road")
    return Ride(km, geo.shape, gain, density, climbs, unpaved, paved, tuple(traits or ["touring"]))
