"""Install and exercise only disposable copies of the native Apple silicon app."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from macos_package import sandbox
from run import ROOT, TARGET, PREVIEW, command, digest
from startup import check

sys.path.insert(0, str(PREVIEW))
from package import ARCHIVE, stage


def run(mac, home, label, *favorite):
    binary = mac / "routesmith-native"
    with subprocess.Popen(**sandbox(binary, home)) as child:
        try:
            subprocess.run([TARGET / "close", str(child.pid), binary, "observe", label,
                            *favorite], check=True, timeout=30)
            assert child.poll() is None
            files = command("lsof", "-nP", "-p", str(child.pid))
            assert str(binary) in files and str(mac / "routesmith-worker") not in files
            assert "WebKit" not in files and "JavaScriptCore" not in files
            assert not (home / "Library/LaunchAgents").exists()
            print("Verified native", label)
        finally:
            if child.poll() is None:
                child.terminate()


def check_worker(mac, home):
    revision = "00000000-0000-4000-8000-000000000001"
    worker = mac / "routesmith-worker"
    native = mac / "routesmith-native"

    def invoke(binary, *args):
        opts = sandbox(binary, home)
        opts["args"].extend(args)
        return subprocess.run(**opts, capture_output=True, timeout=8)

    # No registration exists. A stale launch cannot claim a window or create a catalog.
    assert invoke(worker, revision).returncode == 1
    for args in [(), ("bad",), (revision,), (revision, "--unregister")]:
        assert invoke(native, "--scheduled", *args).returncode == 1
    assert not list(home.rglob("*.sqlite")) and not list(home.rglob("*.lock"))
    assert not (home / "Library/LaunchAgents").exists()

    # Observe the private handoff in a disposable copy without modifying the app.
    probe = home / "bin"
    probe.mkdir()
    copy = Path(shutil.copy2(worker, probe))
    receiver = probe / native.name
    receiver.write_text("#!/bin/sh\nprintf '%s\\n' \"$@\"\n")
    receiver.chmod(0o700)
    result = invoke(copy, revision)
    assert result.returncode == 0 and result.stdout.decode().splitlines() == ["--scheduled", revision]
    assert invoke(copy, revision, "extra").returncode == 1
    receiver.unlink()
    receiver.symlink_to("/usr/bin/true")
    assert invoke(copy, revision).returncode == 1
    print("Verified worker handoff, stale registration refusal and no window or database")


def verify():
    with tempfile.TemporaryDirectory() as work:
        base = Path(work).resolve()
        mac = stage(base)
        check_worker(mac, base / "worker")
        check(mac / "routesmith-native")
    assert not base.exists()


def roundtrip(home):
    assert home.name == "roundtrip" and (home / "disposable").is_file()
    favorite = "Favorite Lakeside gravel"
    undo = "Unfavorite Lakeside gravel"
    with tempfile.TemporaryDirectory() as work:
        base = Path(work).resolve()
        command("ditto", "-x", "-k", ARCHIVE, base)
        mac = base / "Routesmith.app/Contents/MacOS"
        run(mac, home, "Refresh", favorite, undo)
        run(mac, home, "Refresh", undo, favorite)
        run(mac, home, favorite)
        preview = Path(shutil.copy2(TARGET / "release/routesmith-native-preview", base))
        def records():
            return {p: digest(p) for p in home.glob("Library/**/*.sqlite")}
        before = records()
        assert before
        with subprocess.Popen(**sandbox(preview, home)) as child:
            try:
                subprocess.run([TARGET / "close", str(child.pid), preview, "observe", "Refresh",
                                favorite, undo], check=True, timeout=30)
                assert list((home / "tmp").glob("*/Data/*.sqlite"))
                assert records() == before
            finally:
                if child.poll() is None:
                    child.terminate()


def handoff(home, phase):
    assert home.name == "shell" and (home.parent / "test-provider/requests").is_file()
    def state():
        return {p: digest(p) for p in home.glob("Library/**/*.sqlite")}
    before = state()
    assert any(p.name.endswith(".journal.sqlite") for p in before)
    print("Interrupted", phase, flush=True)
    with tempfile.TemporaryDirectory() as work:
        base = Path(work).resolve()
        command("ditto", "-x", "-k", ARCHIVE, base)
        mac = base / "Routesmith.app/Contents/MacOS"
        for _ in range(2):
            run(mac, home, "Refresh")
            assert state() == before


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--roundtrip":
        roundtrip(Path(sys.argv[2]).resolve())
    elif len(sys.argv) == 4 and sys.argv[1] == "--handoff":
        handoff(Path(sys.argv[2]).resolve(), sys.argv[3])
    elif len(sys.argv) == 1 and __debug__:
        verify()
    else:
        raise SystemExit("Use candidate.py with assertions enabled and no arguments")
