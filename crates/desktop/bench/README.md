# Native desktop qualification on macOS

Use the local Apple silicon Mac with an existing graphical session, 1× or 2× display, 1440 × 940 logical client area and existing window capture permission. Keep the preview in front for interaction and memory trials. Losing focus invalidates the run because GPUI throttles background frames and macOS can reclaim resident pages. The preflight records the current rate and scale. The app and recorder must agree on the scale, and all 34 trials must use one display mode. Restart the suite if either value changes. It does not prompt or change settings. Use a new output directory for each run. Retain rejected trials separately.

~~~sh
set -e
b=crates/desktop/bench
out=target/native-qualification
sh "$b/build.sh"
python3 -B "$b/test_report.py"
python3 -uB "$b/run.py" --phase p2 "$out/p2"
python3 -uB "$b/run.py" --phase p3 "$out/p3"
python3 -uB "$b/resources.py" "$out/resources"
python3 -B "$b/report.py" "$out/p2" --matched "$out/p3" "$out/resources"
~~~

The last command replays the traces without starting a GUI. Run `python3 -B "$b/qualification.py" "$out"` to check the native limits and combine them with the evidence ratings in assessment.json when present. Bind an assessment to its candidate by recording the mapping returned by `qualification.evidence(Path(out))` under `sha256`. Replay checks the raw interaction and resource traces, build records and test logs against that assessment. The release check also compares the installed check revision and lockfile to the timing runs. Set out to crates/desktop/measurements/migration to replay the release evidence.

## Launch and resource traces

The optimized GPUI driver uses a disposable provider with the production presentation. The packaged connected executable has a separate launch and recovery check. Measure process creation to the checked nine-route Library with working search focus ten times. The first launch uses a new temporary home and the others reuse the home with fresh synthetic accounts.

The Overview refresh and the Mixed and Touring stress runs each check 10,000 ordered IDs. Phase markers divide service, snapshot, index, geometry, handoff and presentation. Each stress run warms Grid, Map and List, settles for 30 seconds, measures 60 seconds of idle, repeats 100 view cycles and measures another settled minute. The sampler targets a 50 ms interval, sums resident memory across the app and associated processes, and reports the largest gap. Shared pages may be counted more than once. CPU percentages use one core.

## Reading a trace

Each `.txt.gz` file contains line-oriented output, with application events followed by the independent recorder stream. All timestamps are epoch milliseconds. Decompress one using `gzip -cd`.

| Record | Fields and meaning |
| --- | --- |
| READY, DISPLAY | Logical width, height and scale from the app. Refresh rate and scale from the recorder. |
| EDGE | Actual route ID, one-based position and count at first, last and first again. |
| FILTER | Sequence, dispatch time, internal check time, first ID, count, tenths of a kilometer and ascent in meters. |
| PREVIEW | Odd sequence of the following apply, dispatch time and internal check time. |
| AREA | Sequence, dispatch and check times, shown count, tenths of a kilometer, ascent in meters and SHA-256 of compact JSON of ordered string IDs. |
| CURSOR | Sequence, dispatch and check times, zero-based sample index, cumulative distance and elevation in millimeters, latitude and longitude in ten-millionths of a degree. |
| SCROLL, STEP | Sweep start, end and number of updates. Each update gives dispatch time and the first visible zero-based index. |
| FRAME | WindowServer display timestamp and decoded marker. Zero indicates initialization. Codes 1–32 identify filter, area or cursor generations. Codes 51, 53, …, 81 identify previews. Subtract 100 from scroll codes to get the first visible index. |
| DONE, ERROR | Peak live rows or cards on completion, one track for Cursor, or an explicit failure. |

[GPUI](../src/library/benchmark.rs) checks the entire ordered result and totals for each [fixture](../fixtures.md). The window capture identifies the first presented frame for each input. Scoring excludes two warmups, computes the 95th percentile of 30 checked inputs, then uses the median of three trials per workload. Scroll covers the full range in both directions. A missing intermediate position extends the next measured interval. Invalid results, incomplete trials and inconsistent hashes or refresh rates prevent qualification.
