"""Opt-in user LaunchAgent. Only the installed interpreter and action appear in the plist."""

import ctypes
import json
import logging
import os
import plistlib
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import keyring

from . import credentials
from .cli import Options, Outcome, execute

LABEL = "io.github.edgard.routesmith"
CONFIG = {
    "OPENAI_MODEL",
    "OPENAI_API_BASE",
    "OPENAI_BASE_URL",
    "ROUTESMITH_ANALYST_MODEL",
    "ROUTESMITH_PRICING",
    "ROUTESMITH_OVERPASS_URL",
    "ROUTESMITH_WIKIDATA_URL",
    "ROUTESMITH_NOMINATIM_URL",
    "ROUTESMITH_USER_AGENT",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
}


class ScheduleError(RuntimeError):
    """No provider responses or credentials in messages."""


def _agent(python: Path) -> dict:
    return {
        "Label": LABEL,
        "ProgramArguments": [str(python), "-I", "-m", "routesmith.scheduler", "run"],
        "StartCalendarInterval": {"Hour": 8, "Minute": 0},
        "ProcessType": "Background",
        "StandardOutPath": "/dev/null",
        "StandardErrorPath": "/dev/null",
    }


def _account() -> str:
    record = json.loads(credentials.read("komoot") or "{}")
    if not record.get("username") or not record.get("token"):
        raise ScheduleError("Save the Komoot login with routesmith login --komoot first.")
    if not credentials.read(credentials.ai_label()):
        raise ScheduleError("Save the AI key with routesmith login --ai first.")
    return record["username"]


def _prepare(label: str) -> None:
    account = _account()
    if os.getenv("KOMOOT_USERNAME", account) != account:
        raise ScheduleError("Configured Komoot account differs from the saved login.")
    config = {k: os.environ[k] for k in CONFIG if os.environ.get(k)}
    if any(not Path(v).is_absolute() for k, v in config.items() if k.startswith("XDG_")):
        raise ScheduleError("Scheduled XDG paths must be absolute.")
    # Keep custom endpoint URLs and the account binding out of the launchd plist.
    credentials.store(label, json.dumps({"account": account, "settings": config}))


def _load(label: str) -> str:
    # launchd must fail promptly on a locked or inaccessible keychain.
    security = ctypes.CDLL("/System/Library/Frameworks/Security.framework/Security")
    if security.SecKeychainSetUserInteractionAllowed(False) != 0:
        raise ScheduleError("Unable to disable interactive keychain prompts.")
    for key in list(os.environ):
        if key in CONFIG or key.startswith(("OPENAI_", "ROUTESMITH_", "KOMOOT_")):
            del os.environ[key]
    profile = json.loads(credentials.read(label) or "{}")
    os.environ.update({k: v for k, v in profile["settings"].items() if k in CONFIG})
    if profile["account"] != _account():
        raise ScheduleError("Scheduled account changed. Reinstall the schedule.")
    return profile["account"]


def _notify(outcome: Outcome) -> None:
    r = outcome.report
    if not (
        outcome.status or r.renamed or r.deleted or r.restored or r.enriched or r.notes_restored
    ):
        return
    message = (
        f"{r.renamed} renamed, {r.enriched} enriched, {r.deleted} deleted, "
        f"{r.restored} titles and {r.notes_restored} route notes restored."
    )
    if outcome.status:
        message += " Sync incomplete. Check Routesmith."
    # Only aggregate numbers and fixed text enter the notification.
    subprocess.run(
        ["/usr/bin/osascript", "-e", f'display notification "{message}" with title "Routesmith"'],
        timeout=15,
        check=True,
    )


def scheduled(label: str) -> int:
    logging.disable(logging.CRITICAL)
    try:
        account = _load(label)
        result = execute(Options(expected_account=account), lambda _: None)
    except Exception as exc:
        result = Outcome(error=exc)
    try:
        _notify(result)
    except (OSError, subprocess.SubprocessError):
        return 1
    return result.status


