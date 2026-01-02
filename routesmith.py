#!/usr/bin/env python3
"""
Routesmith

Enrich and manage your Komoot planned tours.

Features:
  - Download GPX files for all planned tours
  - Deduplicate routes (keeps oldest, deletes newer duplicates)
  - Enrich GPX files with nearby POIs from OpenStreetMap
  - Rename routes using AI-powered suggestions

Usage:
    routesmith.py [OPTIONS] [COMMAND]

Commands:
    (default)   Same as sync
    sync        Run all steps: download, dedupe, enrich, rename
    download    Download GPX files for planned tours
    dedupe      Find and delete duplicate routes
    enrich      Add POIs to GPX files
    rename      AI-powered route renaming

Global Options:
    --dry-run           Preview changes without executing
    --yes, -y           Skip confirmation prompts
    --limit N, -n N     Limit number of routes to process
    --force             Force re-process already processed routes

Environment Variables:
    OPENAI_API_KEY   API key for authentication (required)
    OPENAI_API_BASE  API endpoint URL (optional, defaults to OpenAI)
    OPENAI_MODEL     Model name (optional, default: gpt-5-mini)
"""

import json
import logging
import os
import re
import sys
import time
import traceback
import unicodedata
import atexit
from collections import defaultdict
from dataclasses import dataclass, field
from datetime import datetime
from enum import Enum
from getpass import getpass
from pathlib import Path
from typing import Annotated, Any, Optional

import gpxpy
import gpxpy.gpx
import requests
import typer
from haversine import Unit, haversine
from kompy import KomootConnector
from kompy.constants.tour_object_types import TourObjectTypes
from openai import OpenAI
from requests.adapters import HTTPAdapter
from requests_ratelimiter import LimiterSession
from rich.console import Console
from rich.panel import Panel
from rich.progress import BarColumn, Progress, SpinnerColumn, TaskProgressColumn, TextColumn
from rich.table import Table
from urllib3.util.retry import Retry


# =============================================================================
# Logging Configuration
# =============================================================================

# Suppress HTTP library logs by default (will be enabled in debug mode)
logging.getLogger("urllib3").setLevel(logging.WARNING)
logging.getLogger("requests").setLevel(logging.WARNING)
logging.getLogger("requests_ratelimiter").setLevel(logging.WARNING)
logging.getLogger("httpx").setLevel(logging.WARNING)
logging.getLogger("httpcore").setLevel(logging.WARNING)
logging.getLogger("openai").setLevel(logging.WARNING)


# =============================================================================
# Constants
# =============================================================================

# Paths - use XDG directories for app data
APP_NAME = "routesmith"
XDG_DATA_HOME = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share"))
DATA_DIR = XDG_DATA_HOME / APP_NAME
ROUTES_DIR = Path("routes")
KOMOOT_CREDS_FILE = DATA_DIR / "credentials.json"
TOURS_METADATA_FILE = DATA_DIR / "tours.json"

# HTTP
HTTP_USER_AGENT = "Routesmith/1.0 (https://github.com/edgard/routesmith)"

# Route analysis
LOOP_DISTANCE_THRESHOLD_M = 500

# Nominatim reverse geocoding
NOMINATIM_URL = "https://nominatim.openstreetmap.org/reverse"

# Route renaming - sample points scale with distance
RENAME_MIN_SAMPLE_POINTS = 10
RENAME_MAX_SAMPLE_POINTS = 50

# Overpass API
OVERPASS_URL = "https://overpass-api.de/api/interpreter"
OVERPASS_TIMEOUT = 600  # 10 minutes
OVERPASS_RATE_LIMIT_DELAY = 15
OVERPASS_MAX_POINTS_PER_CHUNK = 35

# POI scaling
POI_MAX_SAMPLE_POINTS = 200
POI_BASE_DISTANCE_KM = 20.0
POI_MIN_SCALE = 0.5
POI_MAX_SCALE = 2.5

# AI POI description enhancement
AI_POI_DESCRIPTION_PROMPT = """Enhance POI descriptions for a cycling route.

Route: {route_name} ({route_distance_km:.1f} km).

POIs:
{pois_json}

Add a "description" field (max 60 chars) to each POI:
- Utilitarian: mention if free/public
- Cultural/historic: brief significance
- Generic names: what's notable

Return JSON array with all original fields plus "description". ONLY JSON."""

# Ensure directories exist
DATA_DIR.mkdir(parents=True, exist_ok=True)
ROUTES_DIR.mkdir(exist_ok=True)


# =============================================================================
# Data Structures
# =============================================================================

@dataclass(frozen=True)
class Route:
    """A Komoot tour with metadata and GPX path."""
    id: str
    name: str
    distance: float
    gpx_path: Path | None = None


@dataclass
class DuplicateGroup:
    """A group of duplicate routes."""
    routes: list[Route]
    keep: Route | None = None
    delete: list[Route] = field(default_factory=list)


@dataclass
class POICategory:
    """A POI category to query from OpenStreetMap."""
    name: str
    osm_key: str
    osm_value: str
    base_radius_m: int
    base_limit: int
    symbol: str


@dataclass
class ScaledPOISettings:
    """POI settings scaled for a specific route distance."""
    sample_distance_m: float
    total_limit: int
    radius_scale: float
    limit_scale: float


@dataclass
class HTTPClientConfig:
    """Configuration for an HTTP client with retry and rate limiting."""
    timeout: float = 30.0
    max_retries: int = 3
    backoff_factor: float = 1.0
    backoff_jitter: float = 0.5
    backoff_max: float = 60.0
    status_forcelist: tuple[int, ...] = (429, 500, 502, 503, 504)
    rate_limit_per_second: float | None = None


class HTTPClient:
    """HTTP client with retry, exponential backoff, jitter, and optional rate limiting."""

    def __init__(self, config: HTTPClientConfig | None = None):
        self.config = config or HTTPClientConfig()
        self._session = self._create_session()

    def _create_session(self) -> requests.Session:
        if self.config.rate_limit_per_second:
            session = LimiterSession(per_second=self.config.rate_limit_per_second)
        else:
            session = requests.Session()

        retry = Retry(
            total=self.config.max_retries,
            backoff_factor=self.config.backoff_factor,
            backoff_jitter=self.config.backoff_jitter,
            backoff_max=self.config.backoff_max,
            status_forcelist=list(self.config.status_forcelist),
            allowed_methods=["GET", "POST", "PUT", "DELETE"],
            raise_on_status=False,
        )
        adapter = HTTPAdapter(max_retries=retry)
        session.mount("https://", adapter)
        session.mount("http://", adapter)
        session.headers["User-Agent"] = HTTP_USER_AGENT

        return session

    def get(self, url: str, raise_for_status: bool = True, **kwargs) -> requests.Response:
        return self._request("GET", url, raise_for_status=raise_for_status, **kwargs)

    def post(self, url: str, raise_for_status: bool = True, **kwargs) -> requests.Response:
        return self._request("POST", url, raise_for_status=raise_for_status, **kwargs)

    def _request(self, method: str, url: str, raise_for_status: bool = True, **kwargs) -> requests.Response:
        kwargs.setdefault("timeout", self.config.timeout)
        response = self._session.request(method, url, **kwargs)
        if raise_for_status:
            response.raise_for_status()
        return response

    def close(self):
        self._session.close()


# POI categories (utilitarian first for priority)
UTILITARIAN_POIS = [
    POICategory("Drinking Water", "amenity", "drinking_water", 150, 10, "Drinking Water"),
    POICategory("Toilets", "amenity", "toilets", 150, 8, "Restroom"),
    POICategory("Bike Repair", "amenity", "bicycle_repair_station", 200, 5, "Bike Trail"),
    POICategory("Bike Shop", "shop", "bicycle", 300, 5, "Shopping Center"),
    POICategory("Shelter", "amenity", "shelter", 200, 5, "Campground"),
]
UTILITARIAN_POI_NAMES = {c.name for c in UTILITARIAN_POIS}
UTILITARIAN_MIN_DISTANCE_M = 250  # Minimum distance between same-type utilitarian POIs

