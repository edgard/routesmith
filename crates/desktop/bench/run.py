"""Collect native release traces. Run after build.sh on the Mac reference host."""

import argparse
import gzip
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import subprocess
import tempfile

PREVIEW = Path(__file__).resolve().parents[1]
ROOT = PREVIEW.parents[1]
TARGET = ROOT / "target"
APPS = {
    "gpui": TARGET / "release/routesmith-native-preview",
}
RECORDER = TARGET / "capture"
FIXTURES = {
    "overview": "e324a1b71f213c91b55fbb14c6d7d2f4d5a45cc08f1c330fa17f98ce242c5f31",
    "mixed": "47a4397df5be9dca18b4cb55c67788540fb5ae21ea0f0bcdbea5375058f1a7c8",
    "long": "5ef8b545eb05aea42978aeabe0880ffc0642692e2d737147beb0a922c26d93aa",
}
PHASES = {
    "p2": [(f, v) for f in ("overview", "mixed") for v in ("list", "grid")],
    "p3": [("overview", "map"), ("mixed", "map"), ("long", "cursor")],
}


def fixtures(phase):
    return {f: FIXTURES[f] for f, _ in PHASES[phase]}


def workloads(phase):
    for trial in range(1, 4):
        for fixture, view in PHASES[phase]:
            yield trial, fixture, view, "gpui", f"{trial}-{fixture}-{view}-gpui"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True).strip()


def macos_minimum(binary):
    return next(line.split()[1] for line in command("otool", "-l", binary).splitlines()
                if line.strip().startswith("minos "))


def check_dependencies():
    tree = command("cargo", "tree", "--manifest-path", PREVIEW / "Cargo.toml", "--frozen",
                   "-p", "routesmith-native", "-p", "routesmith-worker", "-e", "normal,build", "--format", "{p} [{f}]")
    for marker in ("synthetic", "window-check", "test-support", "tauri ", "wry "):
        if marker in tree:
            raise ValueError(f"Unexpected production dependency or feature: {marker}")


def display_mode(*, capture):
    try:
        hz, scale = command(RECORDER, "--preflight" if capture else "--display").split()
        return float(hz), int(scale)
    except subprocess.CalledProcessError as error:
        raise SystemExit(f"UNVERIFIED: {error.output.strip()}") from error


def matched_rate(rates):
    rates = list(rates)
    if not rates or any(type(hz) not in (int, float) or not math.isfinite(hz) or hz <= 0
                        for hz in rates):
        raise ValueError("Missing or invalid refresh rate")
    if len(set(rates)) != 1:
        raise ValueError("Refresh rate changed between runs")
    return rates[0]


def collect(app, fixture, view):
    # Separate temporary files avoid pipe backpressure during a scroll sweep.
    env = dict(os.environ, ROUTESMITH_PREVIEW_FIXTURE=fixture, ROUTESMITH_BENCH_VIEW=view)
    with tempfile.TemporaryFile() as output, tempfile.TemporaryFile() as frames:
        child = subprocess.Popen([APPS[app]], env=env, stdout=output, stderr=subprocess.STDOUT)
        capture = subprocess.Popen(
            [RECORDER, str(child.pid)], stdout=frames, stderr=subprocess.STDOUT
        )
        deadline = 240 if view == "map" else 100
        for process, stream, timeout in [(child, output, deadline), (capture, frames, 5)]:
            try:
                process.wait(timeout=timeout)
            except subprocess.TimeoutExpired:
                process.terminate()
                process.wait(timeout=5)
                stream.write(b"\nP2 ERROR Timeout\n")
            if process.returncode:
                stream.write(f"\nP2 ERROR Process exit {process.returncode}\n".encode())

        def lines(stream):
            stream.seek(0)
            return [s[3:] for s in stream.read().decode().splitlines() if s.startswith("P2 ")]

        return lines(output) + lines(frames)


def environment(files):
    return {
        "base": command("git", "rev-parse", "HEAD"),
        "macOS": command("sw_vers", "-productVersion"),
        "build": command("sw_vers", "-buildVersion"),
        "arch": platform.machine(),
        "cpu": command("sysctl", "-n", "machdep.cpu.brand_string"),
        "ram": int(command("sysctl", "-n", "hw.memsize")),
        "power": [
            s.strip() for s in command("pmset", "-g", "custom").splitlines() if "powermode" in s
        ],
        "versions": [
            command(*args)
            for args in [
                ("rustc", "-V"),
                ("cargo", "-V"),
                ("xcrun", "--show-sdk-version"),
            ]
        ],
        "sha256": {str(path.relative_to(ROOT)): digest(path) for path in files},
    }


def run(directory, phase):
    mode = display_mode(capture=True)
    # Refuse to launch an ordinary build, particularly the installed desktop.
    if b"ROUTESMITH_BENCH_VIEW" not in APPS["gpui"].read_bytes():
        raise SystemExit("Build the native driver with bench/build.sh first")
    directory.mkdir(parents=True, exist_ok=False)
    files = [
        APPS["gpui"],
        RECORDER,
        ROOT / "Cargo.lock",
    ]
    metadata = {
        **environment(files),
        "phase": phase,
        "scale": mode[1],
        "native": True,
        "fixtures": fixtures(phase),
        "workloads": [],
    }
    for trial, fixture, view, app, key in workloads(phase):
        if display_mode(capture=True) != mode:
            raise SystemExit("UNVERIFIED: Display mode changed between trials")
        if digest(APPS[app]) != metadata["sha256"][str(APPS[app].relative_to(ROOT))]:
            raise SystemExit("Executable changed during comparison")
        print(key, flush=True)
        trace = collect(app, fixture, view)
        if display_mode(capture=True) != mode:
            raise SystemExit("UNVERIFIED: Display mode changed during trial")
        (directory / (key + ".txt.gz")).write_bytes(
            gzip.compress(("\n".join(trace) + "\n").encode(), mtime=0)
        )
        metadata["workloads"].append(key)
        (directory / "environment.json").write_text(json.dumps(metadata, indent=2) + "\n")
        errors = [s for s in trace if s.startswith("ERROR")]
        print(
            next((s for s in trace if s.startswith("DONE")), "Incomplete"),
            sum(s.startswith("FRAME") for s in trace),
            "frames",
            *errors,
            flush=True,
        )
        if errors and trial == 1:
            raise SystemExit("Inspect the failed trial before continuing")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="New directory for all raw traces")
    parser.add_argument("--phase", choices=PHASES, default="p2")
    args = parser.parse_args()
    run(args.directory, args.phase)
