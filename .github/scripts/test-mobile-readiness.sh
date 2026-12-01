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
  env FIRST=false SECOND=false bash "$script" Android false FIRST SECOND

expect "a release with every secret is ready" "ready=true" \
  env FIRST=true SECOND=true bash "$script" Android true FIRST SECOND

expect "a release with no secrets is skipped, not failed" "ready=false" \
  env FIRST=false SECOND=false bash "$script" Android true FIRST SECOND

expect "a release with unset variables is skipped, not failed" "ready=false" \
  env -u FIRST -u SECOND bash "$script" Android true FIRST SECOND

warning=$(env FIRST=false SECOND=false bash "$script" iOS true FIRST SECOND 2>&1 >/dev/null)
[[ $warning == "::warning title=iOS release skipped::iOS publishing is not configured" ]] ||
  fail "a skipped release did not warn: $warning"

if env FIRST=true SECOND=false bash "$script" Android true FIRST SECOND > /dev/null 2>&1; then
  fail "a release missing one secret was not refused"
fi

error=$(env FIRST=true SECOND=false bash "$script" Android true FIRST SECOND 2>&1 >/dev/null || true)
[[ $error == *"::error title=Android publishing secrets incomplete"*"SECOND"* ]] ||
  fail "a partly configured release did not name the missing secret: $error"
[[ $error != *"FIRST"* ]] ||
  fail "the error named a secret that is set: $error"

if env FIRST=true SECOND=secret-value bash "$script" Android true FIRST SECOND > /dev/null 2>&1; then
  fail "a variable holding anything but true counted as set"
fi

expect "shared secrets alone leave a platform unconfigured" "ready=false" \
  env OWN=false SHARED=true bash "$script" iOS true OWN -- SHARED

expect "an opt-in left off skips the platform even when every shared setting is set" "ready=false" \
  env OPT_IN=false FIRST=true SECOND=true THIRD=true bash "$script" iOS true OPT_IN -- FIRST SECOND THIRD

expect "a platform with its own and shared secrets is ready" "ready=true" \
  env OWN=true SHARED=true bash "$script" iOS true OWN -- SHARED

error=$(env OWN=true SHARED=false bash "$script" iOS true OWN -- SHARED 2>&1 >/dev/null || true)
[[ $error == *"::error title=iOS publishing secrets incomplete"*"SHARED"* ]] ||
  fail "a configured platform missing a shared secret was not refused: $error"

if bash "$script" Android true > /dev/null 2>&1; then
  fail "no secret names was accepted"
fi

if bash "$script" Android true -- SHARED > /dev/null 2>&1; then
  fail "only shared secret names was accepted"
fi

if [[ $failures -gt 0 ]]; then
  echo "$failures check(s) failed" >&2
  exit 1
fi
echo "mobile-readiness.sh: all checks passed"
