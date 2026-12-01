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

status_of() {
  local status=0
  run "$@" || status=$?
  echo "$status"
}

main=refs/remotes/origin/main

if ! run "$tip" "$main"; then
  fail "the tip of main was refused"
fi

if ! run "$merged" "$main"; then
  fail "an older commit on main was refused"
fi

if ! run "$tip" refs/heads/main; then
  fail "a local branch ref was refused"
fi

if run "$unmerged" "$main"; then
  fail "a commit that is not on main was accepted"
fi

if run "$(git rev-parse v1.2.3)" "$main"; then
  fail "a tag on an unmerged commit was accepted"
fi

if run "$tip" refs/remotes/origin/missing; then
  fail "a branch that was never fetched was accepted"
fi

if run 0000000000000000000000000000000000000000 "$main"; then
  fail "a commit that does not exist was accepted"
fi

git tag origin/main "$unmerged"

if run "$unmerged" "$main"; then
  fail "a tag named origin/main on an unmerged commit shadowed the remote branch"
fi

status=$(status_of "$unmerged" origin/main)
if [[ $status -ne 2 ]]; then
  fail "a short branch name exited $status, expected 2"
fi

status=$(status_of "$unmerged" refs/tags/origin/main)
if [[ $status -ne 2 ]]; then
  fail "a tag ref given as the branch exited $status, expected 2"
fi

status=$(status_of "${tip:0:12}" "$main")
if [[ $status -ne 2 ]]; then
  fail "an abbreviated commit exited $status, expected 2"
fi

status=$(status_of v1.2.3 "$main")
if [[ $status -ne 2 ]]; then
  fail "a tag name given as the commit exited $status, expected 2"
fi

status=$(status_of "$tip")
if [[ $status -ne 2 ]]; then
  fail "a missing argument exited $status, expected 2"
fi

if [[ $failures -gt 0 ]]; then
  exit 1
fi
echo "check-release-ancestry.sh: all checks passed"