INTEREST_POIS = [
    # Major attractions
    POICategory("Castle", "historic", "castle", 400, 3, "Building"),
    POICategory("Viewpoint", "tourism", "viewpoint", 300, 4, "Scenic Area"),
    POICategory("Museum", "tourism", "museum", 300, 3, "Museum"),
    POICategory("Attraction", "tourism", "attraction", 300, 3, "Flag, Blue"),
    POICategory("Waterfall", "waterway", "waterfall", 400, 2, "Scenic Area"),
    # Secondary attractions
    POICategory("Peak", "natural", "peak", 400, 2, "Summit"),
    POICategory("Archaeological Site", "historic", "archaeological_site", 300, 2, "Skull and Crossbones"),
    POICategory("Lighthouse", "man_made", "lighthouse", 400, 2, "Light"),
    POICategory("Memorial", "historic", "memorial", 200, 2, "Flag, Blue"),
    POICategory("Windmill", "man_made", "windmill", 300, 2, "Building"),
    POICategory("Watermill", "man_made", "watermill", 300, 2, "Building"),
]

ALL_POI_CATEGORIES = UTILITARIAN_POIS + INTEREST_POIS


# =============================================================================
# HTTP Clients
# =============================================================================

# Pre-configured HTTP clients for external APIs
overpass_client = HTTPClient(HTTPClientConfig(
    timeout=OVERPASS_TIMEOUT + 30,
    max_retries=5,
    backoff_factor=2.0,
    backoff_jitter=1.0,
    backoff_max=120.0,
))

nominatim_client = HTTPClient(HTTPClientConfig(
    timeout=30.0,
    max_retries=3,
    backoff_factor=1.0,
    backoff_jitter=0.5,
    rate_limit_per_second=1.0,
))

# Register cleanup on exit
atexit.register(lambda: overpass_client.close())
atexit.register(lambda: nominatim_client.close())


# =============================================================================
# Utilities
# =============================================================================

# Rich console for terminal output
console = Console()


def print_header(text: str):
    """Print a prominent section header."""
    console.print()
    console.print(Panel(f"[bold]{text.upper()}[/bold]", style="magenta", expand=False))
    console.print()


def print_success(text: str):
    """Print a success message."""
    console.print(f"[green]✓[/green] {text}")


def print_error(text: str):
    """Print an error message."""
    console.print(f"[red]✗[/red] {text}")


def print_warning(text: str):
    """Print a warning message."""
    console.print(f"[yellow]⚠[/yellow] {text}")


def print_info(text: str):
    """Print an info message."""
    console.print(f"[cyan]ℹ[/cyan] {text}")


def print_debug(text: str):
    """Print a debug message (only when debug mode enabled)."""
    if _ctx.debug:
        console.print(f"[dim]DEBUG: {text}[/dim]")


# Note: Within Progress contexts, use inline rich markup with progress.console.print()
# since the helper functions above print to the main console, not the progress console.
# Style conventions:
#   - Success: [green]✓[/green]
#   - Error:   [red]✗[/red]
#   - Warning: [yellow]⚠[/yellow]
#   - Info:    [cyan]ℹ[/cyan]


def truncate_name(name: str, max_length: int = 40) -> str:
    """Truncate name with ellipsis if longer than max_length."""
    if len(name) <= max_length:
        return name
    return name[:max_length - 3] + "..."


@dataclass
class AppContext:
    """Shared context for CLI commands."""
    dry_run: bool = False
    yes: bool = False
    limit: Optional[int] = None
    debug: bool = False


# Global context storage (initialized early for print_debug availability)
_ctx: AppContext = AppContext()


def load_json(filepath: Path) -> Any | None:
    """Load JSON file, return None if not found or invalid."""
    if not filepath.exists():
        return None
    try:
        with open(filepath) as f:
            return json.load(f)
    except Exception as e:
        print_warning(f"Error loading {filepath}: {e}")
        return None


def save_json(data: dict | list, filepath: Path) -> bool:
    """Save data to JSON file atomically. Returns success."""
    tmp_path = filepath.with_suffix('.tmp')
    try:
        with open(tmp_path, 'w') as f:
            json.dump(data, f, indent=2, ensure_ascii=False)
        tmp_path.replace(filepath)
        return True
    except Exception as e:
        print_warning(f"Error saving {filepath}: {e}")
        if tmp_path.exists():
            tmp_path.unlink()
        return False


def parse_gpx(gpx_path: Path) -> gpxpy.gpx.GPX | None:
    """Parse a GPX file, return None on error."""
    try:
        with open(gpx_path) as f:
            return gpxpy.parse(f)
    except Exception:
        return None


def get_gpx_points(gpx: gpxpy.gpx.GPX) -> list | None:
    """Extract all track points from GPX (all segments), return None if invalid."""
    if not gpx.tracks or not gpx.tracks[0].segments:
        return None
    points = []
    for segment in gpx.tracks[0].segments:
        points.extend(segment.points)
    return points if len(points) >= 2 else None


def find_gpx_for_tour(tour_id: str | int) -> Path | None:
    """Find GPX file for a tour (prefers renamed files over original)."""
    tour_id = str(tour_id)

    # Look for all files matching pattern *_TOURID.gpx
    matches = list(ROUTES_DIR.glob(f"*_{tour_id}.gpx"))
    original = ROUTES_DIR / f"komoot_{tour_id}.gpx"

    # Filter out the original if we have renamed alternatives
    renamed = [m for m in matches if m != original]
    if renamed:
        return renamed[0]

    # Fall back to original
    if original.exists():
        return original

    return None


# =============================================================================
# Komoot Client
# =============================================================================

class KomootClient:
    """Wrapper around kompy.KomootConnector."""

    def __init__(self):
        self.connector: KomootConnector | None = None
        self.credentials = load_json(KOMOOT_CREDS_FILE)

    def authenticate(self) -> bool:
        """Authenticate with Komoot, prompting for credentials if needed."""
        print_header("KOMOOT AUTHENTICATION")

        if self.credentials:
            email = self.credentials.get('email')
            password = self.credentials.get('password')
            if email and password:
                print_info("Found stored credentials, attempting login...")
                try:
                    self.connector = KomootConnector(email=email, password=password)
                    print_success("Authentication successful!")
                    return True
                except Exception as e:
                    print_warning(f"Stored credentials failed: {e}")
            else:
                print_warning("Stored credentials file is incomplete, re-prompting...")

        console.print()
        print_warning("Credentials will be stored in plain text.")
        print_warning(f"Location: {KOMOOT_CREDS_FILE}")
        console.print()

        email = input("Komoot email: ").strip()
        password = getpass("Komoot password: ")

        try:
            self.connector = KomootConnector(email=email, password=password)
            self.credentials = {
                'email': email,
                'password': password,
                'user_id': self.connector.authentication.get_username()
            }
            save_json(self.credentials, KOMOOT_CREDS_FILE)
            print_success("Authentication successful!")
            return True
        except Exception as e:
            print_error(f"Authentication failed: {e}")
            return False

    def get_planned_tours(self) -> list[dict]:
        """Fetch all planned tours from Komoot."""
        print_info("Fetching planned tours from Komoot...")
        assert self.connector is not None

        try:
            user_id = self.credentials.get('user_id') if self.credentials else None
            all_tours = self.connector.get_tours(user_identifier=user_id, sort_field='date')

            # Preserve existing metadata
            existing_data = load_json(TOURS_METADATA_FILE)
            if not isinstance(existing_data, list):
                existing_data = []
            existing_by_id = {str(t['id']): t for t in existing_data if isinstance(t, dict) and 'id' in t}

            planned_tours = []
            for tour in all_tours:
                if tour.type != 'tour_planned':
                    continue

                tour_data = {
                    'id': tour.id,
                    'name': tour.name,
                    'distance': tour.distance,
                    'type': tour.type,
                    'sport': getattr(tour, 'sport', None)
                }

                # Preserve renamed_at and original_name
                existing = existing_by_id.get(str(tour.id))
                if existing:
                    for key in ('renamed_at', 'original_name'):
                        if key in existing:
                            tour_data[key] = existing[key]

                planned_tours.append(tour_data)

            print_success(f"Found {len(planned_tours)} planned tours")
            save_json(planned_tours, TOURS_METADATA_FILE)
            return planned_tours

        except Exception as e:
            print_error(f"Error fetching tours: {e}")
            return []

    def download_tour_gpx(self, tour_id: str | int) -> Path | None:
        """Download GPX for a tour (skips if already exists)."""
        tour_id = str(tour_id)
        gpx_path = ROUTES_DIR / f"komoot_{tour_id}.gpx"
        if gpx_path.exists():
            return gpx_path

        assert self.connector is not None

        try:
            gpx = self.connector.get_tour_by_id(
                tour_identifier=tour_id,
                object_type=TourObjectTypes.GPX
            )
            with open(gpx_path, 'w') as f:
                f.write(gpx.to_xml())  # type: ignore[union-attr]
            return gpx_path
        except Exception as e:
            print_warning(f"Error downloading GPX for tour {tour_id}: {e}")
            return None

    def delete_tour(self, tour_id: str | int) -> bool:
        """Delete a tour from Komoot."""
        assert self.connector is not None
        try:
            self.connector.delete_tour(tour_id=int(tour_id))
            return True
        except Exception as e:
            print_warning(f"Error deleting tour {tour_id}: {e}")
            return False


