import re
from dataclasses import replace
from pathlib import Path
from unittest.mock import Mock

import pytest
import requests
import responses
from rich.text import Text
from typer.testing import CliRunner

from routesmith import cli
from routesmith.cache import Cache, cache_path
from routesmith.enrichment import Enricher
from routesmith.library import signature
from scripts.benchmark import OfflineMaps, Replay
from tests.test_edits import EditorialLibrary, editable
from tests.test_sync import route


class Account(EditorialLibrary):
    account = "tester"
    close = Mock()


@pytest.fixture
def account(monkeypatch, tmp_path):
    lib = Account({1: route(1), 2: route(2)})
    monkeypatch.setattr(cli.Komoot, "connect", lambda: lib)
    monkeypatch.setattr(cli, "AI", Replay)
    monkeypatch.setattr(cli, "Enricher", OfflineMaps)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path / "state"))
    monkeypatch.setattr(cli.credentials, "read", lambda _: None)
    monkeypatch.delenv("ROUTESMITH_NOMINATIM_URL", raising=False)
    monkeypatch.delenv("OPENAI_API_KEY", raising=False)
    monkeypatch.delenv("ROUTESMITH_NEXTGIS_KEY", raising=False)
    monkeypatch.chdir(tmp_path)
    return lib


@pytest.mark.parametrize(
    "args",
    [
        ["--help"],
        ["sync", "--help"],
        ["undo", "--help"],
        ["login", "--help"],
        ["cache", "--help"],
        ["cache", "clear", "--help"],
    ],
)
def test_help_never_starts_sync(args, account, tmp_path):
    result = CliRunner().invoke(cli.app, args)
    assert result.exit_code == 0, (result.exception, result.output)
    assert not account.calls and not list(tmp_path.iterdir())
    if args[0] == "sync":
        # Rich may style the two dashes separately on a color terminal.
        visible = Text.from_ansi(result.output).plain
        assert set(re.findall(r"--[a-z-]+", visible)) == {"--help"}


@pytest.mark.parametrize("args", [[], ["sync"]])
def test_default_sync_and_explicit_sync(args, account):
    result = CliRunner().invoke(cli.app, args)
    assert result.exit_code == 0 and account.calls["writes"] == 2, result.output
    assert "Renamed 1 tour." in result.output
    assert "Permanently deleted 1 exact duplicate." in result.output
    assert "3 AI requests" in result.output and cache_path().exists()
    assert "routesmith undo." in result.output and "Peak 2" not in result.output


@pytest.mark.parametrize(
    "args",
    [
        ["syn"],
        ["--unknown"],
        ["sync", "yes"],
        ["sync", "--dry-run"],
        ["--dry-run", "sync"],
        ["sync", "--review"],
        ["sync", "--force"],
        ["sync", "-n", "1"],
        ["sync", "--debug"],
        ["sync", "--rollback", "last"],
        ["undo", "oops"],
        ["undo", "last", "extra"],
    ],
)
def test_invalid_arguments_never_connect_or_write(args, account, monkeypatch, tmp_path):
    connect = Mock(side_effect=AssertionError)
    monkeypatch.setattr(cli.Komoot, "connect", connect)
    assert CliRunner().invoke(cli.app, args).exit_code == 2
    connect.assert_not_called()
    assert not list(tmp_path.iterdir())


def test_empty_library_is_a_quiet_success(account):
    account.items.clear()
    result = CliRunner().invoke(cli.app, [])
    assert result.exit_code == 0 and "No planned tours" in result.output
    assert "AI request" not in result.output and not account.calls["writes"]


def test_partial_results_exit_nonzero(account, monkeypatch):
    monkeypatch.setattr(account, "delete", lambda _: False)
    result = CliRunner().invoke(cli.app, ["sync"])
    assert result.exit_code == 1 and "1 failed" in result.output
    assert "Deletion unconfirmed" in result.output and "Permanently deleted" not in result.output
    assert "up to date" not in result.output.lower()


@pytest.mark.parametrize("with_new_edits", [False, True])
def test_recovered_edit_shows_original_undo_batch_without_counting_a_new_save(
    account, monkeypatch, with_new_edits
):
    account.items = {1: editable()}
    if with_new_edits:
        account.items[2] = editable(2)
    runner = CliRunner()
    send = account.save_metadata

    def interrupt(*args):
        send(*args)
        raise TimeoutError

    with monkeypatch.context() as patch:
        patch.setattr(account, "save_metadata", interrupt)
        assert runner.invoke(cli.app, []).exit_code == 1
    with Cache(account.account) as db:
        (pending,) = db.state.pending()
        db.clear()
    second = runner.invoke(cli.app, [])
    assert second.exit_code == 0, second.output
    assert "Confirmed previously saved route edits on 1 tour." in second.output
    assert f"routesmith undo {pending.run_id}" in second.output
    assert ("Updated 1 tour" in second.output) == with_new_edits
    assert ("routesmith undo." in second.output) == with_new_edits
    assert "Updated 2 tours" not in second.output and "Peak 1" not in second.output
    assert account.calls["writes"] == 1 + with_new_edits
    assert runner.invoke(cli.app, ["undo", pending.run_id]).exit_code == 0
    assert not account.items[1].description
    if with_new_edits:
        assert account.items[2].description


