"""Native macOS launch, refresh and idle trials."""
import ctypes
import gzip
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time

from run import APPS, FIXTURES, ROOT, command, digest, display_rate, environment, matched_rate

INPUTS = {
    "standard": "95bfde788ef43bacf336526f7f15255fe7119a10058f9b38089834a1e366d1b0",
    "overview": FIXTURES["overview"], "mixed": FIXTURES["mixed"],
}


def processes():
    for line in command("ps", "-axww", "-o", "pid=,ppid=,rss=,time=,comm=").splitlines():
        pid, parent, rss, cpu, name = line.split(None, 4)
        yield int(pid), int(parent), int(rss), cpu, Path(name).name


def sample(root, owner, old, responsible):
    # WebKit's XPC processes have launchd as parent and share the shell's
    # responsible PID. Exclude every pre-existing PID before matching.
    procs = {}
    for pid, parent, rss, cpu, name in processes():
        if pid in old or (pid != root and parent != root and not (
            name.startswith("com.apple.WebKit.") and responsible(pid) == owner
        )):
            continue
        minutes, seconds = cpu.split(":")
        procs[pid] = [name, rss, 60 * int(minutes) + float(seconds)]
    return procs


TOURING = "3b22f5600e4697a53ec2c15161ca2cb5575d06a41864306a6714fb61a756117e"


def collect(mode, home):
    shell = "gpui"
    hz = display_rate(capture=False)
    fixture = {"launch": "standard", "refresh": "overview", "resources": "mixed", "touring": "touring"}[mode]
    env = dict(os.environ, ROUTESMITH_PREVIEW_FIXTURE=fixture, ROUTESMITH_BENCH_VIEW="resources" if mode == "touring" else mode)
    if mode == "launch":
        home.mkdir(exist_ok=True)
        env.update(HOME=str(home), CFFIXED_USER_HOME=str(home))
    old = {row[0] for row in processes()} if mode != "launch" else set()
    start = time.time()
    with tempfile.TemporaryFile() as output, subprocess.Popen(
        [APPS[shell]], env=env, stdout=output, stderr=subprocess.STDOUT
    ) as child:
        samples = []
        try:
            if mode != "launch":
                responsible = ctypes.CDLL(None).responsibility_get_pid_responsible_for_pid
                owner = responsible(child.pid)
                assert owner > 0
                tick = time.monotonic()
                deadline = tick + 720
                while child.poll() is None:
                    if time.monotonic() > deadline:
                        output.seek(0)
                        raise TimeoutError(mode, output.read()[-1200:])
                    before = time.time()
                    procs = sample(child.pid, owner, old, responsible)
                    if child.pid in procs:
                        samples.append([round(1000 * before, 2), procs])
                    tick = max(tick + 0.05, time.monotonic())
                    time.sleep(max(0, tick - time.monotonic()))
            child.wait(timeout=30)
            output.seek(0)
            log = output.read().decode()
        finally:
            if child.poll() is None:
                child.kill()
    records = [s[3:] for s in log.splitlines() if s.startswith("P2 ")]
    if child.returncode or not records or records[-1] != "DONE 1":
        records.append(f"ERROR exit {child.returncode}: {log[-1200:]}")
    return {"start": 1000 * start, "events": records, "samples": samples, "shell": shell,
            "mode": mode, "hz": hz}


def phase_costs(events, shell, start, end):
    names = (["service", "snapshot", "index", "geometry", "handoff"] if shell == "gpui"
             else ["service", "snapshot", "transfer", "index"])
    points = [(name, float(t)) for tag, name, t in events if tag == "PHASE" and float(t) >= start]
    if [name for name, _ in points] != names:
        raise ValueError(f"Unexpected refresh phases: {points}")
    costs = {}
    for name, t in points + [("ready", end)]:
        if not start <= t <= end:
            raise ValueError(f"Invalid refresh phase time: {name}")
        costs[name] = t - start
        start = t
    return costs