# =============================================================================
# Duplicate Detection
# =============================================================================

def are_routes_duplicate(route1: Route, route2: Route) -> bool:
    """
    Check if two routes are duplicates based on GPX coordinates.

    Uses dynamic thresholds based on route length:
    - Endpoint threshold: 1% of route (100-300m)
    - Sample threshold: 1.5% of route (150-500m)
    - Sample count: 8-20 based on length
    - Max mismatches: 50% of samples
    """
    if not route1.gpx_path or not route2.gpx_path:
        return False
    if not route1.gpx_path.exists() or not route2.gpx_path.exists():
        return False

    try:
        gpx1, gpx2 = parse_gpx(route1.gpx_path), parse_gpx(route2.gpx_path)
        if not gpx1 or not gpx2:
            return False

        points1, points2 = get_gpx_points(gpx1), get_gpx_points(gpx2)
        if not points1 or not points2:
            return False

        # Dynamic thresholds
        avg_distance = (route1.distance + route2.distance) / 2
        avg_distance_km = avg_distance / 1000

        endpoint_threshold = max(100, min(300, avg_distance * 0.01))
        sample_threshold = max(150, min(500, avg_distance * 0.015))

        if avg_distance_km < 10:
            num_samples = 8
        elif avg_distance_km < 30:
            num_samples = 10
        elif avg_distance_km < 60:
            num_samples = 15
        else:
            num_samples = 20

        # Validate we have enough samples for comparison
        if num_samples < 2:
            return False

        # Check point count similarity (within 25%)
        count_diff = abs(len(points1) - len(points2)) / max(len(points1), len(points2))
        if count_diff > 0.25:
            return False

        # Check start/end proximity
        start1 = (points1[0].latitude, points1[0].longitude)
        start2 = (points2[0].latitude, points2[0].longitude)
        if haversine(start1, start2, unit=Unit.METERS) > endpoint_threshold:
            return False

        end1 = (points1[-1].latitude, points1[-1].longitude)
        end2 = (points2[-1].latitude, points2[-1].longitude)
        if haversine(end1, end2, unit=Unit.METERS) > endpoint_threshold:
            return False

        # Check sample points (allow 50% mismatches)
        mismatches = 0
        max_mismatches = num_samples // 2

        for i in range(num_samples):
            # Safely calculate indices (guard against num_samples == 1)
            divisor = max(1, num_samples - 1)
            idx1 = int((i / divisor) * (len(points1) - 1))
            idx2 = int((i / divisor) * (len(points2) - 1))
            p1 = (points1[idx1].latitude, points1[idx1].longitude)
            p2 = (points2[idx2].latitude, points2[idx2].longitude)

            if haversine(p1, p2, unit=Unit.METERS) > sample_threshold:
                mismatches += 1
                if mismatches > max_mismatches:
                    return False

        return True

    except Exception as e:
        print_warning(f"Error comparing routes: {e}")
        return False


def find_duplicate_groups(routes: list[Route]) -> list[DuplicateGroup]:
    """Find all duplicate groups using transitive closure."""
    print_header("FINDING DUPLICATES")

    assigned: set[Route] = set()
    groups: list[DuplicateGroup] = []
    comparisons = 0

    with Progress(
        SpinnerColumn(),
        TextColumn("[progress.description]{task.description}"),
        BarColumn(),
        TaskProgressColumn(),
        console=console,
    ) as progress:
        task = progress.add_task("Comparing routes", total=len(routes))

        for i, route1 in enumerate(routes):
            if route1 in assigned:
                progress.advance(task)
                continue

            group = DuplicateGroup(routes=[route1])
            assigned.add(route1)

            # Expand group transitively
            added_new = True
            while added_new:
                added_new = False
                for j in range(i + 1, len(routes)):
                    route2 = routes[j]
                    if route2 in assigned:
                        continue

                    for group_route in group.routes:
                        comparisons += 1
                        if are_routes_duplicate(group_route, route2):
                            group.routes.append(route2)
                            assigned.add(route2)
                            progress.console.print(
                                f"  [cyan]Duplicate:[/cyan] {group_route.name} ≈ {route2.name}"
                            )
                            added_new = True
                            break

            if len(group.routes) > 1:
                groups.append(group)

            progress.advance(task)

    print_info(f"Total comparisons: {comparisons}")
    print_success(f"Found {len(groups)} duplicate groups")
    return groups


def select_routes_to_keep(groups: list[DuplicateGroup]):
    """Select oldest route (lowest ID) to keep in each group."""
    for group in groups:
        sorted_routes = sorted(group.routes, key=lambda r: int(r.id))
        group.keep = sorted_routes[0]
        group.delete = sorted_routes[1:]


# =============================================================================
# POI Enrichment
# =============================================================================

def calculate_poi_settings(route_distance_km: float) -> ScaledPOISettings:
    """Calculate POI settings scaled to route distance."""
    scale = route_distance_km / POI_BASE_DISTANCE_KM
    scale = max(POI_MIN_SCALE, min(POI_MAX_SCALE, scale))

    if route_distance_km < 10:
        sample_distance = 300
    elif route_distance_km < 30:
        sample_distance = 500
    elif route_distance_km < 60:
        sample_distance = 750
    else:
        sample_distance = 1000

    total_limit = max(15, min(60, int(30 * scale)))
    radius_scale = max(0.8, min(1.5, 0.8 + scale * 0.2))

    return ScaledPOISettings(
        sample_distance_m=sample_distance,
        total_limit=total_limit,
        radius_scale=radius_scale,
        limit_scale=scale,
    )


