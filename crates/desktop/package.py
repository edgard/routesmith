"""Package a native release build without launching it or accessing the profile."""
import argparse
from pathlib import Path
import platform
import plistlib
import re
import shutil
import sys
import tempfile

from bench.run import ROOT, TARGET, PREVIEW, check_dependencies, command, digest, macos_minimum

VERSION = re.search(r'^version = "([^"]+)"$', (ROOT / "Cargo.toml").read_text(), re.M).group(1)
if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-rc\.[0-9]+)?", VERSION):
    raise ValueError("Invalid version")
PRODUCT = "Routesmith"
ARCHIVE = TARGET / "Routesmith-native-internal.zip"
SOURCES = {
    "routesmith-native": TARGET / "release/routesmith-native",
    "routesmith-worker": TARGET / "release/routesmith-worker",
}


def stage(base, archive=ARCHIVE):
    version = VERSION.split("-")[0]
    app = base / "Routesmith.app"
    contents = app / "Contents"
    mac = contents / "MacOS"
    res = contents / "Resources"
    mac.mkdir(parents=True)
    res.mkdir()
    plist = plistlib.loads((PREVIEW / "Info.plist").read_bytes())
    plist.update(CFBundleName=PRODUCT, CFBundleDisplayName=PRODUCT,
                 CFBundleIdentifier="org.routesmith.desktop", CFBundleExecutable="routesmith-native",
                 CFBundleShortVersionString=version, CFBundleVersion=VERSION.replace("-rc.", "fc"),
                 LSApplicationCategoryType="public.app-category.sports")
    minimum = plist["LSMinimumSystemVersion"]
    (contents / "Info.plist").write_bytes(plistlib.dumps(plist))
    for asset in (PREVIEW / "assets/icon.icns", ROOT / "LICENSE",
                  PREVIEW / "assets/OFL.txt", PREVIEW / "assets/LICENSE-LUCIDE"):
        shutil.copy2(asset, res)
    signing = ["codesign", "--force", "--sign", "-"]
    for name, source in SOURCES.items():
        binary = mac / name
        shutil.copy2(source, binary)
        assert command("lipo", "-archs", binary) == "arm64"
        assert macos_minimum(binary) == minimum, name
        links = command("otool", "-L", binary)
        assert "WebKit" not in links and "JavaScriptCore" not in links
        data = binary.read_bytes()
        assert b"ROUTESMITH_PREVIEW_FIXTURE" not in data and b"ROUTESMITH_BENCH_VIEW" not in data
        if name == "routesmith-worker":
            command(*signing, binary)
    command(*signing, app)
    command("ditto", "-c", "-k", "--keepParent", app, archive)
    installed = base / "Applications"
    command("ditto", "-x", "-k", archive, installed)
    copy = installed / app.name
    command("codesign", "--verify", "--deep", "--strict", copy)
    mac = copy / "Contents/MacOS"
    assert set(p.name for p in mac.iterdir()) == set(SOURCES)
    print("native", digest(archive), {k: digest(mac / k) for k in SOURCES})
    return mac


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.parse_args()
    if not __debug__:
        parser.error("Package verification requires Python assertions")
    if sys.platform == "darwin" and platform.machine() != "arm64":
        raise SystemExit("Mac packages require Apple silicon")
    command("cargo", "build", "--release", "--locked", "-p", "routesmith-native", "-p", "routesmith-worker")
    check_dependencies()
    out = TARGET / "packages"
    out.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out if sys.platform == "darwin" else None) as work:
        base = Path(work)
        if sys.platform == "darwin":
            archive = base / "candidate.zip"
            stage(base, archive)
            print("Ad hoc macOS signature. First launch may require approval in System Settings.")
            archive = archive.replace(out / f"Routesmith_{VERSION}_arm64.zip")
        elif sys.platform == "win32":
            archive = out / f"Routesmith_{VERSION}_x64-setup.exe"
            command("makensis", f"/DVERSION={VERSION}", f"/DOUTPUT={archive}", PREVIEW / "windows.nsi")
        elif sys.platform == "linux":
            archive = out / f"Routesmith_{VERSION}_amd64.deb"
            app = base / "usr/lib/routesmith"
            app.mkdir(parents=True)
            for name, source in SOURCES.items():
                shutil.copy2(source, app / name)
            for source, dest in [(PREVIEW / "assets/icon.png", "pixmaps/routesmith.png"),
                                 (PREVIEW / "routesmith.desktop", "applications/org.routesmith.desktop.desktop"),
                                 (ROOT / "LICENSE", "doc/routesmith/copyright"),
                                 (PREVIEW / "assets/OFL.txt", "doc/routesmith/OFL.txt"),
                                 (PREVIEW / "assets/LICENSE-LUCIDE", "doc/routesmith/LICENSE-LUCIDE")]:
                path = base / "usr/share" / dest
                path.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(source, path)
            control = base / "DEBIAN/control"
            control.parent.mkdir()
            control.write_text(f"""Package: routesmith
Version: {VERSION.replace("-rc", "~rc")}
Architecture: amd64
Maintainer: Routesmith <noreply@github.com>
Depends: libc6, libdbus-1-3, libfontconfig1, libwayland-client0, libxkbcommon-x11-0, libxcb1, libvulkan1
Description: Desktop library for planned Komoot rides
""")
            command("dpkg-deb", "--root-owner-group", "--build", base, archive)
            assert command("dpkg-deb", "--field", archive, "Package") == "routesmith"
        else:
            parser.error("Unsupported platform")
    checksum = digest(archive)
    if sys.platform == "darwin":
        archive.with_suffix(".zip.sha256").write_text(f"{checksum}  {archive.name}\n")
    print(checksum, archive)


if __name__ == "__main__":
    main()
