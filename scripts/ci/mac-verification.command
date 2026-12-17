#!/bin/bash
# Distributed at the root of a portable verification kit. Authenticate the ZIP
# separately before launching this script. The manifest checks extraction.
set -euo pipefail
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
umask 077
cd "$(dirname "$0")"
[[ $(uname -s) == Darwin && $EUID -ne 0 ]]
shasum -a 256 -c SHA256SUMS
scratch=$(cd "${TMPDIR:-/tmp}" && pwd -P)
profile=$(mktemp -d "$scratch/routesmith-layouts.XXXXXXXX")
trap 'rm -rf "$profile"' EXIT
report=$(mktemp "$scratch/Routesmith-verification.XXXXXXXX")
printf 'Verification report saved at %s\n' "$report"
{
  sw_vers
  uname -m
  bash scripts/ci/install-smoke.sh --portable-mac
  mkdir "$profile/tmp"
  env -i "PATH=$PATH" "HOME=$profile" "CFFIXED_USER_HOME=$profile" \
    "TMPDIR=$profile/tmp/" LANG=en_US.UTF-8 ROUTESMITH_NATIVE_ACCEPTANCE=1 \
    HTTP_PROXY=http://127.0.0.1:9 HTTPS_PROXY=http://127.0.0.1:9 \
    bin/CheckLayouts 2>&1 | tee "$profile/results"
  grep -Fxq 'Offline WebView smoke test reached step 9' "$profile/results"
  grep -Fxq 'Offline WebView: 12/12 layout cases passed' "$profile/results"
  for viewport in '1440 x 940' '1280 x 800' '1024 x 720'; do
    for units in metric imperial; do
      for scale in 100 150; do
        expected="Testing WebView $viewport, $units, $scale% text"
        grep -Fxq "$expected" "$profile/results" || { echo "Missing layout report for $expected"; exit 1; }
      done
    done
  done
  echo 'Automated checks passed. Complete the VoiceOver walkthrough separately.'
  printf 'Verification report saved at %s\n' "$report"
} 2>&1 | tee "$report"