def sample_route_points(
    gpx_path: Path,
    sample_distance_m: float,
    max_points: int = POI_MAX_SAMPLE_POINTS
) -> list[tuple[float, float]]:
    """Sample points along route at regular distance intervals."""
    gpx = parse_gpx(gpx_path)
    if not gpx:
        return []

    points = get_gpx_points(gpx)
    if not points:
        return []

    sampled: list[tuple[float, float]] = []
    accumulated = 0.0
    last_point = None

    for point in points:
        current = (point.latitude, point.longitude)

        if last_point is None:
            sampled.append(current)
            last_point = current
            continue

        accumulated += haversine(last_point, current, unit=Unit.METERS)

        if accumulated >= sample_distance_m:
            sampled.append(current)
            accumulated = 0.0
            if len(sampled) >= max_points:
                break

        last_point = current

    # Include end point if not too close to last sampled point
    end = (points[-1].latitude, points[-1].longitude)
    if sampled and len(sampled) <= max_points:
        last = sampled[-1]
        if haversine(last, end, unit=Unit.METERS) > 10:  # Skip if within 10m
            sampled.append(end)

    return sampled


def build_overpass_query(
    sample_points: list[tuple[float, float]],
    categories: list[POICategory],
    radius_scale: float
) -> str:
    """Build Overpass QL query for POIs near route."""
    if not sample_points or not categories:
        return ""

    print_debug(f"Building Overpass query: {len(sample_points)} points, {len(categories)} categories, radius_scale={radius_scale:.2f}")

    coords = ",".join(f"{lat},{lon}" for lat, lon in sample_points)
    parts = [
        f'  node["{c.osm_key}"="{c.osm_value}"](around:{int(c.base_radius_m * radius_scale)},{coords});'
        for c in categories
    ]

    query = f"[out:json][timeout:{OVERPASS_TIMEOUT}];\n(\n" + "\n".join(parts) + "\n);\nout body;"
    print_debug(f"Query size: {len(query)} bytes")
    return query


def query_overpass_chunk(query: str, chunk_info: str = "") -> dict:
    """Execute Overpass query. Raises RuntimeError on failure."""
    chunk_label = f" ({chunk_info})" if chunk_info else ""
    print_debug(f"Executing Overpass query{chunk_label}")
    
    try:
        response = overpass_client.post(OVERPASS_URL, data={"data": query}, raise_for_status=False)
        
        print_debug(f"Overpass response{chunk_label}: HTTP {response.status_code}")

        if response.status_code == 429:
            raise RuntimeError(
                f"Overpass API rate limited{chunk_label}: server busy, retry later"
            )
        if response.status_code == 504:
            raise RuntimeError(
                f"Overpass API timeout/resource exceeded{chunk_label}: "
                "query too complex or server overloaded"
            )

        response.raise_for_status()
        data = response.json()
        elements = data.get("elements", [])
        print_debug(f"Overpass result{chunk_label}: {len(elements)} elements")
        return data
    except requests.exceptions.RequestException as e:
        print_debug(f"Overpass request exception{chunk_label}: {type(e).__name__}")
        if _ctx.debug:
            print_debug(f"Traceback:\n{traceback.format_exc()}")
        raise RuntimeError(f"Overpass API failed{chunk_label}: {e}") from e
    except json.JSONDecodeError as e:
        print_debug(f"Overpass JSON decode error{chunk_label}")
        if _ctx.debug:
            print_debug(f"Traceback:\n{traceback.format_exc()}")
        raise RuntimeError(f"Invalid JSON from Overpass{chunk_label}: {e}") from e


def parse_overpass_elements(
    elements: list[dict],
    categories: list[POICategory]
) -> list[dict[str, Any]]:
    """Parse Overpass response into POI dicts."""
    pois = []
    cat_lookup = {(c.osm_key, c.osm_value): c for c in categories}

    for elem in elements:
        if elem.get("type") != "node":
            continue

        osm_id, lat, lon = elem.get("id"), elem.get("lat"), elem.get("lon")
        if not all([osm_id, lat, lon]):
            continue

        tags = elem.get("tags", {})
        cat = None
        for (key, val), c in cat_lookup.items():
            if tags.get(key) == val:
                cat = c
                break

        if not cat:
            continue

        name = tags.get("name") or tags.get("name:en") or tags.get("description") or cat.name
        pois.append({
            "osm_id": osm_id,
            "lat": lat,
            "lon": lon,
            "name": name,
            "category": cat.name,
            "symbol": cat.symbol,
            "osm_key": cat.osm_key,
            "osm_value": cat.osm_value,
        })

    return pois


def query_overpass_pois(
    sample_points: list[tuple[float, float]],
    categories: list[POICategory],
    radius_scale: float
) -> tuple[list[dict[str, Any]], bool]:
    """Query Overpass for POIs, chunking long routes. Returns (pois, success)."""
    if not sample_points:
        return [], True  # No points to query is a "success" with no results

    chunks = [
        sample_points[i:i + OVERPASS_MAX_POINTS_PER_CHUNK]
        for i in range(0, len(sample_points), OVERPASS_MAX_POINTS_PER_CHUNK)
    ]

    all_pois: list[dict[str, Any]] = []
    seen_ids: set[int] = set()

    for idx, chunk in enumerate(chunks):
        query = build_overpass_query(chunk, categories, radius_scale)
        if not query:
            continue

        chunk_info = f"chunk {idx + 1}/{len(chunks)}" if len(chunks) > 1 else ""
        
        try:
            data = query_overpass_chunk(query, chunk_info)
        except RuntimeError:
            # Fail entire route if any chunk fails - allows retry on next run
            return [], False

        for poi in parse_overpass_elements(data.get("elements", []), categories):
            if poi["osm_id"] not in seen_ids:
                seen_ids.add(poi["osm_id"])
                all_pois.append(poi)

        if idx < len(chunks) - 1:
            time.sleep(OVERPASS_RATE_LIMIT_DELAY)

    return all_pois, True


def _is_too_close_to_existing(
    poi: dict[str, Any],
    existing: list[dict[str, Any]],
    min_distance_m: float
) -> bool:
    """Check if POI is too close to any existing POI of the same category."""
    poi_cat = poi["category"]
    poi_coord = (poi["lat"], poi["lon"])

    for other in existing:
        if other["category"] != poi_cat:
            continue
        other_coord = (other["lat"], other["lon"])
        if haversine(poi_coord, other_coord, unit=Unit.METERS) < min_distance_m:
            return True
    return False


def deduplicate_and_limit_pois(
    pois: list[dict[str, Any]],
    categories: list[POICategory],
    total_limit: int,
    limit_scale: float
) -> list[dict[str, Any]]:
    """Deduplicate POIs and enforce limits (utilitarian first)."""
    if not pois:
        return []

    # Apply per-category limits (categories are ordered by priority)
    limits = {c.name: max(1, int(c.base_limit * limit_scale)) for c in categories}
    counts: dict[str, int] = defaultdict(int)
    result: list[dict[str, Any]] = []

    for cat in categories:
        for poi in [p for p in pois if p["category"] == cat.name]:
            if counts[cat.name] >= limits[cat.name] or len(result) >= total_limit:
                break

            # Skip utilitarian POIs that are too close to already-added ones
            if cat.name in UTILITARIAN_POI_NAMES:
                if _is_too_close_to_existing(poi, result, UTILITARIAN_MIN_DISTANCE_M):
                    continue

            result.append(poi)
            counts[cat.name] += 1

        if len(result) >= total_limit:
            break

    return result


def _format_poi_description(poi: dict[str, Any]) -> str:
    """Format POI description: AI text + [OSM tag] or just OSM tag."""
    osm_tag = f"{poi['osm_key']}={poi['osm_value']}"
    if ai_desc := poi.get("description"):
        return f"{ai_desc} [{osm_tag}]"
    return osm_tag


