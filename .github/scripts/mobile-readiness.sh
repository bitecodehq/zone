#!/usr/bin/env bash
# Decide whether a platform's release job can publish.
# Usage: mobile-readiness.sh <platform> <publish> <secret name>...
# Prints ready=true or ready=false; secret values are read from the environment.
set -euo pipefail

if [[ $# -lt 3 ]]; then
  echo "usage: mobile-readiness.sh <platform> <publish> <secret name>..." >&2
  exit 2
fi

platform=$1
publish=$2
shift 2

if [[ $publish != true ]]; then
  echo "ready=true"
  exit 0
fi

missing=()
for name in "$@"; do
  [[ -n ${!name:-} ]] || missing+=("$name")
done

if [[ ${#missing[@]} -gt 0 ]]; then
  echo "::warning title=$platform release skipped::missing secrets: ${missing[*]}" >&2
  echo "ready=false"
  exit 0
fi

echo "ready=true"