def _delete_profile(label: str) -> None:
    if keyring.get_password("routesmith", label):
        keyring.delete_password("routesmith", label)


def _install(plist: Path, root: Path, domain: str) -> None:
    if plist.exists() or plist.is_symlink():
        raise ScheduleError("Schedule already present. Run make schedule-remove first.")
    _account()
    root.mkdir(mode=0o700, parents=True, exist_ok=True)
    plist.parent.mkdir(parents=True, exist_ok=True)
    runtime = Path(tempfile.mkdtemp(prefix="schedule-", dir=root))
    python = runtime / "bin/python"
    linked = False
    try:
        # A regular install keeps launchd independent of the checkout and its .venv.
        subprocess.run([sys.executable, "-m", "venv", str(runtime)], check=True)
        subprocess.run([str(python), "-m", "pip", "install", "."], check=True)
        command = [str(python), "-I", "-m", "routesmith.scheduler"]
        subprocess.run([*command, "prepare"], check=True)
        subprocess.run([*command, "preflight"], check=True)
        (runtime / LABEL).touch(mode=0o600, exist_ok=False)
        with plist.open("xb") as file:
            linked = True
            plistlib.dump(_agent(python), file)
        subprocess.run(["/bin/launchctl", "bootstrap", domain, str(plist)], check=True)
    except BaseException:
        if linked:
            plist.unlink(missing_ok=True)
        shutil.rmtree(runtime)
        _delete_profile(runtime.name)
        raise
    print("Daily sync scheduled for 08:00 local time. No sync was started.")


def _remove(plist: Path, root: Path, domain: str) -> None:
    if not plist.exists():
        print("No schedule installed.")
        return
    agent = plistlib.loads(plist.read_bytes())
    python = Path(agent["ProgramArguments"][0])
    runtime = python.parent.parent
    if (
        plist.is_symlink()
        or runtime.is_symlink()
        or runtime.parent != root
        or not runtime.name.startswith("schedule-")
        or (runtime.exists() and not (runtime / LABEL).is_file())
        or agent != _agent(runtime / "bin/python")
    ):
        raise ScheduleError("Unrecognized LaunchAgent. No files removed.")
    target = f"{domain}/{LABEL}"
    loaded = subprocess.run(["/bin/launchctl", "print", target], capture_output=True)
    if loaded.returncode == 0:
        if b"state = running" in loaded.stdout:
            raise ScheduleError("Scheduled sync in progress. Wait for it to finish.")
        subprocess.run(["/bin/launchctl", "bootout", target], check=True)
    elif loaded.returncode != 113:
        raise ScheduleError("Could not verify LaunchAgent status. No files removed.")
    _delete_profile(runtime.name)
    if runtime.exists():
        shutil.rmtree(runtime)
    plist.unlink()
    print("Schedule removed. Credentials, history and cache retained.")


def main(action: str) -> int:
    if sys.platform != "darwin" or os.getuid() == 0:
        raise ScheduleError("Run as a logged-in macOS user.")
    library = Path.home() / "Library"
    root = library / "Application Support/Routesmith"
    plist = library / f"LaunchAgents/{LABEL}.plist"
    domain = f"gui/{os.getuid()}"
    if action == "install":
        _install(plist, root, domain)
    elif action == "remove":
        _remove(plist, root, domain)
    else:
        runtime = Path(sys.prefix)
        if runtime.parent != root or not runtime.name.startswith("schedule-"):
            raise ScheduleError("This operation requires an installed schedule.")
        if action == "prepare":
            _prepare(runtime.name)
        elif action == "preflight":
            _load(runtime.name)
        elif action == "run":
            return scheduled(runtime.name)
        else:
            raise ScheduleError("Use make schedule-install or make schedule-remove.")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main(sys.argv[1] if len(sys.argv) == 2 else ""))
    except ScheduleError as exc:
        raise SystemExit(str(exc)) from None
    except Exception:
        raise SystemExit(
            "Schedule setup failed. Check the keyring, login and launchd status."
        ) from None
