#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "usage: check-release-ancestry.sh <commit> <branch ref>" >&2
  exit 2
fi

commit=$1
branch=$2

if ! git rev-parse --verify --quiet "${branch}^{commit}" > /dev/null; then
  echo "::error::${branch} is not fetched, so the release commit cannot be checked against it" >&2
  exit 1
fi

if ! git rev-parse --verify --quiet "${commit}^{commit}" > /dev/null; then
  echo "::error::${commit} is not a commit in this checkout" >&2
  exit 1
fi

if ! git merge-base --is-ancestor "$commit" "$branch"; then
  echo "::error::${commit} is not on ${branch}. Signing credentials are only issued to merged code, so tag a commit that is on main." >&2
  exit 1
fi

echo "${commit} is on ${branch}"