def enhance_poi_descriptions(
    pois: list[dict[str, Any]],
    route_name: str,
    route_distance_km: float,
) -> list[dict[str, Any]] | None:
    """Enhance POIs with AI-generated descriptions. Returns None on failure."""
    if not pois:
        return pois

    try:
        client = OpenAI(
            base_url=os.environ.get("OPENAI_API_BASE"),
            api_key=os.environ["OPENAI_API_KEY"],
        )
        model = os.environ.get("OPENAI_MODEL", "gpt-5-mini")
        
        print_debug(f"Enhancing {len(pois)} POI descriptions using {model}")

        # Build compact POI list for prompt
        pois_for_prompt = [
            {"name": p["name"], "lat": round(p["lat"], 4), "lon": round(p["lon"], 4),
             "category": p["category"], "osm_tag": f"{p['osm_key']}={p['osm_value']}"}
            for p in pois
        ]

        prompt = AI_POI_DESCRIPTION_PROMPT.format(
            route_name=route_name,
            route_distance_km=route_distance_km,
            pois_json=json.dumps(pois_for_prompt, indent=2)
        )
        
        print_debug(f"Prompt length: {len(prompt)} chars")

        response = client.chat.completions.create(
            model=model,
            messages=[{"role": "user", "content": prompt}],
            max_tokens=1500,
            temperature=0.3,
        )
        
        usage = response.usage
        if usage:
            print_debug(f"OpenAI usage: {usage.prompt_tokens} prompt + {usage.completion_tokens} completion = {usage.total_tokens} total tokens")

        result = response.choices[0].message.content or ""

        # Parse JSON (handle markdown code blocks)
        if "```json" in result:
            result = result.split("```json")[1].split("```")[0]
        elif "```" in result:
            result = result.split("```")[1].split("```")[0]

        enhanced = json.loads(result.strip())
        
        print_debug(f"Enhanced {len(enhanced)} POI descriptions")

        # Merge descriptions back into original POIs by index (order preserved)
        if len(enhanced) == len(pois):
            for poi, enhanced_poi in zip(pois, enhanced):
                if desc := enhanced_poi.get("description"):
                    poi["description"] = desc
        else:
            # Fallback to name matching if lengths differ (less reliable)
            desc_by_name = {p["name"]: p.get("description", "") for p in enhanced}
            for poi in pois:
                if desc := desc_by_name.get(poi["name"]):
                    poi["description"] = desc

        return pois

    except Exception as e:
        print_warning(f"AI description enhancement failed: {e}")
        if _ctx.debug:
            print_debug(f"Traceback:\n{traceback.format_exc()}")
        return None  # Configured but failed - signal failure


def add_pois_to_gpx(gpx_path: Path, pois: list[dict[str, Any]]) -> bool:
    """Add POI waypoints to GPX file (replaces existing waypoints)."""
    if not pois:
        return True

    gpx = parse_gpx(gpx_path)
    if not gpx:
        return False

    try:
        # Create waypoints
        gpx.waypoints = []
        for p in pois:
            wp = gpxpy.gpx.GPXWaypoint(
                latitude=p["lat"],
                longitude=p["lon"],
                name=p["name"],
                description=_format_poi_description(p),
                symbol=p["symbol"]
            )
            wp.type = p["category"]  # Vanilla GPX categorization
            gpx.waypoints.append(wp)

        with open(gpx_path, 'w') as f:
            f.write(gpx.to_xml())
        return True
    except Exception as e:
        print_warning(f"Error adding POIs to {gpx_path}: {e}")
        return False


def enrich_gpx_with_pois(gpx_path: Path, dry_run: bool = False) -> tuple[int, bool, bool]:
    """Enrich a single GPX file with POIs. Returns (count, success, made_api_call)."""
    gpx = parse_gpx(gpx_path)
    if not gpx:
        print_warning("  Could not parse GPX")
        return 0, False, False

    points = get_gpx_points(gpx)
    if not points:
        print_warning("  No track data in GPX")
        return 0, False, False

    route_km = gpx.tracks[0].length_2d() / 1000.0 if gpx.tracks else 0.0
    if route_km <= 0:
        print_warning("  Could not calculate route length")
        return 0, False, False
    settings = calculate_poi_settings(route_km)

    samples = sample_route_points(gpx_path, settings.sample_distance_m)
    if not samples:
        print_warning("  Could not sample route points")
        return 0, False, False

    raw_pois, success = query_overpass_pois(samples, ALL_POI_CATEGORIES, settings.radius_scale)
    if not success:
        return 0, False, True  # API was called but failed

    if not raw_pois:
        return 0, True, True  # API was called, succeeded, but no POIs found

    pois = deduplicate_and_limit_pois(raw_pois, ALL_POI_CATEGORIES, settings.total_limit, settings.limit_scale)
    if not pois:
        return 0, True, True

    # Enhance POIs with AI-generated descriptions
    route_name = gpx.tracks[0].name if gpx.tracks and gpx.tracks[0].name else "Unknown route"
    enhanced_pois = enhance_poi_descriptions(pois, route_name, route_km)

    # If AI enhancement was configured but failed, don't write partial data
    if enhanced_pois is None:
        return 0, False, True

    if not dry_run and not add_pois_to_gpx(gpx_path, enhanced_pois):
        return 0, False, True

    return len(enhanced_pois), True, True


def enrich_all_gpx_with_pois(tours_data: list[dict], dry_run: bool, force: bool) -> int:
    """Enrich all GPX files with POIs."""
    print_header("ENRICHING GPX FILES WITH POIS")

    if dry_run:
        print_warning("DRY RUN MODE - No changes will be made.")

    # Count routes to process (excluding those without GPX or already enriched)
    to_process = []
    skipped = 0
    for tour in tours_data:
        gpx_path = find_gpx_for_tour(tour['id'])
        if not gpx_path:
            continue
        if not force:
            gpx = parse_gpx(gpx_path)
            if gpx and gpx.waypoints:
                skipped += 1
                continue
        to_process.append((tour, gpx_path))

    if skipped:
        print_info(f"Skipping {skipped} already enriched (use --force to re-enrich).")

    if not to_process:
        print_info("No routes to process.")

        return 0

    enriched = failed = total_pois = 0
    failed_routes: list[str] = []

    with Progress(
        SpinnerColumn(),
        TextColumn("[progress.description]{task.description}"),
        BarColumn(),
        TaskProgressColumn(),
        console=console,
    ) as progress:
        task = progress.add_task("Enriching with POIs", total=len(to_process))

        for i, (tour, gpx_path) in enumerate(to_process, 1):
            progress.update(task, description=f"[{i}/{len(to_process)}] {truncate_name(tour['name'])}")

            count, success, made_api_call = enrich_gpx_with_pois(gpx_path, dry_run)

            if count > 0:
                progress.console.print(f"  [green]✓[/green] {tour['name']}: {count} POIs added.")
                enriched += 1
                total_pois += count
            elif success:
                progress.console.print(f"  [cyan]ℹ[/cyan] {tour['name']}: No POIs found nearby.")
            else:
                progress.console.print(f"  [red]✗[/red] {tour['name']}: Failed.")
                failed += 1
                failed_routes.append(tour['name'])

            progress.advance(task)

            # Only delay if we made an API call and there are more routes to process
            if made_api_call and i < len(to_process):
                time.sleep(OVERPASS_RATE_LIMIT_DELAY)

    console.print()
    if dry_run:
        print_info(f"Would enrich {enriched} GPX files with {total_pois} POIs.")
    else:
        print_success(f"Enriched {enriched} GPX files with {total_pois} POIs.")
    if failed:
        print_warning(f"Failed: {failed}")

    if failed_routes:
        console.print()
        print_warning("Failed routes (will retry on next run):")
        for name in failed_routes:
            console.print(f"  - {name}")

    return enriched


# =============================================================================
# AI-Powered Renaming
# =============================================================================

def reverse_geocode(lat: float, lon: float) -> dict[str, str]:
    """Reverse geocode coordinates via Nominatim. Raises on failure."""
    print_debug(f"Reverse geocoding ({lat:.4f}, {lon:.4f})")
    
    response = nominatim_client.get(
        NOMINATIM_URL,
        params={"lat": lat, "lon": lon, "format": "json"},
    )
    
    print_debug(f"Nominatim response: HTTP {response.status_code}")
    return response.json().get("address", {})


