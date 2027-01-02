# Native desktop qualification on macOS

Run from the repository root on an Apple silicon Mac with window capture
permission. Use a fresh output directory and keep rejected trials separate.

- Keep Preview in front at 1440 × 940 logical pixels. Losing focus can throttle
  frames or change resident memory.
- Use one display mode for all 34 trials. Preflight records the refresh rate and
  scale (1× or 2×). The app and recorder must agree on scale. Restart the suite
  if either setting changes.

~~~sh
set -e
b=crates/desktop/bench
mkdir -p target
out=$(mktemp -d "$PWD/target/native-qualification.XXXXXXXX")
sh "$b/build.sh"
python3 -B "$b/test_report.py"
python3 -uB "$b/run.py" --phase p2 "$out/p2"
python3 -uB "$b/run.py" --phase p3 "$out/p3"
python3 -uB "$b/resources.py" "$out/resources"
python3 -B "$b/report.py" "$out/p2" --matched "$out/p3" "$out/resources"
~~~

The report command replays the traces without opening a window. Run `python3 -B "$b/qualification.py" "$out"` to check the native limits and combine them with the evidence ratings in assessment.json when present. Bind an assessment to its candidate by recording the mapping returned by `qualification.evidence(Path(out))` under `sha256`. Replay checks the raw interaction and resource traces, build records and test logs against that assessment. The release check also compares the installed check revision and lockfile to the timing runs. To replay the release evidence, set `out=crates/desktop/measurements/migration` before running the report and qualification commands.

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
