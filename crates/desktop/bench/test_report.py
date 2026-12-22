"""Regression tests for the scorer. These do not launch a GUI or use release results."""

from contextlib import redirect_stdout
import gzip
from io import StringIO
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import resources
from report import ALL_ROUTES, AREAS, analyze, cursor_targets, expected, integrated, p95, report
from run import APPS, ROOT, check_dependencies, fixtures, matched_rate, run, workloads
from qualification import EVIDENCE, assessment_for, decision, evidence, verify_release


class NativeQualificationTests(unittest.TestCase):
    def test_production_packages_refuse_preview_features(self):
        with patch("run.command", return_value="routesmith-application [synthetic]"):
            with self.assertRaisesRegex(ValueError, "synthetic"):
                check_dependencies()

    def test_release_refuses_stale_or_unqualified_source(self):
        with tempfile.TemporaryDirectory() as work, patch("qualification.source_hashes", return_value={"app": "new"}):
            root = Path(work)
            (root / "checks.json").write_text(json.dumps({"source_sha256": {"app": "old"}}))
            with self.assertRaisesRegex(ValueError, "Missing assessment"):
                verify_release(root, {})
            with self.assertRaisesRegex(ValueError, "source changed"):
                verify_release(root, {"eligible": True})

    def test_assessment_is_bound_to_the_run_and_installed_checks(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            (root / "resources").mkdir()
            for name in EVIDENCE:
                (root / name).write_text(name)
            (root / "assessment.json").write_text(json.dumps({"sha256": evidence(root)}))
            self.assertEqual(assessment_for(root)["sha256"], evidence(root))
            trace = root / "resources/touring-gpui-0.json.gz"
            trace.write_bytes(b"added after scoring")
            with self.assertRaisesRegex(ValueError, "does not match"):
                assessment_for(root)
            trace.unlink()
            (root / "resources/build.json").write_text("another candidate")
            with self.assertRaises(ValueError):
                assessment_for(root)
            (root / "installation.txt").unlink()
            with self.assertRaises(FileNotFoundError):
                assessment_for(root)

    def test_require_complete_evidence_and_score(self):
        ratings = dict(responsiveness=4, memory=4, architecture=4, native_experience=4)
        checks = dict(capabilities=True, installed=True, credentials=True, recovery=True, runtime=True)
        self.assertEqual(decision(ratings, checks), {"score": 80, "eligible": True})
        self.assertFalse(decision(dict(ratings, memory=3), checks)["eligible"])
        for gate in checks:
            for status in (None, False, "unverified"):
                self.assertFalse(decision(ratings, {**checks, gate: status})["eligible"])
            self.assertFalse(decision(ratings, {k: v for k, v in checks.items() if k != gate})["eligible"])
        self.assertEqual(decision(dict(ratings, responsiveness=5, memory=5), checks)["score"], 92)
        with self.assertRaises(ValueError):
            decision(dict(ratings, build=5), checks)


def sample(view="list", fixture="overview", *, grid=(204, 604)):
    lines = [
        "READY 1440 940 2",
        "DISPLAY 144 2",
        "EDGE 100000 1 10000",
        "EDGE 109999 10000 10000",
        "EDGE 100000 1 10000",
        "FRAME 0 0",
    ]
    for seq in range(1, 33):
        start = seq * 200
        if view == "map":
            if seq % 2:
                lines.append(f"PREVIEW {seq} {start - 100} {start - 99}")
                lines.append(f"FRAME {start - 100 + seq} {50 + seq}")
            count, tenths, ascent, digest = AREAS[fixture] if seq % 2 else ALL_ROUTES
            lines.append(f"AREA {seq} {start} {start + 1} {count} {tenths} {ascent} {digest}")
        else:
            first, count, tenths, ascent = expected(seq)
            lines.append(f"FILTER {seq} {start} {start + 1} {first} {count} {tenths} {ascent}")
        # Slow warm-ups must never enter the 30 measured samples.
        latency = 90 if seq <= 2 else seq - 2
        lines.append(f"FRAME {start + latency} {seq}")
    lines.append("SCROLL 7000 17000 1001")
    for step in range(1001):
        stride, height = (96, 288) if view == "map" else (64, 576)
        index = round((500 - abs(step - 500)) * (10000 * stride - height) / 500) // stride
        if view == "grid":
            stride, height = grid
            offset = round((500 - abs(step - 500)) * (3334 * stride - height) / 500)
            index = 3 * ((offset + 14) // stride)
        time = 7000 + step * 10
        lines.extend([f"STEP {time} {index}", f"FRAME {time + 4} {100 + index}"])
    return lines + ["DONE 22"]


def cursor_sample():
    lines = ["READY 1440 940 2", "DISPLAY 144 2", "FRAME 0 0"]
    for seq, target in enumerate(cursor_targets(), 1):
        start = seq * 200
        fields = " ".join(map(str, target))
        lines.append(f"CURSOR {seq} {start} {start + 1} {fields}")
        lines.append(f"FRAME {start + 10} {seq}")
    return lines + ["DONE 1"]


class DisplayTests(unittest.TestCase):
    def test_locked_session_blocks_launch_and_keeps_output_path_free(self):
        error = subprocess.CalledProcessError(1, "capture", output="Mac session locked")
        with tempfile.TemporaryDirectory() as tmp, patch("run.command", side_effect=error):
            output = Path(tmp) / "new"
            for check in (lambda: run(output, "p2"), lambda: resources.main(output)):
                with self.assertRaisesRegex(SystemExit, "UNVERIFIED.*locked"):
                    check()
                self.assertFalse(output.exists())

    def test_invalid_or_mismatched_refresh_is_unverified(self):
        for rates in ([], [None], [0], [-1], [float("inf")], [float("nan")], [60, 144]):
            with self.subTest(rates=rates), self.assertRaises(ValueError):
                matched_rate(rates)
        for display in ("DISPLAY 0 2", "DISPLAY nan 2", "DISPLAY 144 1"):
            lines = sample()
            lines[1] = display
            with self.assertRaisesRegex(ValueError, "Unverified display"):
                analyze(lines, "list")

    def test_standard_scale_requires_matching_window_and_recorder(self):
        lines = sample()
        lines[:2] = ["READY 1440 940 1", "DISPLAY 60 1"]
        self.assertEqual(analyze(lines, "list")["scale"], 1)
        for ready in ("READY 1440 940 2", "READY 1440 800 1"):
            lines[0] = ready
            with self.assertRaisesRegex(ValueError, "Unverified display"):
                analyze(lines, "list")

    def test_native_report_uses_recorded_rate(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            keys = [key for *_, key in workloads("p2")]
            (path / "environment.json").write_text(json.dumps(
                {"fixtures": fixtures("p2"), "workloads": keys, "scale": 2}))
            for rate in [59.94, 60, 144]:
                output = StringIO()
                rows = [{"hz": rate, "scale": 2, "filter_ms": 18,
                         "peak": 20} for key in keys]
                with patch("report.analyze_trial", side_effect=rows), redirect_stdout(output):
                    report(path)
                self.assertIn(f"{rate:g} Hz", output.getvalue())
                self.assertNotIn("provisional", output.getvalue())
            rows[-1]["hz"] = 120
            with patch("report.analyze_trial", side_effect=rows), redirect_stdout(output):
                with self.assertRaisesRegex(ValueError, "Refresh rate changed"):
                    report(path)

    def test_combined_report_requires_the_same_builds_and_rate(self):
        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(StringIO()):
            paths = [Path(tmp) / phase for phase in ("p2", "p3", "resources")]
            hashes = {str(binary.relative_to(ROOT)): shell for shell, binary in APPS.items()}
            hashes.update({"Cargo.lock": "lock", "target/capture": "capture"})
            for path in paths:
                path.mkdir()
                name = "build.json" if path.name == "resources" else "environment.json"
                (path / name).write_text(json.dumps({"phase": path.name, "scale": 2, "native": True, "base": "same", "sha256": hashes}))
            with patch("report.report", return_value=144), patch("resources.replay") as replay:
                replay.return_value = 144
                integrated(*paths)
                for rate in (None, 120):
                    replay.return_value = rate
                    with self.assertRaisesRegex(ValueError, "refresh rate|Refresh rate"):
                        integrated(*paths)
                replay.return_value = 144
                (paths[-1] / "build.json").write_text(json.dumps({"native": True, "base": "same", "scale": 1, "sha256": hashes}))
                with self.assertRaisesRegex(ValueError, "Different display scales"):
                    integrated(*paths)
                hashes[str(APPS["gpui"].relative_to(ROOT))] = "changed"
                (paths[-1] / "build.json").write_text(json.dumps({"native": True, "base": "same", "sha256": hashes}))
                with self.assertRaisesRegex(ValueError, "Different gpui builds"):
                    integrated(*paths)


class ResourceTests(unittest.TestCase):
    def test_launch_uses_interactive_time_after_scale_check(self):
        data = {"mode": "launch", "start": 10, "events": ["SCALE 1", "INTERACTIVE 210", "DONE 1"]}
        self.assertEqual(resources.report(data), 200)

    def test_loss_of_focus_invalidates_a_completed_stress_run(self):
        with self.assertRaisesRegex(ValueError, "lost focus"):
            resources.report({"events": ["INTERACTIVE 10", "ERROR Benchmark preview lost focus", "DONE 1"]})


    def test_only_ordered_refresh_phases_count(self):
        events = [("PHASE", name, t) for t, name in enumerate(
            ["snapshot", "service", "snapshot", "index", "geometry", "handoff"])]
        costs = resources.phase_costs(events, "gpui", 0.5, 6)
        self.assertEqual(costs, dict(service=0.5, snapshot=1, index=1, geometry=1, handoff=1, ready=1))
        for invalid in [events[:-1], events + events[1:], events[:3] + events[:2:-1]]:
            with self.assertRaises(ValueError):
                resources.phase_costs(invalid, "gpui", 0.5, 6)

    def test_all_resource_trials_need_the_same_rate(self):
        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(StringIO()), patch(
                "resources.report", return_value=100):
            root = Path(tmp)
            (root / "build.json").write_text(json.dumps({"native": True, "scale": 2, "fixtures": {**resources.INPUTS, "touring": resources.TOURING}}))
            for shell in APPS:
                for mode in ("launch", "refresh", "resources", "touring"):
                    for i in range(10 if mode == "launch" else 1):
                        data = {"shell": shell, "mode": mode, "hz": 144, "scale": 2, "events": ["SCALE 2"]}
                        if mode == "launch":
                            data["profile"] = "fresh" if i == 0 else "reused"
                        path = root / f"{mode}-{shell}-{i}.json.gz"
                        path.write_bytes(gzip.compress(json.dumps(data).encode()))
            self.assertEqual(resources.replay(root), 144)
            data["events"] = ["SCALE 2", "SCALE 1"]
            path.write_bytes(gzip.compress(json.dumps(data).encode()))
            with self.assertRaisesRegex(ValueError, "resource display scale"):
                resources.replay(root)
            data["events"] = ["SCALE 2"]
            for rate in (None, 120):
                data["hz"] = rate
                path.write_bytes(gzip.compress(json.dumps(data).encode()))
                with self.assertRaises(ValueError):
                    resources.replay(root)

    def test_only_new_helpers_for_the_test_process_are_counted(self):
        listing = """10 1 400 1:02.30 /tmp/Routesmith Preview
11 10 100 0:01.00 child
12 1 200 0:02.00 com.apple.WebKit.GPU
13 1 300 0:03.00 com.apple.WebKit.Networking
14 1 500 0:04.00 com.apple.WebKit.WebContent"""
        with patch.object(resources, "command", return_value=listing):
            rows = resources.sample(10, 7, {12}, {13: 7, 14: 8}.get)
        self.assertEqual(set(rows), {10, 11, 13})
        self.assertEqual(rows[10], ["Routesmith Preview", 400, 62.3])


class PresentationTests(unittest.TestCase):
    def test_grid_matches_only_the_recorded_layout(self):
        for legacy, grid in [(False, (204, 604)), (True, (250, 576))]:
            lines = sample("grid", grid=grid)
            self.assertEqual(analyze(lines, "grid", legacy_grid=legacy)["unobserved"], 0)
            with self.assertRaisesRegex(ValueError, "outside the linear path"):
                analyze(lines, "grid", legacy_grid=not legacy)

    def test_exact_p95_and_repeatability(self):
        result = analyze(sample(), "list")
        self.assertEqual(result, analyze(sample(), "list"))
        self.assertEqual(result["filter_ms"], 29)
        self.assertEqual(result["scroll_ms"], 10)
        self.assertEqual(result["unobserved"], 0)
        self.assertEqual(p95(list(reversed(range(1, 31)))), 29)

    def test_wrong_membership_even_with_right_count_and_totals(self):
        lines = sample()
        stale = next(s for s in lines if s.startswith("FILTER 5 "))
        lines[lines.index(stale)] = stale.replace("101000", "100000")
        with self.assertRaisesRegex(ValueError, "Stale IDs"):
            analyze(lines, "list")

    def test_stale_repeated_and_early_presentations(self):
        for frame in ["FRAME 601 1", "FRAME 601 2", "FRAME 599 3"]:
            lines = sample()
            lines[lines.index("FRAME 601 3")] = frame
            with self.subTest(frame=frame), self.assertRaises(ValueError):
                analyze(lines, "list")

    def test_missing_result_or_failed_id_check_cannot_be_scored(self):
        for record in ["FRAME 601 3", "FRAME 12004 10091", "DONE 22"]:
            lines = sample()
            lines.remove(record)
            with self.subTest(record=record), self.assertRaises(ValueError):
                analyze(lines, "list")
        with self.assertRaisesRegex(ValueError, "Stale ordered result"):
            analyze(sample() + ["ERROR Stale ordered result at 3"], "list")

    def test_dispatched_and_displayed_shortcut_fails_the_path_check(self):
        lines = sample()
        lines[lines.index("STEP 7010 19")] = "STEP 7010 1"
        lines[lines.index("FRAME 7014 119")] = "FRAME 7014 101"
        with self.assertRaisesRegex(ValueError, "linear path"):
            analyze(lines, "list")

    def test_missing_scroll_step_is_reported_and_lengthens_the_interval(self):
        lines = sample()
        lines.remove("FRAME 7014 119")
        result = analyze(lines, "list")
        self.assertEqual(result["unobserved"], 1)
        self.assertEqual(result["scroll_max_ms"], 20)

    def test_map_area_and_preview_are_separate_and_require_correct_fixture(self):
        for fixture in AREAS:
            result = analyze(sample("map", fixture), "map", fixture)
            self.assertEqual(result["area_ms"], 29)
            self.assertEqual(result["preview_ms"], 31)
            self.assertEqual(result["scroll_ms"], 10)
        with self.assertRaisesRegex(ValueError, "Stale area"):
            analyze(sample("map", "mixed"), "map", "overview")

    def test_map_membership_and_stale_preview(self):
        lines = sample("map")
        stale = next(s for s in lines if s.startswith("AREA 5 "))
        lines[lines.index(stale)] = stale[:-1] + "0"
        with self.assertRaisesRegex(ValueError, "Stale area"):
            analyze(lines, "map")
        for bad in ["FRAME 503 51", "FRAME 499 53", "FRAME 600 53"]:
            lines = sample("map")
            lines[lines.index("FRAME 503 53")] = bad
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                analyze(lines, "map")

    def test_cursor_checks_distance_elevation_and_coordinates_for_same_sample(self):
        self.assertEqual(cursor_targets()[9][:3], (12068, 10590919, 234111))
        self.assertEqual(cursor_targets()[-1][:3], (49999, 45612294, 165000))
        result = analyze(cursor_sample(), "cursor", "long")
        self.assertEqual(result["cursor_ms"], 10)
        self.assertNotIn("scroll_ms", result)
        for field in range(4, 9):
            lines = cursor_sample()
            stale = next(s for s in lines if s.startswith("CURSOR 10 "))
            parts = stale.split()
            parts[field] = str(int(parts[field]) + 1)
            lines[lines.index(stale)] = " ".join(parts)
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "Stale cursor"):
                analyze(lines, "cursor", "long")

    def test_native_qualification_runs_only_gpui(self):
        for phase, count in [("p2", 12), ("p3", 9)]:
            trials = list(workloads(phase))
            self.assertEqual(len(trials), count)
            self.assertEqual({row[3] for row in trials}, {"gpui"})

if __name__ == "__main__":
    unittest.main()
