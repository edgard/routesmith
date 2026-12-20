"""macOS P1 diagnostics for the optimized window-check binary."""
import os
from pathlib import Path
import statistics
import subprocess
import sys
import time

BINARY = Path(__file__).parent / "target/release/routesmith-native-preview"
CASES = {"standard": 9, "overview": 10000, "mixed": 10000, "long": 1}


def idle(pid):
    samples = []
    start = time.monotonic()
    for second in range(30, 91):
        time.sleep(max(0, start + second - time.monotonic()))
        cpu, rss = subprocess.check_output(
            ["/bin/ps", "-p", str(pid), "-o", "time=,rss="], text=True
        ).split()
        minutes, seconds = cpu.split(":")
        samples.append((time.monotonic() - start, 60 * int(minutes) + float(seconds), int(rss)))
        print("IDLE elapsed_s=%.3f cpu_s=%.2f rss_kib=%d" % samples[-1], flush=True)
    duration = samples[-1][0] - samples[0][0]
    share = 100 * (samples[-1][1] - samples[0][1]) / duration
    mean = statistics.mean(row[2] for row in samples[1:]) / 1024
    print(f"IDLE_MEAN core_pct={share:.3f} rss_mib={mean:.2f}", flush=True)


def measure(case):
    env = dict(os.environ, ROUTESMITH_PREVIEW_FIXTURE=case)
    args = [BINARY, "--probe"]
    if case == "standard":
        args.append("--idle")
    started = time.monotonic()
    with subprocess.Popen(args, env=env, stdout=subprocess.PIPE, text=True) as app:
        ready = False
        peak = False
        for line in app.stdout:
            print(line, end="", flush=True)
            if line.startswith("READY "):
                elapsed = 1000 * (time.monotonic() - started)
                if line.split()[1] != f"count={CASES[case]}":
                    raise RuntimeError("Unexpected Library size")
                ready = True
                print(f"OPEN fixture={case} draw_and_focus_ms={elapsed:.2f}", flush=True)
                if case == "standard":
                    idle(app.pid)
            if line.startswith("ROWS "):
                peak = True
        if app.wait() or not (ready and peak):
            raise RuntimeError(f"Incomplete {case} run")


if __name__ == "__main__":
    if sys.platform != "darwin" or len(sys.argv) != 2 or sys.argv[1] not in CASES:
        raise SystemExit("On macOS use measure.py standard|overview|mixed|long")
    measure(sys.argv[1])
