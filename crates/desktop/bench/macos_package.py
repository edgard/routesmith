"""Verify the standalone Apple silicon preview in isolated profiles."""
from pathlib import Path
import plistlib
import subprocess
import tempfile

from run import ROOT, TARGET, command, digest

APP = TARGET / "Routesmith Native Preview.app"
POLICY = """(version 1)
(allow default)
(deny network-outbound (remote ip "*:*"))
(deny file-read* file-write*
    (subpath (param "REAL_HOME")) (subpath (param "SOURCE"))
    (subpath "/Applications/Routesmith.app") (subpath "/Applications/Xcode.app")
    (subpath "/Library/Developer") (subpath "/opt/homebrew") (subpath "/usr/local"))
"""
NO_VAULT = '(deny mach-lookup (global-name "com.apple.securityd") (global-name "com.apple.securityd.xpc"))'


def sandbox(binary, home, fixture="standard", *, isolated_vault=None):
    policy = POLICY + NO_VAULT
    if isolated_vault is not None:
        if (binary.name != "routesmith-native" or home.name != "isolated"
                or not isolated_vault.is_file() or isolated_vault.resolve() != home / "Library/Keychains/login.keychain-db"
                or Path(tempfile.gettempdir()).resolve() not in home.parents):
            raise RuntimeError("Only a disposable native vault may access Keychain services")
        policy = POLICY
    temp = home / "tmp"
    temp.mkdir(parents=True, exist_ok=True)
    env = {"HOME": str(home), "CFFIXED_USER_HOME": str(home), "TMPDIR": f"{temp}/",
           "PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "LANG": "en_US.UTF-8"}
    args = ["/usr/bin/sandbox-exec", "-D", f"REAL_HOME={Path.home()}",
            "-D", f"SOURCE={ROOT}", "-p", policy, binary]
    env["ROUTESMITH_PREVIEW_FIXTURE"] = fixture
    return dict(args=args, env=env, cwd=home, stdin=subprocess.DEVNULL)


def launch(binary, home, probe):
    # Keep the caller's repository log descriptors out of the open-file snapshot.
    with subprocess.Popen(**sandbox(binary, home), stdout=subprocess.DEVNULL,
                          stderr=subprocess.DEVNULL) as child:
        temp = home / "tmp"
        try:
            pid = str(child.pid)
            subprocess.run([probe, pid], check=True, timeout=40)
            files = command("lsof", "-nP", "-p", pid)
            for marker in ("WebKit", "JavaScriptCore", "Routesmith Desktop", "LaunchAgents",
                           "IPv4", "IPv6", str(ROOT), "/Library/Developer/", "/opt/homebrew/"):
                if marker in files:
                    raise RuntimeError(f"Unexpected open file or socket matching {marker}")
            if subprocess.run(["pgrep", "-P", pid], capture_output=True).returncode != 1:
                raise RuntimeError("Could not verify absence of child processes")
            if not list(temp.glob("*/Data/*.sqlite")) or child.poll() is not None:
                raise RuntimeError("No live preview with an isolated account")
            print("Stable window, temporary SQLite store, no unexpected open files, sockets or children")
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(5)
                except subprocess.TimeoutExpired:
                    child.kill()


def verify():
    archive = APP.with_suffix(".zip")
    command("ditto", "-c", "-k", "--keepParent", APP, archive)
    with tempfile.TemporaryDirectory() as work:
        base = Path(work).resolve()
        command("ditto", "-x", "-k", archive, base)
        contents = base / APP.name / "Contents"
        info = plistlib.loads((contents / "Info.plist").read_bytes())
        binary = contents / "MacOS/routesmith-native-preview"
        if (info["CFBundleIdentifier"] != "org.routesmith.desktop.gpui-preview"
                or info["CFBundleExecutable"] != binary.name
                or info["LSMinimumSystemVersion"] != "14.0"
                or command("lipo", "-archs", binary) != "arm64"
                or "minos 14.0" not in command("otool", "-l", binary)):
            raise RuntimeError("Unexpected preview identity, architecture or deployment target")
        command("codesign", "--verify", "--strict", contents.parent)
        links = command("otool", "-L", binary).splitlines()[1:]
        if not links or any(not line.strip().startswith(("/System/Library/", "/usr/lib/"))
                            or "WebKit" in line or "JavaScriptCore" in line for line in links):
            raise RuntimeError("Unexpected linked libraries")
        print("Signed arm64 preview, macOS 14.0,", len(links), "system dependencies")
        print("Executable SHA-256", digest(binary))
        print("Archive SHA-256", digest(archive), archive.stat().st_size, "bytes")
        probe = base / "visible-window"
        command("swiftc", "-module-cache-path", TARGET / "swift-module-cache", Path(__file__).with_name("visible-window.swift"), "-o", probe)
        for n in range(2):
            launch(binary, base / f"Fresh user {n}", probe)
    if base.exists():
        raise RuntimeError("Temporary copy remains")
    print("Removed extracted app and temporary profiles.")


if __name__ == "__main__":
    verify()
