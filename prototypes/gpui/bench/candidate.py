"""Install and exercise only disposable copies of the native Apple silicon app."""
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile

from macos_package import sandbox
from run import ROOT, TARGET, PREVIEW, command, digest
from startup import check

PRODUCT = "Routesmith"
ARCHIVE = TARGET / "Routesmith-native-internal.zip"
SOURCES = {
    "routesmith-native": TARGET / "release/routesmith-native",
    "routesmith-worker": ROOT / "target/release/routesmith-worker",
}


def stage(base):
    def version_of(path):
        return re.search(r'^version = "([^"]+)"$', path.read_text(), re.M).group(1)

    version = version_of(ROOT / "Cargo.toml")
    assert version == version_of(PREVIEW / "connected/Cargo.toml")
    app = base / "Routesmith.app"
    contents = app / "Contents"
    mac = contents / "MacOS"
    res = contents / "Resources"
    mac.mkdir(parents=True)
    res.mkdir()
    plist = plistlib.loads((PREVIEW / "Info.plist").read_bytes())
    plist.update(CFBundleName=PRODUCT, CFBundleDisplayName=PRODUCT,
                 CFBundleIdentifier="org.routesmith.desktop", CFBundleExecutable="routesmith-native",
                 CFBundleShortVersionString=version, CFBundleVersion=version)
    assert plist["LSMinimumSystemVersion"] == "14.0"
    (contents / "Info.plist").write_bytes(plistlib.dumps(plist))
    for asset in (PREVIEW / "assets/icon.icns", ROOT / "LICENSE",
                  PREVIEW / "assets/OFL.txt", PREVIEW / "assets/LICENSE-LUCIDE"):
        shutil.copy2(asset, res)
    for name, source in SOURCES.items():
        binary = mac / name
        shutil.copy2(source, binary)
        assert command("lipo", "-archs", binary) == "arm64"
        assert "minos 14.0" in command("otool", "-l", binary), name
        links = command("otool", "-L", binary)
        assert "WebKit" not in links and "JavaScriptCore" not in links
        data = binary.read_bytes()
        assert b"ROUTESMITH_PREVIEW_FIXTURE" not in data and b"ROUTESMITH_BENCH_VIEW" not in data
        command("codesign", "--force", "--sign", "-", binary)
    command("codesign", "--force", "--sign", "-", app)
    command("ditto", "-c", "-k", "--keepParent", app, ARCHIVE)
    installed = base / "Applications"
    command("ditto", "-x", "-k", ARCHIVE, installed)
    copy = installed / app.name
    command("codesign", "--verify", "--deep", "--strict", copy)
    mac = copy / "Contents/MacOS"
    assert set(p.name for p in mac.iterdir()) == set(SOURCES)
    print("native", digest(ARCHIVE), {k: digest(mac / k) for k in SOURCES})
    return mac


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


def verify():
    with tempfile.TemporaryDirectory() as work:
        base = Path(work).resolve()
        mac = stage(base)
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
    else:
        verify()
