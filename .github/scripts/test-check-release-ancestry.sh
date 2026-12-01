#!/usr/bin/env bash
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/check-release-ancestry.sh"
workdir=$(mktemp -d)
trap 'rm -rf "$workdir"' EXIT
failures=0

fail() {
  echo "FAIL: $1" >&2
  failures=$((failures + 1))
}

export GIT_CONFIG_GLOBAL=/dev/null
export GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.com
export GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.com

repository="$workdir/repository"
git init --quiet --initial-branch=main "$repository"
cd "$repository"

commit() {
  git commit --quiet --allow-empty --message "$1"
  git rev-parse HEAD
}

merged=$(commit merged)
tip=$(commit tip)
git update-ref refs/remotes/origin/main "$tip"
git checkout --quiet -b unmerged "$merged"
unmerged=$(commit unmerged)
git tag v1.2.3 "$unmerged"

run() {
  bash "$script" "$@" > /dev/null 2>&1
}

if ! run "$tip" origin/main; then
  fail "the tip of main was refused"
fi

if ! run "$merged" origin/main; then
  fail "an older commit on main was refused"
fi

if run "$unmerged" origin/main; then
  fail "a commit that is not on main was accepted"
fi

if run "$(git rev-parse v1.2.3)" origin/main; then
  fail "a tag on an unmerged commit was accepted"
fi

if run "$tip" origin/missing; then
  fail "a branch that was never fetched was accepted"
fi

if run 0000000000000000000000000000000000000000 origin/main; then
  fail "a commit that does not exist was accepted"
fi

status=0
bash "$script" "$tip" > /dev/null 2>&1 || status=$?
if [[ $status -ne 2 ]]; then
  fail "a missing argument exited $status, expected 2"
fi

if [[ $failures -gt 0 ]]; then
  exit 1
fi
echo "check-release-ancestry.sh: all checks passed"
