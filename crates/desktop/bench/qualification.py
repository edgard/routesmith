"""Replay a native qualification and report limits independently of release approval."""
import gzip
import json
from pathlib import Path
import statistics
import sys

from report import analyze_trial, integrated, require
from run import PHASES, ROOT, command, digest

WEIGHTS = {"responsiveness": 30, "memory": 30, "architecture": 20, "native_experience": 20}


EVIDENCE = ("checks.json", "layouts.txt", "events.txt", "installation.txt", "resources/build.json")


def evidence(root):
    files = [root / name for name in EVIDENCE]
    for folder in ("p2", "p3", "resources"):
        files.extend(p for p in sorted((root / folder).glob("*")) if p.suffix in (".gz", ".json"))
    return {str(p.relative_to(root)): digest(p) for p in files}


def assessment_for(root):
    assessment = json.loads((root / "assessment.json").read_text())
    require(assessment.get("sha256") == evidence(root), "Assessment does not match the candidate evidence")
    return assessment


def decision(ratings, checks):
    require(ratings.keys() == WEIGHTS.keys(), "Expected four ratings")
    require(all(type(r) is int and 0 <= r <= 5 for r in ratings.values()), "Invalid rating")
    score = sum(WEIGHTS[k] * r for k, r in ratings.items()) // 5
    gates = {"capabilities", "installed", "credentials", "recovery", "runtime"}
    eligible = score >= 80 and checks.keys() == gates and all(v is True for v in checks.values())
    return {"score": score, "eligible": eligible}


def source_hashes():
    paths = command("git", "ls-files", "-co", "--exclude-standard", "--",
                    "crates", "Cargo.toml", "Cargo.lock", ".cargo/config.toml", "Makefile", "LICENSE")
    return {name: digest(ROOT / name) for name in sorted(paths.splitlines())
            if "/measurements/" not in name and not name.endswith(".md") and (ROOT / name).is_file()}


def verify_release(root, result):
    require(result.get("eligible") is True, "Missing assessment or failed mandatory checks")
    checks = json.loads((root / "checks.json").read_text())
    require(checks.get("source_sha256") == source_hashes(), "Native source changed since qualification")
    require("native " + checks["archive_sha256"] in (root / "installation.txt").read_text(),
            "Installed package hash mismatch")
    build = json.loads((root / "resources/build.json").read_text())
    require(build["arch"] == "arm64" and "macOS" in build, "Expected Apple silicon results")
    require(build["base"] == checks["base"] and
            build["sha256"]["Cargo.lock"] == checks["source_sha256"]["Cargo.lock"],
            "Installed checks and measurements come from different builds")


def qualification(root):
    integrated(root / "p2", root / "p3", root / "resources")
    required = {}
    desired = {}
    results = {}

    def limit(name, value, maximum, goal):
        results[name] = round(value, 3)
        required[name] = value <= maximum
        desired[name] = value <= goal

    for phase, workloads in PHASES.items():
        for fixture, view in workloads:
            name = fixture + "-" + view
            runs = [analyze_trial(root / phase, f"{i}-{name}-gpui", view, fixture)
                    for i in range(1, 4)]
            peak = max(r["peak"] for r in runs)
            limit(name + "-live", peak, 79, 49)
            if view == "cursor":
                limit(name + "-ms", statistics.median(r["cursor_ms"] for r in runs), 33, 16.7)
                continue
            limit(name + "-scroll-ms", statistics.median(r["scroll_ms"] for r in runs), 25, 16.7)
            results[name + "-unobserved"] = sum(r["unobserved"] for r in runs)
            metric = "area_ms" if view == "map" else "filter_ms"
            thresholds = ((100, 50) if fixture == "overview" else (200, 100)) if view == "map" else (
                (50, 20) if fixture == "overview" else (100, 50))
            limit(name + "-ms", statistics.median(r[metric] for r in runs), *thresholds)

    def trial(mode, i=0):
        filename = root / "resources" / f"{mode}-gpui-{i}.json.gz"
        return json.loads(gzip.decompress(filename.read_bytes()))

    launches = [trial("launch", i) for i in range(10)]
    limit("launch-ms", statistics.median(float(t["events"][0].split()[1]) - t["start"]
                                         for t in launches), 1500, 750)
    for mode, name in [("refresh", "overview"), ("resources", "mixed"), ("touring", "touring")]:
        data = trial(mode)
        events = [e.split() for e in data["events"]]
        samples = data["samples"]
        [(_, start, end)] = [e for e in events if e[0] == "REFRESH"]
        peak = max((row for t, row in samples if float(start) <= t <= float(end)),
                   key=lambda row: sum(p[1] for p in row.values()))
        results[name + "-refresh-ms"] = round(float(end) - float(start), 2)
        results[name + "-peak-MiB"] = round(sum(p[1] for p in peak.values()) / 1024, 2)
        results[name + "-peak-processes-MiB"] = {pid + " " + p[0]: round(p[1] / 1024, 2)
                                                for pid, p in peak.items()}
        results[name + "-sampling-gap-ms"] = round(max(b[0] - a[0] for a, b in zip(samples, samples[1:])), 2)
        memory = {}
        for _, cycle, stamp in (e for e in events if e[0] == "SETTLE"):
            idle = [(t, row) for t, row in samples if 30000 <= t - float(stamp) <= 90000]
            t0, first = idle[0]
            t1, last = idle[-1]
            cpu = sum(last[pid][2] - p[2] for pid, p in first.items()) * 1e5 / (t1 - t0)
            limit(name + "-" + cycle + "-cpu-percent", cpu, 1, .5)
            memory[cycle] = statistics.mean(sum(p[1] for p in row.values()) / 1024 for _, row in idle)
            results[name + "-" + cycle + "-MiB"] = round(memory[cycle], 2)
        if memory:
            growth = (memory["100"] / memory["0"] - 1) * 100
            results[name + "-growth-percent"] = round(growth, 3)
            desired[name + "-growth-percent"] = growth < 10
    return {"metrics": results, "mandatory_failed": [k for k in required if not required[k]],
            "desired_missed": [k for k in desired if not desired[k]]}


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Qualification requires assertions enabled")
    root = Path(sys.argv[1])
    require(json.loads((root / "resources/build.json").read_text()).get("native") is True,
            "Expected native measurements")
    result = qualification(root)
    if (root / "assessment.json").exists():
        assessment = assessment_for(root)
        checks = assessment["checks"]
        checks["runtime"] = not result["mandatory_failed"]
        result.update(decision(assessment["ratings"], checks))
    if "--release" in sys.argv:
        verify_release(root, result)
    print(json.dumps(result, indent=2))
    if result["mandatory_failed"]:
        raise SystemExit(1)
