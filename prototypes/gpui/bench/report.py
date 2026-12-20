"""Evaluate preserved traces without launching either application."""

import argparse
from collections import defaultdict
from functools import lru_cache
import gzip
import hashlib
import itertools
import json
import math
from pathlib import Path
import statistics
import sys

import resources
from run import APPS, ROOT, fixtures, matched_rate, workloads

# Independent fixture expectations, tenths of a km and meters. See
# crates/application/tests/fixtures.rs for the underlying service/hash check.
TOTALS = [
    (417600, 466163),
    (417634, 467002),
    (416969, 466084),
    (417420, 466605),
    (417344, 466784),
    (417583, 466974),
    (417295, 466462),
    (417460, 466844),
    (417155, 466911),
    (417196, 466387),
    (4173656, 4666216),
]
AREAS = {
    "overview": (
        4693, 1955317, 2189185,
        "0ddd8337c3cce2f716395609a317658213ae5fbbff1c9e7ffd2a17b7932b479b",
    ),
    "mixed": (
        4695, 1956124, 2190317,
        "16105439029502027c85833ef91ccd9e76b540d9be93424510eedd0924eee45d",
    ),
}


def compact_hash(values):
    return hashlib.sha256(json.dumps(values, separators=(",", ":")).encode()).hexdigest()


ALL_ROUTES = (10000, *TOTALS[-1], compact_hash([str(i) for i in range(100000, 110000)]))


