"""Verify native provider storage in an ephemeral macOS user home, with no external accounts."""
from pathlib import Path
import argparse
import plistlib
import secrets
import shutil
import subprocess
import sys
import tempfile

from candidate import ARCHIVE, check_worker, run as run_app
from package import VERSION
from macos_package import sandbox
from run import PREVIEW, TARGET, command, digest
from startup import observe

# The security CLI can create files only in the disposable home. Never set a
# default keychain, alter a search list, unlock a user's vault or request a secret.
POLICY = """(version 1)
(allow default)
(deny file-read* (subpath (param "REAL_HOME")))
(deny network-outbound (remote ip "*:*"))
(deny file-write*)
(allow file-write* (subpath (param "DISPOSABLE")) (literal "/dev/null"))
"""


def install(archive, base):
    command("ditto", "-x", "-k", archive, base)
    app = base / "Routesmith.app"
    command("codesign", "--verify", "--deep", "--strict", app)
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    assert info["CFBundleIdentifier"] == "org.routesmith.desktop"
    assert info["CFBundleExecutable"] == "routesmith-native"
    assert {p.name for p in (app / "Contents/MacOS").iterdir()} == {"routesmith-native", "routesmith-worker"}
    print("Installed", info["CFBundleVersion"], digest(archive))
    return info["CFBundleVersion"]


def verify(upgrade=None):
    if not __debug__ or sys.platform != "darwin":
        raise SystemExit("Use macOS Python with assertions enabled")
    command("swiftc", "-module-cache-path", TARGET / "swift-module-cache",
            PREVIEW / "bench/close.swift", "-o", TARGET / "close")
    with tempfile.TemporaryDirectory() as work:
        base = Path(work).resolve()
        home = base / "isolated"
        keys = home / "Library/Keychains"
        keys.mkdir(parents=True)
        vault = keys / "login.keychain-db"
        version = install(upgrade[0] if upgrade else ARCHIVE, base)
        binary = base / "Routesmith.app/Contents/MacOS/routesmith-native"
        preview = Path(shutil.copy2(TARGET / "release/routesmith-native-preview", base))
        with observe(preview, base / "fixture", "All routes, 9"):
            [seed] = (base / "fixture/tmp").glob("*/Data")
            shutil.copytree(seed, home / "Library/Application Support/Routesmith Desktop")
            if seed.with_name("Cache").exists():
                shutil.copytree(seed.with_name("Cache"), home / "Library/Caches/Routesmith Desktop")
        if upgrade:
            # Exercise the previous build with no Keychain access. A new ad hoc
            # signature cannot be assumed to inherit the old build's grants.
            favorite = "Favorite Lakeside gravel"
            undo = "Unfavorite Lakeside gravel"
            run_app(binary.parent, home, "Refresh", favorite, undo)
            records = {p: digest(p) for p in home.glob("Library/**/*.sqlite")}
            assert records
            (base / "Routesmith.app").rename(base / "previous.app")
            previous = version
            version = install(upgrade[1], base)
            assert version != previous
        assert version == VERSION.replace("-rc.", "fc")
        if upgrade:
            check_worker(binary.parent, base / "worker")
            run_app(binary.parent, home, undo)
            assert records == {p: digest(p) for p in home.glob("Library/**/*.sqlite")}
            run_app(binary.parent, home, "Refresh", undo, favorite)
            run_app(binary.parent, home, favorite)
            print("Verified same-path native upgrade, unchanged records on open, favorite reversal and restart")
        env = sandbox(binary, home)["env"]

        def security(*args):
            return subprocess.run(
                ["/usr/bin/sandbox-exec", "-D", "REAL_HOME=" + str(Path.home()), "-D",
                 "DISPOSABLE=" + str(home), "-p", POLICY, "/usr/bin/security", *args],
                cwd=home, env=env, stdin=subprocess.DEVNULL, text=True, capture_output=True, timeout=10)

        before = security("list-keychains", "-d", "user")
        default = security("default-keychain", "-d", "user")
        if before.returncode or before.stdout.strip() or not default.returncode or default.stdout.strip():
            raise RuntimeError("UNVERIFIED Expected an empty isolated user keychain domain")
        if security("create-keychain", "-p", secrets.token_urlsafe(32), vault).returncode:
            raise RuntimeError("UNVERIFIED Could not create isolated keychain")

        def isolated():
            current = security("default-keychain", "-d", "user")
            search = security("list-keychains", "-d", "user")
            if (not vault.is_file() or vault.resolve() != vault or current.returncode or search.returncode
                    or current.stdout.strip().strip('"') != str(vault)
                    or [p.strip().strip('"') for p in search.stdout.splitlines()] != [str(vault)]):
                raise RuntimeError("UNVERIFIED Cannot prove user vault isolation")

        def present():
            isolated()
            item = security("find-generic-password", "-s", "Routesmith Desktop", vault)
            if item.returncode not in (0, 44):
                raise RuntimeError("UNVERIFIED Keychain status unavailable")
            return item.returncode == 0

        def run(action):
            isolated()
            if action == "unavailable":
                empty = base / "without-vault"
                shutil.copytree(home / "Library/Application Support", empty / "Library/Application Support")
                shutil.copytree(home / "Library/Caches", empty / "Library/Caches")
                options = sandbox(binary, empty)
            else:
                options = sandbox(binary, home, isolated_vault=vault)
            with subprocess.Popen(**options, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as child:
                try:
                    subprocess.run([TARGET / "close", str(child.pid), binary, "vault", action],
                                   check=True, timeout=32)
                finally:
                    if child.poll() is None:
                        child.terminate()
                        child.wait(timeout=5)

        assert not present()
        run("unavailable")
        run("save")
        assert present()
        protected = {p: digest(p) for p in home.glob("Library/**/*.sqlite")}
        assert protected
        with observe(preview, home, "All routes, 9"):
            assert present()
            assert all(digest(p) == value for p, value in protected.items())
        run("read")
        assert present()
        run("remove")
        assert not present()
        run("absent")
        assert not present()
        run("missing-session")
        assert all(digest(p) == value for p, value in protected.items())
        isolated()
        # A different creator and no trusted apps simulate a rebuilt ad hoc binary.
        assert not security("add-generic-password", "-s", "Routesmith Desktop",
                            "-a", "komoot/990001", "-w", "fixture", "-T", "", vault).returncode
        assert present()
        run("restricted-session")
        assert present()
        # Refresh publishes progress even when discovery cannot read the session.
        current = {p: digest(p) for p in home.glob("Library/**/*.sqlite")}
        changed = {p for p in current.keys() | protected.keys() if current.get(p) != protected.get(p)}
        assert changed == {home / "Library/Application Support/Routesmith Desktop/progress.sqlite"}, changed
        print("Only temporary refresh progress changed")
        assert not (home / "Library/LaunchAgents").exists()
    assert not base.exists()
    print("Verified native save, Preview isolation, native restart, removal and cleanup")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--upgrade", type=Path, nargs=2, metavar=("PREVIOUS_ZIP", "CANDIDATE_ZIP"),
                        help="Use two independently verified native ZIPs to check profile upgrades and credential recovery")
    verify(parser.parse_args().upgrade)
