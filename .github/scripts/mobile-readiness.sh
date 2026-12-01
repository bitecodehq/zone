#!/usr/bin/env bash
# Decide whether a platform's release job can publish.
# Usage: mobile-readiness.sh <platform> <publish> <setting name>... [-- <shared setting name>...]
# Each named variable holds "true" when that secret or variable is set, never its value.
# Shared settings also serve other jobs, so they alone never make a platform configured.
# Prints ready=true or ready=false; a partly configured platform fails.
set -euo pipefail

usage() {
  echo "usage: mobile-readiness.sh <platform> <publish> <setting name>... [-- <shared setting name>...]" >&2
  exit 2
}

[[ $# -ge 3 ]] || usage

platform=$1
publish=$2
shift 2

own=()
shared=()
while [[ $# -gt 0 && $1 != -- ]]; do
  own+=("$1")
  shift
done
if [[ $# -gt 0 ]]; then
  shift
  shared=("$@")
fi
[[ ${#own[@]} -gt 0 ]] || usage

if [[ $publish != true ]]; then
  echo "ready=true"
  exit 0
fi

configured=false
for name in "${own[@]}"; do
  [[ ${!name:-} == true ]] && configured=true
done

if [[ $configured != true ]]; then
  echo "::warning title=$platform release skipped::$platform publishing is not configured" >&2
  echo "ready=false"
  exit 0
fi

missing=()
for name in "${own[@]}" ${shared[@]+"${shared[@]}"}; do
  [[ ${!name:-} == true ]] || missing+=("$name")
done

if [[ ${#missing[@]} -gt 0 ]]; then
  echo "::error title=$platform publishing secrets incomplete::missing: ${missing[*]}" >&2
  exit 1
fi

echo "ready=true"