def report(data):
    if data["events"] and data["events"][-1].startswith("ERROR"):
        raise ValueError(data["events"][-1])
    events = [s.split() for s in data["events"] if not s.startswith(("PHASE ", "MAP "))]
    assert events[0][0] == "INTERACTIVE" and events[-1] == ["DONE", "1"]
    elapsed = float(events[0][1]) - data["start"]
    if data["mode"] == "launch":
        assert elapsed > 0 and len(events) == 2
        return elapsed
    assert [s[:2] for s in events[2:-1]] == (
        [["SETTLE", "0"], ["SETTLE", "100"]] if data["mode"] in ("resources", "touring") else []
    )
    _, start, end = events[1]
    if "hz" in data:
        marks = [s.split() for s in data["events"] if s.startswith("PHASE ")]
        costs = phase_costs(marks, data["shell"], float(start), float(end))
        [mount] = [s.split() for s in data["events"] if s.startswith("MAP ")]
        assert float(end) <= float(mount[1]) < float(mount[2])
        print("phases_ms", *(f"{name}={ms:.2f}" for name, ms in costs.items()),
              "first_map_ms %.2f" % (float(mount[2]) - float(mount[1])))
    samples = data["samples"]

    def memory(row):
        return sum(p[1] for p in row.values()) / 1024

    peak = [(t, row) for t, row in samples if float(start) <= t <= float(end)]
    assert peak and events[1][0] == "REFRESH" and 0 < elapsed < float(start) - data["start"]
    if "hz" in data:
        gaps = [b[0] - a[0] for a, b in zip(samples, samples[1:])]
        print("max_sample_gap_ms %.1f" % max(gaps))
    roles = sorted({p[0] for _, row in peak for p in row.values()})
    helpers = {p[0] for p in max(peak, key=lambda x: memory(x[1]))[1].values() if p[0].startswith("com.apple.WebKit.")}
    expected = {"com.apple.WebKit." + name for name in ("WebContent", "GPU", "Networking")}
    assert helpers == (expected if data["shell"] == "tauri" else set()), roles
    print("refresh_ms %.1f peak_MiB %.1f" % (float(end) - float(start),
                                              max(memory(r) for _, r in peak)), roles)
    for _, cycle, stamp in events[2:-1]:
        idle = [(t, row) for t, row in samples if 30000 <= t - float(stamp) <= 90000]
        t0, first = idle[0]
        t1, last = idle[-1]
        assert t1 - t0 >= 59000 and all(row.keys() == first.keys() for _, row in idle)
        cpu = sum(last[pid][2] - p[2] for pid, p in first.items()) * 1e5 / (t1 - t0)
        print("cycles %s mean_MiB %.1f cpu_pct %.3f" %
              (cycle, statistics.mean(memory(row) for _, row in idle), cpu))


def main(directory):
    if not directory.exists():
        display_rate(capture=False)
        binary = APPS["gpui"]
        if b"ROUTESMITH_BENCH_VIEW" not in binary.read_bytes():
            raise SystemExit("Run bench/build.sh first")
        metadata = environment([binary, ROOT / "Cargo.lock", ROOT / "prototypes/gpui/Cargo.lock"])
        metadata.update(native=True, fixtures={**INPUTS, "touring": TOURING})
        directory.mkdir(parents=True)
        (directory / "build.json").write_text(json.dumps(metadata, indent=2) + "\n")
        with tempfile.TemporaryDirectory() as work:
            for mode in ("launch", "refresh", "resources", "touring"):
                for i in range(10 if mode == "launch" else 1):
                    name = f"{mode}-gpui-{i}"
                    assert digest(binary) == metadata["sha256"][str(binary.relative_to(ROOT))]
                    print(name, flush=True)
                    data = collect(mode, Path(work).resolve())
                    if mode == "launch":
                        data["profile"] = "fresh" if i == 0 else "reused"
                    with gzip.open(directory / (name + ".json.gz"), "wt") as stream:
                        json.dump(data, stream)
                    report(data)
    replay(directory)


def replay(directory):
    metadata = json.loads((directory / "build.json").read_text())
    legacy = "binaries" in metadata
    candidate = metadata.get("native") is True
    if not legacy and metadata["fixtures"] != ({**INPUTS, "touring": TOURING} if candidate else INPUTS):
        raise ValueError("Different resource fixture hashes")
    rates = []
    for shell in (["gpui"] if candidate else APPS):
        for mode in ["launch", "refresh", "resources"] + (["touring"] if candidate else []):
            files = sorted(directory.glob(f"{mode}-{shell}-*.json.gz"))
            if len(files) != (10 if mode == "launch" else 1):
                raise ValueError(f"Incomplete or duplicate {shell} {mode} trials")
            print(shell, mode)
            results = []
            for i, f in enumerate(files):
                data = json.loads(gzip.decompress(f.read_bytes()))
                if (data["shell"], data["mode"]) != (shell, mode):
                    raise ValueError(f"Unexpected shell or workload in {f.name}")
                if mode == "launch" and not legacy:
                    assert data["profile"] == ("fresh" if i == 0 else "reused")
                rates.append(data.get("hz"))
                results.append(report(data))
            if mode == "launch":
                print("median_ms %.1f" % statistics.median(results))
                if not legacy:
                    print("fresh_profile_ms %.1f reused_profile_median_ms %.1f" %
                          (results[0], statistics.median(results[1:])))
    # Older archives predate per-process display readings. Keep them replayable.
    if all(hz is None for hz in rates) and legacy:
        print("UNVERIFIED: Missing per-run refresh rates. Descriptive resource measurements only.")
        return None
    rate = matched_rate(rates)
    print(f"{rate:g} Hz across all {len(rates)} resource and launch runs")
    return rate


if __name__ == "__main__":
    try:
        main(Path(sys.argv[1]))
    except (ValueError, KeyError, OSError) as exc:
        sys.exit(f"UNVERIFIED: {exc}")
