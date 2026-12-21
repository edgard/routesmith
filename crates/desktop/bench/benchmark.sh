#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
b=crates/desktop/bench
sh "$b/build.sh"
out=$(mktemp -d "$PWD/target/benchmark.XXXXXX")
echo "Native measurements in $out"
target/capture --preflight
python3 -uB "$b/run.py" --phase p2 "$out/p2"
python3 -uB "$b/run.py" --phase p3 "$out/p3"
python3 -uB "$b/resources.py" "$out/resources"
python3 -B "$b/report.py" "$out/p2" --matched "$out/p3" "$out/resources" > "$out/replay.txt"
python3 -B "$b/qualification.py" "$out"