def _calculate_rename_sample_points(distance_km: float) -> int:
    """Calculate number of sample points for geocoding based on route distance."""
    if distance_km < 10:
        return 10
    elif distance_km < 25:
        return 15
    elif distance_km < 50:
        return 25
    elif distance_km < 80:
        return 35
    else:
        return RENAME_MAX_SAMPLE_POINTS


def _extract_place_name(address: dict[str, str]) -> str | None:
    """Extract best place name from Nominatim address response."""
    # Priority order for place name extraction
    for key in ("suburb", "village", "town", "neighbourhood", "city_district", "hamlet", "quarter"):
        if name := address.get(key):
            return name
    return None


def _extract_city_name(address: dict[str, str]) -> str | None:
    """Extract city/municipality name from Nominatim address response."""
    for key in ("city", "town", "municipality", "county"):
        if name := address.get(key):
            return name
    return None


def geocode_route_points(gpx_path: Path, distance_km: float) -> dict[str, Any]:
    """
    Sample points along route and reverse geocode them.
    Returns empty result on any geocoding failure.

    Returns dict with:
        - start: {coords: [lat, lon], place: str, city: str}
        - end: {coords: [lat, lon], place: str, city: str}
        - waypoints: list of unique intermediate place names
    """
    result: dict[str, Any] = {"start": None, "end": None, "waypoints": []}

    gpx = parse_gpx(gpx_path)
    if not gpx:
        return result

    points = get_gpx_points(gpx)
    if not points or len(points) < 2:
        return result

    # Calculate sample points
    num_samples = _calculate_rename_sample_points(distance_km)
    num_samples = min(num_samples, len(points))
    
    print_debug(f"Geocoding route: {num_samples} sample points for {distance_km:.1f} km route")

    # Guard against division by zero
    if num_samples < 2:
        return result

    # Sample indices evenly distributed along route
    indices = [int(i * (len(points) - 1) / (num_samples - 1)) for i in range(num_samples)]

    # Geocode each sample point - fail on any error
    try:
        geocoded: list[dict[str, Any]] = []
        for idx in indices:
            point = points[idx]
            lat, lon = point.latitude, point.longitude

            address = reverse_geocode(lat, lon)
            place = _extract_place_name(address)
            city = _extract_city_name(address)
            geocoded.append({
                "coords": [lat, lon],
                "place": place,
                "city": city,
            })

            # Rate limiting handled by nominatim_client

    except Exception as e:
        print_warning(f"  Geocoding failed: {e}")
        if _ctx.debug:
            print_debug(f"Traceback:\n{traceback.format_exc()}")
        return result  # Return empty result on any failure

    if not geocoded:
        return result

    # Extract start and end
    result["start"] = geocoded[0]
    result["end"] = geocoded[-1]

    # Extract unique intermediate waypoints (excluding start/end places)
    start_place = geocoded[0].get("place")
    end_place = geocoded[-1].get("place")
    seen: set[str] = set()
    waypoints: list[str] = []

    for geo in geocoded[1:-1]:  # Skip first and last
        place = geo.get("place")
        if place and place not in seen and place != start_place and place != end_place:
            seen.add(place)
            waypoints.append(place)

    result["waypoints"] = waypoints
    return result


def _extract_pois_from_gpx(gpx: gpxpy.gpx.GPX) -> tuple[list[str], list[str]]:
    """
    Extract POI names from GPX waypoints, categorized.

    Returns (interest_pois, utilitarian_pois) - lists of POI names.
    """
    interest_pois: list[str] = []
    utilitarian_pois: list[str] = []

    if not gpx.waypoints:
        return interest_pois, utilitarian_pois

    # Utilitarian OSM tags to detect
    utilitarian_tags = {"amenity=drinking_water", "amenity=toilets", "amenity=bicycle_repair_station",
                        "shop=bicycle", "amenity=shelter"}

    for wp in gpx.waypoints:
        name = wp.name
        if not name:
            continue

        desc = wp.description or ""

        # Check if description contains utilitarian OSM tag
        is_utilitarian = any(tag in desc for tag in utilitarian_tags)

        if is_utilitarian:
            utilitarian_pois.append(name)
        else:
            interest_pois.append(name)

    return interest_pois, utilitarian_pois


def analyze_route(route: Route) -> dict[str, Any] | None:
    """Extract route characteristics for LLM prompt using reverse geocoding."""
    if not route.gpx_path or not route.gpx_path.exists():
        return None

    try:
        gpx = parse_gpx(route.gpx_path)
        if not gpx:
            return None

        points = get_gpx_points(gpx)
        if not points:
            return None

        start = (points[0].latitude, points[0].longitude)
        end = (points[-1].latitude, points[-1].longitude)
        is_loop = haversine(start, end, unit=Unit.METERS) < LOOP_DISTANCE_THRESHOLD_M
        distance_km = route.distance / 1000

        # Geocode route points
        print_info("  Geocoding route points...")
        geo_data = geocode_route_points(route.gpx_path, distance_km)

        # Fail if geocoding didn't return start/end
        if not geo_data.get("start") or not geo_data.get("end"):
            print_warning("  Geocoding incomplete - cannot analyze route")
            return None

        # Extract POIs from GPX waypoints
        interest_pois, utilitarian_pois = _extract_pois_from_gpx(gpx)

        return {
            "distance_km": distance_km,
            "is_loop": is_loop,
            "start": geo_data.get("start"),
            "end": geo_data.get("end"),
            "waypoints": geo_data.get("waypoints", []),
            "interest_pois": interest_pois,
            "utilitarian_pois": utilitarian_pois,
        }
    except Exception as e:
        print_warning(f"Error analyzing route {route.name}: {e}")
        return None


def suggest_route_name(route: Route, analysis: dict[str, Any]) -> str | None:
    """Get AI suggestion for route name using structured location data."""
    try:
        client = OpenAI(
            base_url=os.environ.get("OPENAI_API_BASE"),
            api_key=os.environ["OPENAI_API_KEY"],
        )
        model = os.environ.get("OPENAI_MODEL", "gpt-5-mini")
        
        print_debug(f"Suggesting route name using {model}")

        # Build location strings
        start_info = analysis.get("start") or {}
        end_info = analysis.get("end") or {}

        start_place = start_info.get("place") or "Unknown"
        start_city = start_info.get("city") or ""
        end_place = end_info.get("place") or "Unknown"
        end_city = end_info.get("city") or ""

        start_str = f"{start_place}, {start_city}" if start_city else start_place
        end_str = f"{end_place}, {end_city}" if end_city else end_place

        # Build prompt sections
        waypoints = analysis.get("waypoints", [])
        interest_pois = analysis.get("interest_pois", [])
        utilitarian_pois = analysis.get("utilitarian_pois", [])

        prompt_lines = [
            "Suggest a concise name for this cycling route.",
            "",
            "Route info:",
            f"- Current name: {route.name}",
            f"- Distance: {analysis['distance_km']:.1f} km",
            f"- Type: {'Loop' if analysis['is_loop'] else 'Point-to-point'}",
            f"- Start: {start_str}",
            f"- End: {end_str}",
        ]

        if waypoints:
            prompt_lines.append(f"- Passes through: {', '.join(waypoints)}")

        if interest_pois:
            prompt_lines.append(f"- Points of interest: {', '.join(interest_pois)}")

        if utilitarian_pois:
            prompt_lines.append(f"- Utilitarian stops: {', '.join(utilitarian_pois)}")

        prompt_lines.extend([
            "",
            "Rules:",
            "1. Place names in native spelling (e.g., Polish for Poland)",
            "2. English for descriptive words (\"via\", \"Loop\")",
            "3. Loops: \"Start - Furthest via Notable Loop\"",
            "4. Point-to-point: \"Start - End via Notable\"",
            "5. Use \"via\" for the MOST notable/interesting place - strongly prefer points of interest over neighborhoods or utilitarian stops",
            "6. Start and end must be different places for display",
            "7. Use \" - \" between places, never \"to\"",
            "8. Max 50 characters, no emojis",
            "",
            "Return ONLY the name.",
        ])

        prompt = "\n".join(prompt_lines)
        
        print_debug(f"Prompt length: {len(prompt)} chars")

        response = client.chat.completions.create(
            model=model,
            messages=[{"role": "user", "content": prompt}],
            max_tokens=100,
        )
        
        usage = response.usage
        if usage:
            print_debug(f"OpenAI usage: {usage.prompt_tokens} prompt + {usage.completion_tokens} completion = {usage.total_tokens} total tokens")

        if not response.choices:
            return None
        content = response.choices[0].message.content
        if not content:
            return None

        name = content.strip().strip('"\'')
        suggested = name[:57] + "..." if len(name) > 60 else name
        print_debug(f"Suggested name: {suggested}")
        return suggested

    except Exception as e:
        print_warning(f"AI suggestion failed for {route.name}: {e}")
        if _ctx.debug:
            print_debug(f"Traceback:\n{traceback.format_exc()}")
        return None