@pytest.mark.parametrize("with_error", [False, True])
def test_outage_counts_each_tour_once_and_preserves_independent_errors(
    account, monkeypatch, with_error
):
    endpoint = "https://maps.example.test/api/interpreter"
    monkeypatch.setenv("ROUTESMITH_OVERPASS_URL", endpoint)
    monkeypatch.setenv("ROUTESMITH_NEXTGIS_KEY", "secret-key")
    monkeypatch.setattr(cli, "Enricher", Enricher)
    # Both tours need a title and stop evidence. Neither has a verified place.
    for i in account.items:
        detail = editable(i)
        account.items[i] = replace(
            detail,
            waypoints=(),
            waypoint_indices=(),
            stops=detail.stops[:2],
            description="Personal notes",
            surface_shares=(),
        )
    if with_error:
        account.items[3] = replace(editable(3), description="Personal notes")
        monkeypatch.setattr(Replay, "candidates", Mock(side_effect=RuntimeError("AI unavailable")))
    before = account.items.copy()
    with responses.RequestsMock() as http:
        http.post(endpoint, body="<html>runtime error Unix_Socket No such file</html>")
        http.post(
            "https://overpass.nextgis.com/secret-key/api/interpreter", body=requests.ReadTimeout()
        )
        result = CliRunner().invoke(cli.app, [])
        assert len(http.calls) == 2
    assert result.exit_code == int(with_error), result.output
    assert result.output.count("Overpass database unavailable") == 1
    assert result.output.count("NextGIS timed out") == 1
    assert f"retry map checks for {len(before)} tours" in result.output
    assert "2 titles" in result.output
    assert all(
        s not in result.output
        for s in (
            "Up to date",
            "Sync complete",
            "secret-key",
            "cooldown",
            "0 postponed",
            "Failed profile",
        )
    )
    assert ("AI unavailable" in result.output) == with_error
    assert ("1 failed" in result.output) == with_error
    assert "AI request" not in result.output and not account.calls["writes"]
    assert account.items == before
    with Cache(account.account) as db:
        assert all(db.state.ownership.due(i, signature(d)) for i, d in before.items())


def test_cache_clear_preserves_files(account):
    with Cache(account.account) as db:
        db.put_detail(route(1))
    marker = Path("personal")
    marker.mkdir()
    (marker / "notes.txt").write_text("unmanaged")
    assert CliRunner().invoke(cli.app, ["cache", "clear"]).exit_code == 0
    with Cache(account.account) as db:
        assert db.get_detail(route(1).tour) is None
    assert (marker / "notes.txt").read_text() == "unmanaged"


def test_fail_listing_not_mistaken_for_empty_library(account, monkeypatch):
    monkeypatch.setattr(account, "discover", Mock(side_effect=RuntimeError("pagination")))
    result = CliRunner().invoke(cli.app, ["sync"])
    assert result.exit_code == 1 and "pagination" in result.output


def test_missing_key_before_geographic_requests(account, monkeypatch):
    from routesmith.ai import AI

    monkeypatch.setattr(cli, "AI", AI)
    maps = Mock()
    monkeypatch.setattr(cli, "Enricher", maps)
    result = CliRunner().invoke(cli.app, ["sync"])
    assert result.exit_code == 1 and "OPENAI_API_KEY" in result.output
    assert not account.calls["writes"] and not maps.return_value.build.called


@pytest.mark.parametrize("by_id", [False, True])
def test_undo_restores_verified_changes_and_never_recreates_tours(account, by_id):
    runner = CliRunner()
    initial = runner.invoke(cli.app, [])
    batch = re.search(r"Run ID ([a-f0-9]{16})", initial.output)
    assert batch and account.items[2].tour.name == "Peak 2"
    original = account.calls["writes"]
    result = runner.invoke(cli.app, ["undo", batch[1]] if by_id else ["undo"])
    assert result.exit_code == 0 and "Restored 1 title" in result.output, result.output
    assert "AI request" not in result.output
    assert len(account.items) == 1 and account.items[2].tour.name == "Planned route"
    assert runner.invoke(cli.app, []).exit_code == 0
    assert account.calls["writes"] == original + 1


