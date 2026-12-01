#!/usr/bin/env bash
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/mobile-readiness.sh"
failures=0

fail() {
  echo "FAIL: $1" >&2
  failures=$((failures + 1))
}

expect() {
  local description=$1 expected=$2
  shift 2
  local output status=0
  output=$("$@" 2>/dev/null) || status=$?
  if [[ $status -ne 0 ]]; then
    fail "$description exited $status"
  elif [[ $output != "$expected" ]]; then
    fail "$description printed '$output', expected '$expected'"
  fi
}

expect "a build that doesn't publish is ready without secrets" "ready=true" \
  env -u FIRST -u SECOND bash "$script" Android false FIRST SECOND

expect "a release with every secret is ready" "ready=true" \
  env FIRST=one SECOND=two bash "$script" Android true FIRST SECOND

expect "a release missing a secret is skipped, not failed" "ready=false" \
  env -u SECOND FIRST=one bash "$script" Android true FIRST SECOND

expect "an empty secret counts as missing" "ready=false" \
  env FIRST=one SECOND= bash "$script" Android true FIRST SECOND

warning=$(env -u SECOND FIRST=one bash "$script" iOS true FIRST SECOND 2>&1 >/dev/null)
[[ $warning == *"iOS release skipped"*"SECOND"* ]] ||
  fail "a skipped release did not warn with the missing secret's name: $warning"
[[ $warning != *"FIRST"* ]] ||
  fail "the warning named a secret that is set: $warning"

if bash "$script" Android true > /dev/null 2>&1; then
  fail "no secret names was accepted"
fi

if [[ $failures -gt 0 ]]; then
  echo "$failures check(s) failed" >&2
  exit 1
fi
echo "mobile-readiness.sh: all checks passed"
