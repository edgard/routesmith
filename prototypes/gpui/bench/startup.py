"""Exercise both release entry points without access to the installed profile."""
import contextlib
from pathlib import Path
import shutil
import sqlite3
import subprocess
import tempfile

from macos_package import sandbox
from run import PREVIEW, TARGET, command, digest


@contextlib.contextmanager
def observe(binary, home, label):
    with subprocess.Popen(**sandbox(binary, home), stdout=subprocess.DEVNULL) as child:
        try:
            subprocess.run([TARGET / "close", str(child.pid), binary, "observe", label],
                           check=True, timeout=25)
            assert child.poll() is None
            yield
        finally:
            if child.poll() is None:
                child.terminate()


def check(installed=None):
    tree = command("cargo", "tree", "--manifest-path", PREVIEW / "Cargo.toml", "--frozen",
                   "-p", "routesmith-native", "-e", "normal,build", "--format", "{p} [{f}]")
    for marker in ("synthetic", "window-check", "test-support", "tauri ", "wry "):
        assert marker not in tree, marker
    command("swiftc", "-module-cache-path", TARGET / "swift-module-cache",
            PREVIEW / "bench/close.swift", "-o", TARGET / "close")
    with tempfile.TemporaryDirectory() as work:
        base = Path(work).resolve()
        native = installed or Path(shutil.copy2(TARGET / "release/routesmith-native", base))
        preview = Path(shutil.copy2(TARGET / "release/routesmith-native-preview", base))
        assert command("lipo", "-archs", native) == "arm64"
        links = command("otool", "-L", native)
        assert "WebKit" not in links and "JavaScriptCore" not in links
        with observe(native, base / "empty", "Connect Komoot"):
            assert not list((base / "empty").rglob("*.sqlite"))
        with observe(preview, base / "fixture", "All routes, 9"):
            [seed] = (base / "fixture/tmp").glob("*/Data")
            for case in ("saved", "locked", "damaged"):
                home = base / case
                data = home / "Library/Application Support/Routesmith Desktop"
                cache = home / "Library/Caches/Routesmith Desktop"
                shutil.copytree(seed, data)
                if seed.with_name("Cache").exists():
                    shutil.copytree(seed.with_name("Cache"), cache)
                device = data / "device.sqlite"
                with contextlib.ExitStack() as stack:
                    if case == "locked":
                        conn = stack.enter_context(contextlib.closing(sqlite3.connect(device)))
                        conn.execute("BEGIN EXCLUSIVE")
                    elif case == "damaged":
                        device.write_bytes(b"damaged")
                    def records():
                        return {p: digest(p) for p in home.glob("Library/**/*.sqlite")}
                    before = records()
                    with observe(native, home, "All routes, 9" if case == "saved" else "Retry"):
                        assert not (home / "Library/LaunchAgents").exists()
                    assert records() == before, case
                    print(case, "unchanged")


if __name__ == "__main__":
    check()
