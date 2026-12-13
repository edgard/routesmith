"""Isolate all test runs from real user data and credentials."""

from pathlib import Path
from contextlib import closing
import pytest
from routesmith.cache import Cache
from routesmith.models import Highlight
from routesmith.sync import Sync
from scripts.benchmark import Replay, OfflineMaps, Library


@pytest.fixture(autouse=True)
def isolated_user_data(tmp_path, monkeypatch):
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path / "state"))
    for name in (
        "ROUTESMITH_PRICING",
        "ROUTESMITH_NEXTGIS_KEY",
        "ROUTESMITH_ANALYST_MODEL",
        "ROUTESMITH_OVERPASS_URL",
        "ROUTESMITH_NOMINATIM_URL",
        "OPENAI_API_KEY",
        "OPENAI_MODEL",
        "OPENAI_BASE_URL",
        "OPENAI_API_BASE",
    ):
        monkeypatch.delenv(name, raising=False)


@pytest.fixture
def runner(tmp_path: Path):
    with Cache("tester", path=tmp_path / "test.db") as cache, closing(Replay()) as ai:
        with closing(OfflineMaps(cache, lambda _: Highlight(""))) as maps:
            maps.reverse = ""

            def build(remote: Library) -> Sync:
                return Sync(remote, cache, maps, ai, lambda _: None)

            yield build
