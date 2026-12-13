"""Simulate the Mac scheduler on all CI platforms. No live keychain or launchd calls."""

import json
import os
import plistlib
import subprocess
from unittest.mock import Mock, patch

import pytest

from routesmith import credentials, scheduler
from routesmith.cli import Outcome


@pytest.fixture(autouse=True)
def security(monkeypatch):
    api = Mock()
    api.SecKeychainSetUserInteractionAllowed.return_value = 0
    monkeypatch.setattr(scheduler, "ctypes", Mock(CDLL=Mock(return_value=api)))
    return api


@pytest.fixture(autouse=True)
def vault(monkeypatch):
    entries = {}
    monkeypatch.setattr(credentials.keyring, "get_password", lambda _, k: entries.get(k))
    monkeypatch.setattr(credentials.keyring, "set_password", lambda _, k, v: entries.update({k: v}))
    monkeypatch.setattr(credentials.keyring, "delete_password", lambda _, k: entries.pop(k))
    monkeypatch.setattr(scheduler, "logging", Mock())
    monkeypatch.setattr(scheduler, "subprocess", Mock(SubprocessError=subprocess.SubprocessError))
    monkeypatch.setattr(scheduler, "execute", Mock(side_effect=AssertionError("unexpected sync")))
    with patch.dict(os.environ, {}, clear=True):
        entries["komoot"] = json.dumps({"username": "42", "token": "token"})
        entries[credentials.ai_label()] = "stored"
        yield entries


def test_endpoint_isolation_env_precedence_and_optional_storage(vault):
    credentials.store("nextgis", "geo")
    ai, maps = Mock(), Mock()
    credentials.configure(ai, maps)
    assert ai.api_key == "stored" and maps.nextgis_key == "geo"
    os.environ["OPENAI_API_BASE"] = "https://provider.test/v1"
    credentials.configure(ai, maps)
    assert ai.api_key is None
    os.environ.update(OPENAI_API_KEY="env", ROUTESMITH_NEXTGIS_KEY="env-geo")
    credentials.configure(ai, maps)
    assert ai.api_key == "env" and maps.nextgis_key == "env-geo"


def test_keyring_errors_do_not_disclose_secrets(monkeypatch):
    monkeypatch.setattr(
        credentials.keyring, "get_password", Mock(side_effect=RuntimeError("secret"))
    )
    assert credentials.read("nextgis") is None
    with pytest.raises(RuntimeError, match="system keyring") as error:
        credentials.store("ai", "secret")
    assert "secret" not in str(error.value)


def test_empty_environment_schedule_uses_captured_settings_without_keys(vault):
    os.environ.update(
        OPENAI_API_BASE="https://provider.test/v1",
        OPENAI_MODEL="editor",
        ROUTESMITH_ANALYST_MODEL="analyst",
        ROUTESMITH_PRICING="{}",
        OPENAI_API_KEY="api-secret",
        KOMOOT_TOKEN="komoot-secret",
        ROUTESMITH_NEXTGIS_KEY="next-secret",
        XDG_STATE_HOME="/tmp/state",
    )
    credentials.store(credentials.ai_label(), "stored-ai")
    scheduler._prepare("snapshot")
    assert "secret" not in vault["snapshot"] and "stored-ai" not in vault["snapshot"]
    os.environ.clear()
    os.environ["KOMOOT_USERNAME"] = "wrong"
    scheduler._load("snapshot")
    assert os.environ["OPENAI_MODEL"] == "editor"
    assert os.environ["ROUTESMITH_ANALYST_MODEL"] == "analyst"
    assert os.environ["ROUTESMITH_PRICING"] == "{}" and os.environ["XDG_STATE_HOME"] == "/tmp/state"
    assert "KOMOOT_USERNAME" not in os.environ and "OPENAI_API_KEY" not in os.environ
    ai = Mock()
    credentials.configure(ai, Mock())
    assert ai.api_key == "stored-ai"


