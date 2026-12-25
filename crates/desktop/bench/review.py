"""Offline Review: replayable input-to-presentation evidence, not service timing."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import statistics

import run


def trial(lines, mode):
    frames = {}
    inputs = {}
    done = []
    displays = []
    for line in lines:
        fields = line.split()
        if fields[0] == 'ERROR':
            raise ValueError(line)
        if fields[0] == 'FRAME':
            frames.setdefault(int(fields[2]), float(fields[1]))
        if fields[0] == 'INPUT':
            _, kind, code, start = fields
            if int(code) in inputs:
                raise ValueError('Duplicate input')
            inputs[int(code)] = (kind, float(start))
        if fields[0] == 'DISPLAY':
            displays.append((float(fields[1]), float(fields[2])))
        if fields[0] == 'DONE':
            done.append(int(fields[1]))
    if len(done) != 1 or not 0 < done[0] < 80 or displays != [tuple(mode)]:
        raise ValueError(f'Invalid row peak or display: {done}, {displays}')
    results = {'live_rows': done[0]}
    for kind, first in [('open', 1), ('category', 101), ('field', 201),
                        ('ready', 1201), ('detail', 301), ('scroll', 400)]:
        samples = []
        for code in range(first, first + 32):
            if code not in frames or code not in inputs or inputs[code][0] != kind:
                raise ValueError(f'Missing correct {kind} frame {code}')
            start = inputs[code][1]
            if kind == 'scroll' and code > first:
                start = frames[code - 1]
            elapsed = frames[code] - start
            if not math.isfinite(elapsed) or elapsed <= 0:
                raise ValueError(f'Invalid {kind} time {elapsed}')
            samples.append(elapsed)
        measured = sorted(samples[2:])
        results[kind] = {'p95': measured[28], 'worst': measured[-1]}
    return results


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('directory', type=Path)
    args = parser.parse_args()
    args.directory.mkdir(parents=True, exist_ok=False)
    mode = run.display_mode(capture=True)
    binary = run.APPS['gpui']
    digest = hashlib.sha256(binary.read_bytes()).hexdigest()
    report = {'display': mode, 'binary': digest}
    failed = []
    for size in (1000, 10000):
        limits = dict(open=250 if size == 1000 else 500, category=100, field=50,
                      detail=100, ready=500 if size == 1000 else 2000, scroll=25)
        trials = []
        for i in range(3):
            lines = run.collect('gpui', f'review-{size}', 'review')
            (args.directory / f'{size}-{i}.log').write_text('\n'.join(lines) + '\n')
            if run.display_mode(capture=True) != mode or hashlib.sha256(binary.read_bytes()).hexdigest() != digest:
                raise ValueError('Display or binary changed')
            trials.append(trial(lines, mode))
            print(size, i, trials[-1], flush=True)
        medians = {k: statistics.median(t[k]['p95'] for t in trials) for k in limits}
        failed.extend(f'{size}-{k}' for k in limits if medians[k] > limits[k])
        report[str(size)] = {'trials': trials, 'median_p95': medians}
    report['failed'] = failed
    (args.directory / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    if failed:
        raise SystemExit(f'Over budget: {failed}')


if __name__ == '__main__':
    main()
