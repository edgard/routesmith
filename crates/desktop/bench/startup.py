"""Exercise both release entry points without access to the installed profile."""
import contextlib
from pathlib import Path
import shutil
import sqlite3
import subprocess
import tempfile
import time

from macos_package import sandbox
from run import PREVIEW, TARGET, command, digest


@contextlib.contextmanager
def observe(binary, home, label):
    with subprocess.Popen(**sandbox(binary, home), stdout=subprocess.DEVNULL) as child:
        try:
            subprocess.run([TARGET / "close", str(child.pid), binary, "observe", label],
                           check=True, timeout=25)
            assert child.poll() is None
            yield child
        finally:
            if child.poll() is None:
                child.terminate()


def check(installed=None):
    tree = command("cargo", "tree", "--manifest-path", PREVIEW / "Cargo.toml", "--frozen",
                   "-p", "routesmith-native", "-p", "routesmith-worker", "-e", "normal,build", "--format", "{p} [{f}]")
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
        empty = base / "empty"
        with observe(native, empty, "Connect Komoot") as first:
            for _ in range(2):
                command(TARGET / "close", str(first.pid), native, "minimize")
                with subprocess.Popen(**sandbox(native, empty)) as second:
                    try:
                        assert second.wait(5) == 0
                    finally:
                        if second.poll() is None:
                            second.terminate()
                command(TARGET / "close", str(first.pid), native, "raised")
                assert first.poll() is None
            assert not list(empty.rglob("*.sqlite"))
            print("Repeated launches restored one original window")
        with contextlib.ExitStack() as stack:
            children = [stack.enter_context(subprocess.Popen(**sandbox(native, empty))) for _ in range(2)]
            try:
                for _ in range(100):
                    if any(child.poll() is not None for child in children):
                        break
                    time.sleep(0.05)
                [first] = [child for child in children if child.poll() is None]
                assert all(child is first or child.returncode == 0 for child in children)
                command(TARGET / "close", str(first.pid), native, "observe", "Connect Komoot")
                command(TARGET / "close", str(first.pid), native, "raised")
                print("Concurrent relaunch acquired the same profile exactly once after exit")
            finally:
                for child in children:
                    if child.poll() is None:
                        child.terminate()
        with observe(preview, base / "fixture", "All routes, 9"):
            [seed] = (base / "fixture/tmp").glob("*/Data")
            shutil.copytree(seed, base / "Data")
            if seed.with_name("Cache").exists():
                shutil.copytree(seed.with_name("Cache"), base / "Cache")
        seed = base / "Data"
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