def sanitize_filename(name: str) -> str:
    """Convert route name to safe filename (ASCII, lowercase)."""
    # Normalize unicode and decompose accents
    name = unicodedata.normalize('NFKD', name)
    name = name.encode('ascii', 'ignore').decode('ascii')
    # Replace separators
    name = name.replace(" - ", "_").replace("-", "_")
    name = name.lower().replace(" ", "_")
    # Remove non-alphanumeric
    name = re.sub(r'[^a-z0-9_]', '', name)
    name = re.sub(r'_+', '_', name).strip('_')
    return name[:50].rstrip('_') if len(name) > 50 else name


def update_gpx_name(gpx_path: Path, new_name: str) -> bool:
    """Update the name tag inside GPX file."""
    gpx = parse_gpx(gpx_path)
    if not gpx:
        return False

    try:
        if gpx.tracks:
            gpx.tracks[0].name = new_name
        gpx.name = new_name

        with open(gpx_path, 'w') as f:
            f.write(gpx.to_xml())
        return True
    except Exception as e:
        print_warning(f"Failed to update GPX name: {e}")
        return False


def rename_route(client: KomootClient, route: Route, new_name: str) -> bool:
    """Rename route on Komoot and locally. Returns True only if ALL steps succeed."""
    assert client.connector is not None

    try:
        if not client.connector.change_tour(tour_id=int(route.id), tour_name=new_name):
            print_warning(f"  Failed to update Komoot title")
            return False
    except Exception as e:
        print_warning(f"  Komoot API error: {e}")
        return False

    if route.gpx_path and route.gpx_path.exists():
        if not update_gpx_name(route.gpx_path, new_name):
            print_warning("  Failed to update GPX name")
            return False

        new_path = route.gpx_path.parent / f"{sanitize_filename(new_name)}_{route.id}.gpx"

        if new_path != route.gpx_path:
            if new_path.exists():
                # Target already exists - don't overwrite, just update name inside current file
                print_info(f"  File already exists: {new_path.name}")
            else:
                try:
                    route.gpx_path.rename(new_path)
                except Exception as e:
                    print_warning(f"  Failed to rename file: {e}")
                    return False

    return True


def rename_routes(
    client: KomootClient,
    routes: list[Route],
    tours_data: list[dict],
    dry_run: bool,
    force: bool
) -> int:
    """Rename routes using AI suggestions."""
    print_header("AI-POWERED ROUTE RENAMING")

    print_info(f"Using model: {os.environ.get('OPENAI_MODEL', 'gpt-5-mini')}")

    tours_by_id = {str(t['id']): t for t in tours_data}
    to_rename = [
        r for r in routes
        if r.gpx_path and r.gpx_path.exists()
        and tours_by_id.get(r.id)
        and (force or not tours_by_id[r.id].get('renamed_at'))
    ]

    if not to_rename:
        print_success("All routes already renamed! (use --force to re-rename)")
        return 0

    print_info(f"Routes to process: {len(to_rename)}/{len(routes)}.")
    if dry_run:
        print_warning("DRY RUN MODE - No changes will be made.")

    renamed = 0
    failed_routes: list[str] = []

    with Progress(
        SpinnerColumn(),
        TextColumn("[progress.description]{task.description}"),
        BarColumn(),
        TaskProgressColumn(),
        console=console,
    ) as progress:
        task = progress.add_task("Renaming routes", total=len(to_rename))

        for i, route in enumerate(to_rename, 1):
            progress.update(task, description=f"[{i}/{len(to_rename)}] {truncate_name(route.name)}")

            progress.console.print(f"\n[bold]{route.name}[/bold]")
            progress.console.print(f"  ID: {route.id} | Distance: {route.distance/1000:.1f} km")

            analysis = analyze_route(route)
            if not analysis:
                progress.console.print("  [yellow]⚠[/yellow] Could not analyze route")
                progress.advance(task)
                continue

            progress.console.print(f"  Type: {'Loop' if analysis['is_loop'] else 'Point-to-point'}")

            suggested = suggest_route_name(route, analysis)
            if not suggested:
                progress.console.print("  [yellow]⚠[/yellow] Could not get suggestion")
                progress.advance(task)
                continue

            progress.console.print(f"  [yellow]Current:[/yellow]   {route.name}")
            progress.console.print(f"  [green]Suggested:[/green] {suggested}")

            if dry_run:
                progress.console.print("  [cyan]ℹ[/cyan] [DRY RUN] Would rename")
                renamed += 1
                progress.advance(task)
                continue

            if rename_route(client, route, suggested):
                tour = tours_by_id.get(route.id)
                if tour:
                    tour['name'] = suggested
                    tour['renamed_at'] = datetime.now().isoformat()
                    tour['original_name'] = route.name
                progress.console.print("  [green]✓[/green] Renamed successfully")
                renamed += 1
            else:
                progress.console.print("  [red]✗[/red] Rename failed")
                failed_routes.append(route.name)

            progress.advance(task)

    if failed_routes:
        console.print()
        print_warning(f"Failed to rename {len(failed_routes)} routes (will retry on next run):")
        for name in failed_routes:
            console.print(f"  - {name}")

    if not dry_run and renamed > 0:
        save_json(tours_data, TOURS_METADATA_FILE)

    return renamed


# =============================================================================
# CLI Application
# =============================================================================

app = typer.Typer(
    help="Routesmith - Enrich and manage your Komoot planned tours.",
    rich_markup_mode="rich",
)


def setup_client_and_tours() -> tuple[KomootClient, list[dict], list[Route]]:
    """Authenticate with Komoot, fetch tours, and build Route objects."""
    client = KomootClient()
    if not client.authenticate():
        print_error("Authentication failed")
        raise typer.Exit(1)

    tours_data = client.get_planned_tours()
    if not tours_data:
        print_warning("No planned tours found.")
        raise typer.Exit(0)

    # Apply limit if set
    if _ctx.limit and len(tours_data) > _ctx.limit:
        print_info(f"Limiting to {_ctx.limit} routes.")
        tours_data = tours_data[:_ctx.limit]

    # Build Route objects
    routes = [
        Route(
            id=str(t['id']),
            name=t['name'],
            distance=t['distance'],
            gpx_path=find_gpx_for_tour(t['id'])
        )
        for t in tours_data
    ]

    return client, tours_data, routes


