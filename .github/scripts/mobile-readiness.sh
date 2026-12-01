#!/usr/bin/env bash
# Decide whether a platform's release job can publish.
# Usage: mobile-readiness.sh <platform> <publish> <secret name>...
# Each named variable holds "true" when that secret is set, never the secret itself.
# Prints ready=true or ready=false; a partly configured platform fails.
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
  [[ ${!name:-} == true ]] || missing+=("$name")
done

if [[ ${#missing[@]} -eq $# ]]; then
  echo "::warning title=$platform release skipped::no $platform signing secrets are configured" >&2
  echo "ready=false"
  exit 0
fi

if [[ ${#missing[@]} -gt 0 ]]; then
  echo "::error title=$platform publishing secrets incomplete::missing: ${missing[*]}" >&2
  exit 1
fi

echo "ready=true"