def test_incomplete_summary_on_interrupt(account, monkeypatch):
    monkeypatch.setattr(account, "discover", Mock(side_effect=KeyboardInterrupt))
    result = CliRunner().invoke(cli.app, ["sync"])
    assert result.exit_code == 130 and "Interrupted" in result.output
    assert "up to date" not in result.output.lower() and "AI request" not in result.output
    assert not account.calls["writes"]


def test_login_optional_provider_keys(monkeypatch):
    login = Mock()
    store = Mock()
    passwords = Mock(side_effect=["secret", "AI-secret", ""])
    monkeypatch.setattr(cli, "store_login", login)
    monkeypatch.setattr(cli, "getpass", passwords)
    monkeypatch.setattr(cli.credentials, "store", store)
    runner = CliRunner()
    result = runner.invoke(cli.app, ["login"], input="rider@example.com\n")
    assert result.exit_code == 0 and "secret" not in result.output
    login.assert_called_once_with("rider@example.com", "secret")
    store.assert_called_once_with(cli.credentials.ai_label(), "AI-secret")


@pytest.fixture
def login_mocks(monkeypatch):
    email = Mock(return_value="rider@example.com")
    password = Mock()
    login, store = Mock(), Mock()
    monkeypatch.setattr(cli.typer, "prompt", email)
    monkeypatch.setattr(cli, "getpass", password)
    monkeypatch.setattr(cli, "store_login", login)
    monkeypatch.setattr(cli.credentials, "store", store)
    monkeypatch.setattr(cli.credentials, "keyring", Mock())
    return email, password, login, store


@pytest.mark.parametrize(
    "flags, services",
    [
        ([], ["komoot", "ai", "nextgis"]),
        (["--komoot"], ["komoot"]),
        (["--ai"], ["ai"]),
        (["--nextgis"], ["nextgis"]),
        (["--ai", "--nextgis"], ["ai", "nextgis"]),
        (["--komoot", "--nextgis"], ["komoot", "nextgis"]),
        (["--komoot", "--ai"], ["komoot", "ai"]),
    ],
)
def test_login_only_prompts_for_selected_services(login_mocks, flags, services):
    email, password, login, store = login_mocks
    password.side_effect = [f"{service}-secret" for service in services]
    result = CliRunner().invoke(cli.app, ["login", *flags])
    assert result.exit_code == 0 and "secret" not in result.output, result.output
    assert password.call_count == len(services)
    if "komoot" in services:
        email.assert_called_once()
        login.assert_called_once_with("rider@example.com", "komoot-secret")
    else:
        email.assert_not_called()
        login.assert_not_called()
    labels = {"ai": cli.credentials.ai_label(), "nextgis": "nextgis"}
    assert [entry.args for entry in store.call_args_list] == [
        (labels[name], f"{name}-secret") for name in services if name != "komoot"
    ]


def test_login_blank_provider_keys_leave_stored_keys_untouched(login_mocks):
    email, password, login, store = login_mocks
    password.side_effect = ["", "   "]
    result = CliRunner().invoke(cli.app, ["login", "--ai", "--nextgis"])
    assert result.exit_code == 0 and password.call_count == 2, result.output
    email.assert_not_called()
    login.assert_not_called()
    store.assert_not_called()


def test_scheduled_account_rechecked_at_connect(account):
    outcome = cli.execute(cli.Options(expected_account="other"), lambda _: None)
    assert outcome.status == 1 and not account.calls and not cache_path().exists()


def test_partial_summary_limits_errors_and_keeps_cost_transparent(account, monkeypatch):
    result = cli.Outcome()
    result.report.deferred = 2
    result.report.failed = 4
    result.problems = [f"Problem {i}" for i in range(4)]
    row = result.usage.start("analyst", "example")
    row.estimated_cost = None
    monkeypatch.setattr(cli, "execute", lambda *_: result)
    response = CliRunner().invoke(cli.app, [])
    assert response.exit_code == 1 and "2 postponed" in response.output
    assert "cost unavailable" in response.output and "4 failed" in response.output
    assert "Problem 2" in response.output and "Problem 3" not in response.output


def test_unchanged_cli_is_concise(account, monkeypatch):
    result = cli.Outcome()
    result.report.total = 71
    result.report.skipped = 71
    monkeypatch.setattr(cli, "execute", lambda *_: result)
    response = CliRunner().invoke(cli.app, [])
    assert response.exit_code == 0
    assert "Up to date" in response.output and "71 planned tours" in response.output
    assert "undo" not in response.output and "AI" not in response.output