def do_download(client: KomootClient, tours_data: list[dict]) -> int:
    """Download GPX files for tours. Returns count of newly downloaded files."""
    print_header("DOWNLOADING GPX FILES")

    to_download = [(tour, find_gpx_for_tour(tour['id'])) for tour in tours_data]
    needs_download = [(tour, gpx) for tour, gpx in to_download if not gpx]
    already_have = len(to_download) - len(needs_download)

    downloaded = 0
    if needs_download:
        with Progress(
            SpinnerColumn(),
            TextColumn("[progress.description]{task.description}"),
            BarColumn(),
            TaskProgressColumn(),
            console=console,
        ) as progress:
            task = progress.add_task("Downloading GPX files", total=len(needs_download))
            for i, (tour, _) in enumerate(needs_download, 1):
                progress.update(task, description=f"[{i}/{len(needs_download)}] {truncate_name(tour['name'])}")
                if client.download_tour_gpx(tour['id']):
                    downloaded += 1
                progress.advance(task)

    print_success(f"Downloaded {downloaded} new, skipped {already_have} existing.")
    return downloaded


def do_dedupe(client: KomootClient, routes: list[Route], tours_data: list[dict]) -> tuple[list[Route], list[dict]]:
    """Find and delete duplicate routes. Returns updated (routes, tours_data)."""
    groups = find_duplicate_groups(routes)

    if not groups:
        print_success("No duplicates found!")
        return routes, tours_data

    select_routes_to_keep(groups)

    print_header("DELETION PLAN")
    total_delete = sum(len(g.delete or []) for g in groups)

    # Rich table for deletion summary
    table = Table(title=f"Found {len(groups)} duplicate groups ({total_delete} routes to delete)")
    table.add_column("Group", style="bold")
    table.add_column("Keep", style="green")
    table.add_column("Delete", style="red")

    for i, g in enumerate(groups, 1):
        keep_str = f"{g.keep.name} (ID: {g.keep.id})" if g.keep else "-"
        delete_strs = [f"{r.name} (ID: {r.id})" for r in (g.delete or [])]
        table.add_row(str(i), keep_str, "\n".join(delete_strs))

    console.print(table)

    if _ctx.dry_run:
        console.print()
        print_warning("DRY RUN MODE - No changes will be made.")
        return routes, tours_data

    print_header("CONFIRM DELETION")
    print_warning(f"Will delete {total_delete} tours from Komoot and disk!")

    if not _ctx.yes:
        if not typer.confirm(f"Delete {total_delete} duplicate tours from Komoot?"):
            print_info("Cancelled")
            raise typer.Exit(0)

    print_header("DELETING DUPLICATES")
    deleted_k = deleted_d = failed = 0

    for g in groups:
        for r in g.delete or []:
            console.print(f"[cyan]→[/cyan] Deleting: {r.name}")
            if client.delete_tour(r.id):
                deleted_k += 1
                if r.gpx_path and r.gpx_path.exists():
                    try:
                        r.gpx_path.unlink()
                        deleted_d += 1
                    except Exception as e:
                        print_warning(f"Failed to delete file: {e}")
            else:
                failed += 1

    print_header("DELETION SUMMARY")
    print_success(f"Deleted from Komoot: {deleted_k}.")
    print_success(f"Deleted from disk: {deleted_d}.")
    if failed:
        print_error(f"Failed: {failed}.")

    # Update lists
    delete_ids = {r.id for g in groups for r in (g.delete or [])}
    routes = [r for r in routes if r.id not in delete_ids]
    tours_data = [t for t in tours_data if str(t['id']) not in delete_ids]
    save_json(tours_data, TOURS_METADATA_FILE)
    print_success(f"Remaining: {len(tours_data)}.")

    return routes, tours_data


def do_enrich(tours_data: list[dict], force: bool) -> int:
    """Enrich GPX files with POIs. Returns count of enriched files."""
    return enrich_all_gpx_with_pois(tours_data, _ctx.dry_run, force)


def do_rename(client: KomootClient, routes: list[Route], tours_data: list[dict], force: bool) -> int:
    """Rename routes using AI. Returns count of renamed routes."""
    count = rename_routes(client, routes, tours_data, _ctx.dry_run, force)
    print_header("RENAME SUMMARY")
    print_info(f"{'Would rename' if _ctx.dry_run else 'Renamed'}: {count} routes.")
    return count


@app.callback(invoke_without_command=True)
def callback(
    ctx: typer.Context,
    dry_run: bool = typer.Option(False, "--dry-run", help="Preview changes without executing"),
    yes: bool = typer.Option(False, "--yes", "-y", help="Skip confirmation prompts"),
    limit: Optional[int] = typer.Option(None, "--limit", "-n", help="Limit number of routes to process"),
    force: bool = typer.Option(False, "--force", help="Force re-process already processed routes"),
    debug: bool = typer.Option(False, "--debug", help="Enable debug output"),
):
    """Routesmith - Enrich and manage your Komoot planned tours."""
    # Require OpenAI API key for all operations
    if not os.environ.get("OPENAI_API_KEY"):
        print_error("Missing required environment variable: OPENAI_API_KEY")
        raise typer.Exit(1)

    # Store global options
    _ctx.dry_run = dry_run
    _ctx.yes = yes
    _ctx.limit = limit
    _ctx.debug = debug

    if _ctx.dry_run:
        print_warning("DRY RUN MODE - No changes will be made.")

    if _ctx.debug:
        print_debug("Debug mode enabled")
        # Enable verbose logging for HTTP libraries
        logging.getLogger("urllib3").setLevel(logging.DEBUG)
        logging.getLogger("requests").setLevel(logging.DEBUG)
        logging.getLogger("requests_ratelimiter").setLevel(logging.DEBUG)
        logging.getLogger("httpx").setLevel(logging.DEBUG)
        logging.getLogger("httpcore").setLevel(logging.DEBUG)
        logging.getLogger("openai").setLevel(logging.DEBUG)

    # If no subcommand, run sync
    if ctx.invoked_subcommand is None:
        sync(force=force)


@app.command()
def sync(
    force: bool = typer.Option(False, "--force", help="Force re-process already processed routes (enrich + rename)"),
):
    """Run all steps: download, dedupe, enrich, rename."""
    client, tours_data, routes = setup_client_and_tours()

    # Download
    do_download(client, tours_data)

    # Refresh routes after download (GPX paths may have changed)
    routes = [
        Route(
            id=str(t['id']),
            name=t['name'],
            distance=t['distance'],
            gpx_path=find_gpx_for_tour(t['id'])
        )
        for t in tours_data
    ]

    # Dedupe
    routes, tours_data = do_dedupe(client, routes, tours_data)

    # Enrich
    do_enrich(tours_data, force=force)

    # Rename
    do_rename(client, routes, tours_data, force=force)

    console.print()
    print_success("Done!")


@app.command()
def download():
    """Download GPX files for all planned tours."""
    client, tours_data, _ = setup_client_and_tours()
    do_download(client, tours_data)
    console.print()
    print_success("Done!")


@app.command()
def dedupe():
    """Find and delete duplicate routes."""
    client, tours_data, routes = setup_client_and_tours()
    do_dedupe(client, routes, tours_data)
    console.print()
    print_success("Done!")


@app.command()
def enrich(
    force: bool = typer.Option(False, "--force", help="Re-enrich routes that already have POIs"),
):
    """Add POIs from OpenStreetMap to GPX files."""
    _, tours_data, _ = setup_client_and_tours()
    do_enrich(tours_data, force)
    console.print()
    print_success("Done!")


@app.command()
def rename(
    force: bool = typer.Option(False, "--force", help="Re-rename routes that were already renamed"),
):
    """Rename routes using AI-powered suggestions."""
    client, tours_data, routes = setup_client_and_tours()
    do_rename(client, routes, tours_data, force)
    console.print()
    print_success("Done!")


if __name__ == '__main__':
    app()
