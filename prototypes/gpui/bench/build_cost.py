"""Paired local release build costs. Run from the repository root on macOS."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

from run import ROOT, command, digest

sources = command("git", "ls-files", "-co", "--exclude-standard", "--",
                  "Cargo.*", "LICENSE", "crates", "src-tauri", "ui", "package*.json",
                  "vite.config.ts", "tsconfig.json", "prototypes/gpui").splitlines()


def trial(base, shell, number):
    native = shell == "gpui"
    project = base / "prototypes/gpui" if native else base
    label = base / ("prototypes/gpui/src/library/sidebar.rs" if native else "ui/src/Navigation.svelte")
    word = '"Library",' if native else ">Library</button"
    assert label.read_text().count(word) == 1
    env = dict(os.environ, CARGO_NET_OFFLINE="true")
    env.pop("CARGO_TARGET_DIR", None)
    if not native:
        env["TAURI_CONFIG"] = (base / "src-tauri/tauri.preview.conf.json").read_text()
    cargo = ["cargo", "build", "--release", "--frozen"]
    if not native:
        cargo += ["-p", "routesmith-desktop", "--features", "synthetic,custom-protocol"]
    binary = project / "target/release" / ("routesmith-native-preview" if native else "routesmith-desktop")
    for kind in ("clean", "label"):
        if kind == "label":
            label.write_text(label.read_text().replace(word, word.replace("Library", "My library")))
        start = time.monotonic()
        if not native:
            subprocess.run(["npm", "run", "build"], cwd=project, check=True, stdout=subprocess.DEVNULL)
        subprocess.run(cargo, cwd=project, env=env, check=True)
        elapsed = time.monotonic() - start
        current = digest(binary)
        if kind == "clean":
            original = current
        elif current == original:
            raise RuntimeError("The edited label was not embedded")
        print(json.dumps(dict(trial=number, shell=shell, kind=kind, seconds=round(elapsed, 3),
                              bytes=binary.stat().st_size, sha256=current)), flush=True)
        if kind == "clean" and number == 1:
            try:
                package(project, native, env)
            except subprocess.CalledProcessError as error:
                print(json.dumps({"package_error": str(error)}), flush=True)


def package(project, native, env):
    if native:
        cmd = ["sh", "macos-bundle.sh", "--release"]
        app = project / "target/Routesmith Native Preview.app"
    else:
        cmd = ["npm", "run", "tauri", "--", "bundle", "-b", "app", "-c",
               "src-tauri/tauri.preview.conf.json", "-f", "synthetic,custom-protocol", "--ci"]
        app = project / "target/release/bundle/macos/Routesmith Preview.app"
    subprocess.run(cmd, cwd=project, env=env, check=True, stdout=subprocess.DEVNULL)
    subprocess.run(["codesign", "--verify", "--strict", app], check=True)
    archive = app.with_suffix(".zip")
    subprocess.run(["ditto", "-c", "-k", "--keepParent", app, archive], check=True)
    print(json.dumps(dict(app=app.name, zip_bytes=archive.stat().st_size,
                          installed_bytes=sum(p.stat().st_size for p in app.rglob("*") if p.is_file()),
                          sha256=digest(archive))), flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as source:
        for name in sources:
            dest = Path(source) / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(ROOT / name, dest)
        for number in range(1, 4):
            for shell in (["gpui", "tauri"] if number % 2 else ["tauri", "gpui"]):
                with tempfile.TemporaryDirectory() as work:
                    base = Path(work)
                    shutil.copytree(source, base, dirs_exist_ok=True)
                    if shell == "tauri":
                        shutil.copytree(ROOT / "node_modules", base / "node_modules", symlinks=True)
                    trial(base, shell, number)
