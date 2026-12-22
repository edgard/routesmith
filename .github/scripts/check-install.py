"""Exercise the actual installer only on a fresh GitHub-hosted runner."""
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile
import time

if not __debug__ or os.getenv("GITHUB_ACTIONS") != "true" or os.getenv("ROUTESMITH_SMOKE_HOST") != "github-hosted":
    raise SystemExit("Install checks require a disposable GitHub runner with assertions enabled")


def run(*args):
    return subprocess.run(args, check=True, timeout=100, stdout=subprocess.PIPE).stdout


def launch(folder, visible):
    ext = ".exe" if sys.platform == "win32" else ""
    app = folder / ("routesmith-native" + ext)
    worker = folder / ("routesmith-worker" + ext)
    assert app.is_file() and worker.is_file()
    if sys.platform != "darwin":
        for binary in (app, worker):
            assert binary.read_bytes() == (Path("target/release") / binary.name).read_bytes()
    run(app, "--licenses")
    assert subprocess.run([worker, "invalid"], timeout=10).returncode == 1
    with subprocess.Popen([app], cwd=folder) as child:
        try:
            visible(str(child.pid))
            time.sleep(2)
            assert child.poll() is None, "Installed application exited during startup"
            print("Verified installed app window and worker:", folder)
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(10)
                except subprocess.TimeoutExpired:
                    child.kill()


packages = Path("target/packages").resolve()
if sys.platform == "darwin":
    [installer] = packages.glob(f"Routesmith_*_{platform.machine()}.zip")
    with tempfile.TemporaryDirectory() as temp:
        probe = Path(temp) / "visible-window"
        run("swiftc", "crates/desktop/bench/visible-window.swift", "-o", probe)
        run("ditto", "-x", "-k", installer, temp)
        bundle = Path(temp) / "Routesmith.app"
        run("codesign", "--verify", "--deep", "--strict", bundle)
        launch(bundle / "Contents/MacOS", lambda pid: run(probe, pid))
elif sys.platform == "win32":
    [installer] = packages.glob("Routesmith_*_x64-setup.exe")
    folder = Path(os.environ["LOCALAPPDATA"]) / "Routesmith"
    assert not folder.exists()
    run(installer, "/S")

    def visible(pid):
        run("pwsh", "-NoProfile", "-Command", f"""
            for ($i=0; $i -lt 80; $i++) {{
                if ((Get-Process -Id {pid} -ErrorAction Stop).MainWindowHandle -ne 0) {{ exit 0 }}
                Start-Sleep -Milliseconds 500
            }}
            exit 1
        """)

    launch(folder, visible)
    run(folder / "Uninstall.exe", "/S", "_?=" + str(folder))
    assert not (folder / "routesmith-native.exe").exists()
    assert not (folder / "routesmith-worker.exe").exists()
elif sys.platform == "linux":
    [installer] = packages.glob("Routesmith_*_amd64.deb")
    folder = Path("/usr/lib/routesmith")
    assert not folder.exists()
    run("sudo", "dpkg", "--install", installer)
    assert not run("dpkg", "--verify", "routesmith")
    launch(folder, lambda pid: run("timeout", "40", "xdotool", "search", "--sync",
                                   "--onlyvisible", "--name", "^Routesmith$"))
    run("sudo", "dpkg", "--remove", "routesmith")
    assert not folder.exists()
else:
    raise SystemExit("Unsupported installer")
print("Installer verified:", installer.name)
