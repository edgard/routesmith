"""Run native actions under the package restrictions, then close real preview windows."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from macos_package import APP, TARGET, command, digest, sandbox
from run import display_mode


def verify():
    display_mode(capture=False)
    with tempfile.TemporaryDirectory() as work:
        base = Path(work).resolve()
        if "--events" not in sys.argv:
            builds = command("cargo", "test", "--frozen", "--release", "--manifest-path",
                             TARGET.parent / "Cargo.toml", "-p", "routesmith-native", "--lib", "--no-run", "--message-format=json")
            [tests] = [row["executable"] for row in map(json.loads, builds.splitlines())
                       if row.get("executable") and row["profile"]["test"]]
            suite = base / "tests"
            shutil.copy2(tests, suite)
            run = sandbox(suite, base / "actions")
            run["args"].extend(["--include-ignored", "--test-threads=1"])
            subprocess.run(**run, check=True, timeout=300)

        probe = base / "close"
        command("swiftc", "-module-cache-path", TARGET / "swift-module-cache",
                Path(__file__).with_name("close.swift"), "-o", probe)
        command("ditto", "-x", "-k", APP.with_suffix(".zip"), base)
        app = base / APP.name
        command("codesign", "--verify", "--strict", app)
        binary = app / "Contents/MacOS/routesmith-native-preview"
        print("Extracted preview SHA-256", digest(binary), flush=True)
        for state in (["events"] if "--events" in sys.argv else ["browse", "search", "refresh"]):
            fixture = "mixed" if state in ("events", "refresh") else "standard"
            for action in (["quit"] if state == "events" else ["close", "cmd-w", "quit"]):
                home = base / f"{state}-{action}"
                with subprocess.Popen(**sandbox(binary, home, fixture),
                                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as child:
                    try:
                        subprocess.run([probe, str(child.pid), binary, state, action],
                                       check=True, timeout=40)
                        assert child.wait(3) == 0
                    finally:
                        if child.poll() is None:
                            child.kill()
    assert not base.exists()
    print("Temporary profiles and app removed.")


if __name__ == "__main__":
    verify()