def test_install_and_remove(tmp_path, vault):
    root, plist = tmp_path / "Application Support", tmp_path / "Agents/agent.plist"
    run = Mock(return_value=subprocess.CompletedProcess([], 0, stdout=b"state = waiting"))
    scheduler.subprocess.run = run
    os.environ.update(
        KOMOOT_TOKEN="hidden", OPENAI_API_KEY="hidden", ROUTESMITH_NEXTGIS_KEY="hidden"
    )
    scheduler._install(plist, root, "gui/501")
    agent = plistlib.loads(plist.read_bytes())
    assert agent["StartCalendarInterval"] == {"Hour": 8, "Minute": 0}
    assert "RunAtLoad" not in agent and "KeepAlive" not in agent
    assert "hidden" not in plist.read_text() and "EnvironmentVariables" not in agent
    runtime = next(root.iterdir())
    assert agent["ProgramArguments"] == [
        str(runtime / "bin/python"),
        "-I",
        "-m",
        "routesmith.scheduler",
        "run",
    ]
    assert run.call_args.args[0] == ["/bin/launchctl", "bootstrap", "gui/501", str(plist)]
    assert not scheduler.execute.called
    with pytest.raises(scheduler.ScheduleError, match="already present"):
        scheduler._install(plist, root, "gui/501")
    vault[runtime.name] = "snapshot"
    scheduler._remove(plist, root, "gui/501")
    assert run.call_args.args[0] == ["/bin/launchctl", "bootout", f"gui/501/{scheduler.LABEL}"]
    assert not plist.exists() and not runtime.exists()
    assert "komoot" in vault and runtime.name not in vault


def test_install_rejects_env_only_login_before_setup(vault, tmp_path):
    vault.pop("komoot")
    os.environ["KOMOOT_TOKEN"] = "token"
    with pytest.raises(scheduler.ScheduleError, match="login --komoot"):
        scheduler._install(tmp_path / "job.plist", tmp_path / "runtime", "gui/501")
    assert not list(tmp_path.iterdir())


def test_missing_ai_key_only_requests_ai_login(vault):
    vault.pop(credentials.ai_label())
    with pytest.raises(scheduler.ScheduleError, match="login --ai"):
        scheduler._account()


def test_failed_preflight_cleans_up_without_scheduling(tmp_path):
    scheduler.subprocess.run = Mock(
        side_effect=[None, None, None, subprocess.CalledProcessError(1, "preflight")]
    )
    root, plist = tmp_path / "runtime", tmp_path / "job.plist"
    with pytest.raises(subprocess.CalledProcessError):
        scheduler._install(plist, root, "gui/501")
    assert not list(root.iterdir()) and not plist.exists()
    assert not scheduler.execute.called


def test_uninstall_refuses_unrelated_or_active_job(tmp_path):
    root, plist = tmp_path / "runtime", tmp_path / "agent.plist"
    runtime = root / "schedule-fixture"
    runtime.mkdir(parents=True)
    plist.write_bytes(plistlib.dumps(scheduler._agent(tmp_path / "bin/python")))
    with pytest.raises(scheduler.ScheduleError, match="Unrecognized"):
        scheduler._remove(plist, root, "gui/501")
    plist.write_bytes(plistlib.dumps(scheduler._agent(runtime / "bin/python")))
    with pytest.raises(scheduler.ScheduleError, match="Unrecognized"):
        scheduler._remove(plist, root, "gui/501")
    (runtime / scheduler.LABEL).touch()
    scheduler.subprocess.run = Mock(
        return_value=subprocess.CompletedProcess([], 0, stdout=b"state = running")
    )
    with pytest.raises(scheduler.ScheduleError, match="in progress"):
        scheduler._remove(plist, root, "gui/501")
    assert runtime.exists() and plist.exists()


@pytest.mark.parametrize(
    "event",
    ["quiet", "renamed", "deleted", "enriched", "notes_restored", "failed", "locked", "changed"],
)
def test_scheduled_notifications_are_aggregate_only(event, vault, security):
    scheduler._prepare("snapshot")
    outcome = Outcome()
    if event == "locked":
        security.SecKeychainSetUserInteractionAllowed.return_value = 1
    elif event == "changed":
        vault["komoot"] = json.dumps({"username": "unknown", "token": "secret"})
    elif event == "failed":
        outcome.error = RuntimeError("secret-route")
    elif event in ("renamed", "deleted", "enriched", "notes_restored"):
        setattr(outcome.report, event, 1)

    def execute(options, log):
        log("secret-route")
        return outcome

    scheduler.execute = Mock(side_effect=execute)
    result = scheduler.scheduled("snapshot")
    assert result == int(event in ("failed", "locked", "changed"))
    assert scheduler.execute.called == (event not in ("locked", "changed"))
    notify = scheduler.subprocess.run
    assert notify.call_count == int(event != "quiet")
    if event != "quiet":
        args = notify.call_args.args[0]
        assert args[0] == "/usr/bin/osascript" and "secret" not in str(args)
