"""Values at the boundaries between Komoot, local analysis and title generation."""

from dataclasses import dataclass

Point = tuple[float, float]  # latitude, longitude
Track = tuple[tuple[Point, ...], ...]


@dataclass(frozen=True)
class Tour:
    id: int
    name: str
    sport: str
    revision: str  # changed_at in UTC, empty when absent
    distance_m: float = 0.0
    visibility: str = ""

    def matches_detail(self, other: "Tour") -> bool:
        """Check all information supplied in a listing against a tour detail."""
        return (
            self.id == other.id
            and self.name == other.name
            and self.sport == other.sport
            and (not self.revision or self.revision == other.revision)
            and (not self.visibility or self.visibility == other.visibility)
            and (not self.distance_m or self.distance_m == other.distance_m)
        )


@dataclass(frozen=True)
class Highlight:
    name: str
    point: Point | None = None
    kind: str = ""
    poor_quality: bool = False
    flagged: bool = False


@dataclass(frozen=True)
class Place:
    reference: str
    name: str
    point: Point
    category: int


@dataclass(frozen=True)
class Stop:
    """One path entry, including existing links and private waypoint metadata."""

    index: int
    location: Point
    name: str = ""
    description: str = ""
    category: int | None = None
    reference: str = ""
    end_index: int | None = None
    protected: bool = False
    highlight: Highlight | None = None
    poi_location: Point | None = None


@dataclass(frozen=True)
class Detail:
    tour: Tour
    track: Track
    elevations: tuple[float | None, ...] = ()
    ascent_m: float | None = None
    descent_m: float | None = None
    difficulty: str = ""
    surfaces: tuple[str, ...] = ()
    way_types: tuple[str, ...] = ()
    waypoints: tuple[str, ...] = ()  # names
    highlights: tuple[str, ...] = ()  # references
    highlight_indices: tuple[tuple[str, int], ...] = ()
    waypoint_indices: tuple[int, ...] = ()
    surface_shares: tuple[tuple[str, float], ...] = ()
    way_type_shares: tuple[tuple[str, float], ...] = ()
    stops: tuple[Stop, ...] = ()
    timeline_complete: bool = False
    path_digest: str = ""
    potential_route_update: bool | None = None
    description: str = ""
    surface_intervals: tuple[tuple[str, int, int], ...] = ()
    routed_legs: tuple[tuple[int, int], ...] = ()
    route_info: tuple[tuple[str, int, int], ...] = ()

    @property
    def repeated_stop_index(self) -> bool:
        return len({stop.index for stop in self.stops}) != len(self.stops)


@dataclass(frozen=True)
class Evidence:
    id: str
    kind: str
    value: str
    source: str
    along_m: float | None = None
    offset_m: float | None = None
    category: str = ""
    relations: tuple[str, ...] = ()
    feature_id: str = ""


@dataclass(frozen=True)
class Decision:
    title: str
    rationale: str
    evidence: tuple[Evidence, ...]
    score: int = 100
    protected: bool = False
    title_policy: int = 0