@lru_cache(maxsize=1)
def cursor_targets():
    # Derive the expected lookup from the quantized fixture, independently of
    # either UI's projection and distance implementation. Include warm-ups.
    indices = [25000, 49999] + [j * 49999 // 29 for j in range(30)]
    targets = set(indices)
    points = {}
    km = 0.0
    for i in range(50000):
        t = i / 49999 * math.tau
        lat = round(50.05 + 0.05 * math.cos(t) + 0.01 * math.sin(3 * t), 7)
        lon = round(19.92 + 0.1 * math.sin(t) + 0.02 * math.cos(4 * t), 7)
        if i:
            h = math.sin(math.radians(lat - prev_lat) / 2) ** 2 + (
                math.cos(math.radians(lat)) * math.cos(math.radians(prev_lat))
                * math.sin(math.radians(lon - prev_lon) / 2) ** 2
            )
            km += 2 * 6371.0088 * math.asin(math.sqrt(h))
        prev_lat, prev_lon = lat, lon
        if i in targets:
            ele = round(150 + 80 * math.sin(5 * t) + 15 * math.cos(9 * t), 3)
            points[i] = (lat, lon, ele, km)
    require(
        compact_hash([[i, *points[i][:3]] for i in indices[2:]])
        == "caf0ac86244d64bf657ae3b8e983c4fafb6402451038dfadd2d970c7c14d3886",
        "Different cursor sample oracle",
    )
    samples = []
    for i in indices:
        lat, lon, ele, km = points[i]
        samples.append((i, round(km * 1e6), round(ele * 1e3), round(lat * 1e7), round(lon * 1e7)))
    return samples


def expected(seq):
    # First pair warms the view. Remaining 15 pairs start again at Route 0.
    digit = max(0, seq - 3) // 2 % 10 if seq % 2 else 10
    first = 100000 if digit == 10 else 100000 + 1000 * digit
    return (first, 10000 if digit == 10 else 1000, *TOTALS[digit])


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def p95(values):
    require(values and all(math.isfinite(x) and x > 0 for x in values), "Invalid timing")
    return sorted(values)[math.ceil(len(values) * 0.95) - 1]


def analyze(lines, view, fixture="overview", *, legacy_grid=False):
    groups = defaultdict(list)
    for line in lines:
        tag, *fields = line.split()
        require(tag != "ERROR", line)
        groups[tag].append(fields)
    require(groups["READY"] == [["1440", "940", "2"]], "Wrong client size or scale")
    require(len(groups["DISPLAY"]) == 1, "Missing capture metadata")
    hz, scale = map(float, groups["DISPLAY"][0])
    require(math.isfinite(hz) and hz > 0 and scale == 2, "Unverified display")
    require(len(groups["DONE"]) == 1, "Incomplete workload")
    peak = int(groups["DONE"][0][0])
    require(peak > 0, "Missing live counts")
    changes = presented_frames(groups)
    result = dict(hz=hz, peak=peak)
    if view == "cursor":
        require(fixture == "long" and peak == 1, "Expected one long route")
        require(not groups["SCROLL"] and not groups["STEP"], "Unexpected cursor scroll")
        actions = validate_actions(groups, changes, view, fixture, math.inf)
        require(not changes, "Unexpected cursor presentation")
        return {**result, **actions}

    require(
        groups["EDGE"]
        == [["100000", "1", "10000"], ["109999", "10000", "10000"], ["100000", "1", "10000"]],
        "Incorrect first, last or return position",
    )
    require(len(groups["SCROLL"]) == 1, "Missing continuous scroll")
    begin, end, samples = map(float, groups["SCROLL"][0])
    require(10000 <= end - begin < 11000, "Incomplete scroll path")
    result.update(validate_actions(groups, changes, view, fixture, begin))
    moves, skipped = scroll_positions(groups, changes, begin, end, samples, view, legacy_grid)
    intervals = [b[0] - a[0] for a, b in zip(moves, moves[1:])]
    result.update(
        scroll_ms=p95(intervals),
        scroll_max_ms=max(intervals),
        positions=len(moves),
        unobserved=skipped,
    )
    return result


def presented_frames(groups):
    stamps = [(float(t), int(code)) for t, code in groups["FRAME"]]
    require(all(b[0] > a[0] for a, b in zip(stamps, stamps[1:])), "Non-monotonic presentation")
    # Repeat frames retain the last visible result. Measure through them to
    # the next actual move so a stalled viewport never looks like fast scrolling.
    return [next(g) for _, g in itertools.groupby(stamps, key=lambda x: x[1])]


def validate_actions(groups, changes, view, fixture, end):
    """Check all generations, consuming their markers before the continuous scroll."""
    tag = {"map": "AREA", "cursor": "CURSOR"}.get(view, "FILTER")
    require(len(groups[tag]) == 32, "Expected two warm-ups and 30 measured actions")
    require(len(groups["PREVIEW"]) == (16 if view == "map" else 0), "Wrong preview count")
    inputs = []
    for seq, fields in enumerate(groups[tag], 1):
        generation, dispatch, checked, *observed = fields
        require(int(generation) == seq, f"Wrong action sequence at {seq}")
        if view == "map":
            if seq % 2:
                number, sent, ready = groups["PREVIEW"][seq // 2]
                require(int(number) == seq, "Wrong preview sequence")
                inputs.append((50 + seq, float(sent), float(ready)))
            count, tenths, ascent, digest = observed
            require(
                (int(count), int(tenths), int(ascent), digest)
                == (AREAS[fixture] if seq % 2 else ALL_ROUTES),
                f"Stale area IDs, count or totals for action {seq}",
            )
        elif view == "cursor":
            require(
                tuple(map(int, observed)) == cursor_targets()[seq - 1],
                f"Stale cursor index, distance, elevation or position at {seq}",
            )
        else:
            require(
                tuple(map(int, observed)) == expected(seq),
                f"Stale IDs, count or totals for action {seq}",
            )
        inputs.append((seq, float(dispatch), float(checked)))

    count = len(inputs) + 1
    require(
        [code for _, code in changes[:count]] == [0] + [code for code, _, _ in inputs],
        f"Stale, missing, repeated or reordered {tag.lower()} frame",
    )
    require(changes[0][0] <= inputs[0][1], "Late initialization frame")
    delays, previews = [], []
    for i, (code, dispatch, checked) in enumerate(inputs):
        next_input = inputs[i + 1][1] if i + 1 < len(inputs) else end
        presented = changes[i + 1][0]
        require(dispatch <= checked <= presented < next_input, f"Presented outside action {code}")
        if code > 51:  # Marker 51 is the warm-up preview.
            previews.append(presented - dispatch)
        elif 2 < code <= 32:
            delays.append(presented - dispatch)
    del changes[:count]
    result = {tag.lower() + "_ms": p95(delays)}
    if previews:
        result["preview_ms"] = p95(previews)
    return result


def scroll_positions(groups, changes, begin, end, samples, view, legacy_grid):
    steps = [(float(t), int(index)) for t, index in groups["STEP"]]
    require(
        len(steps) == samples
        and steps
        and begin <= steps[0][0] <= begin + 5
        and steps[-1][0] == end,
        "Missing scroll inputs",
    )
    require(all(a[0] < b[0] for a, b in zip(steps, steps[1:])), "Reordered scroll inputs")
    # Grid starts at 252 and ends at 856. Each 190 px card has a 14 px gutter.
    # Older recordings used 236 px cards and a 576 px scroll viewport.
    # A leading gap in Grid makes the next card the first visible result.
    columns, stride, gap, height, bottom = {
        "grid": (3, 250, 14, 576, 9993) if legacy_grid else (3, 204, 14, 604, 9993),
        "list": (1, 64, 0, 576, 9991),
        "map": (1, 96, 0, 288, 9997),
    }[view]
    extent = math.ceil(10000 / columns) * stride - height
    turned = False
    for time, index in steps:
        elapsed = time - begin
        fraction = max(0, 1 - abs(1 - elapsed / 5000))
        if not turned and elapsed >= 5000:
            fraction, turned = 1, True
        offset = round(fraction * extent) + gap - (index // columns) * stride
        # Permit one pixel for clock rounding and the native f32 scroll offset.
        require(
            index % columns == 0 and -1 <= offset <= stride,
            f"Position {index} outside the linear path at {elapsed} ms",
        )
    moves = [(t, code - 100) for t, code in changes]
    for series in (steps, moves):
        path = [index for _, index in series]
        require(
            path and path[0] == path[-1] == 0 and max(path) == bottom, "Missing scroll endpoint"
        )
        peak_index = path.index(bottom)
        require(
            path[:peak_index] == sorted(path[:peak_index])
            and path[peak_index:] == sorted(path[peak_index:], reverse=True),
            "Reordered or stale scroll position",
        )
    # Unpresented input steps stay in the trace and the interval to the
    # next observed position includes the entire gap. No interpolated frames.
    requested = [next(g) for _, g in itertools.groupby(steps, key=lambda x: x[1])]
    cursor = 0
    for t, index in moves:
        while cursor < len(requested) and requested[cursor][1] != index:
            cursor += 1
        require(cursor < len(requested) and requested[cursor][0] <= t, "Undispatched scroll frame")
        cursor += 1
    require(moves[0][0] >= begin and moves[-1][0] < end + 300, "Scroll timing outside the run")
    return moves, len(requested) - len(moves)


# Only the three archived preview builds use the previous grid. Select one
# layout before reading positions so an invalid trial cannot retry another.
LEGACY_GRID_BUILDS = {
    "d8e9b4d91109e2f61a10fd8fa2a84001c97e66c2a99953f571da31881a258753",
    "5f1be1366c80c9270ff163e77215d99238bc9cbbaa6811282d1feba9f5aa6e3b",
    "daee02ffed7954e0db2b0bd13fcdcc9247376e46bbf5bfcba99b6abb51ef7755",
}


def analyze_trial(directory, key, view, fixture):
    legacy = False
    if view == "grid":
        meta = json.loads((directory / "environment.json").read_text())
        binary = str(APPS["gpui"].relative_to(ROOT))
        legacy = meta["sha256"][binary] in LEGACY_GRID_BUILDS
    lines = gzip.decompress((directory / (key + ".txt.gz")).read_bytes()).decode().splitlines()
    return analyze(lines, view, fixture, legacy_grid=legacy)


def report(directory):
    meta = json.loads((directory / "environment.json").read_text())
    phase = meta.get("phase", "p2")
    require(meta["fixtures"] == fixtures(phase), "Different fixture hashes")
    by_case = defaultdict(list)
    failures = []
    ordered = []
    for _, fixture, view, app, key in workloads(phase, native=meta.get("native") is True):
        ordered.append(key)
        try:
            result = analyze_trial(directory, key, view, fixture)
        except (ValueError, IndexError, OSError) as exc:
            print(key, "INVALID", exc)
            failures.append(key)
            continue
        print(key, " ".join(f"{k}={round(v, 3)}" for k, v in result.items()))
        by_case[fixture, view, app].append(result)
    require(meta["workloads"] == ordered, "Missing trial or incorrect run order")
    rate = matched_rate(r["hz"] for runs in by_case.values() for r in runs)
    print(f"\n{rate:g} Hz across valid traces, {1000 / rate:.3f} ms per refresh")
    timings = ["filter"] if phase == "p2" else ["area", "preview", "cursor"]
    timings.append("scroll")
    print("fixture view app", *(tag + "_p95_ms" for tag in timings), "peak unobserved")
    for case, results in sorted(by_case.items()):
        if len(results) != 3:
            continue

        def median(metric):
            if metric not in results[0]:
                return "-"
            return f"{statistics.median(r[metric] for r in results):.3f}"

        print(
            *case,
            *(median(tag + "_ms") for tag in timings),
            max(r["peak"] for r in results),
            sum(r["unobserved"] for r in results) if "unobserved" in results[0] else "-",
        )
        fixture, view, app = case
        if phase == "p2" and app == "tauri":
            native = by_case.get((fixture, view, "gpui"), [])
            if len(native) == 3:
                delta = statistics.median(r["filter_ms"] for r in native) - statistics.median(
                    r["filter_ms"] for r in results
                )
                goal = "met" if delta <= 1000 / rate else "missed"
                print(f"{fixture} {view} GPUI minus Tauri {delta:+.3f} ms, one-refresh goal {goal}")
    if failures:
        sys.exit(f"Invalid trials retained: {failures}")
    return rate


def integrated(filters, maps, usage):
    rates = [report(filters), report(maps), resources.replay(usage)]
    builds = [json.loads((path / "environment.json").read_text()) for path in (filters, maps)]
    require([m.get("phase", "p2") for m in builds] == ["p2", "p3"], "Expected P2 then P3")
    builds.append(json.loads((usage / "build.json").read_text()))
    native = builds[-1].get("native") is True
    if native:
        require(all(m.get("native") is True for m in builds), "Mixed protocols")
        for dep in ["Cargo.lock", "prototypes/gpui/Cargo.lock"]:
            require(len({m["sha256"][dep] for m in builds}) == 1, "Different lockfiles")
        recorder = "prototypes/gpui/target/capture"
        require(builds[0]["sha256"][recorder] == builds[1]["sha256"][recorder], "Different capture binaries")
        require(len({m["base"] for m in builds}) == 1, "Different candidate source revisions")
    for shell in (["gpui"] if native else APPS):
        binary = APPS[shell]
        key = str(binary.relative_to(ROOT))
        hashes = [m["sha256"][key] if "sha256" in m else m["binaries"][shell] for m in builds]
        require(len(set(hashes)) == 1, f"Different {shell} builds across suites")
    print(f"Same binaries and {matched_rate(rates):g} Hz across all three suites")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--matched", nargs=2, type=Path, metavar=("P3", "RESOURCES"),
                        help="Check P2, P3 and resource captures as one comparison")
    args = parser.parse_args()
    try:
        if args.matched:
            integrated(args.directory, *args.matched)
        else:
            report(args.directory)
    except (ValueError, KeyError, OSError) as exc:
        sys.exit(f"UNVERIFIED: {exc}")
