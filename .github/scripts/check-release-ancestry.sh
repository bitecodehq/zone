#!/usr/bin/env bash
set -euo pipefail

usage() {
  echo "usage: check-release-ancestry.sh <40-hex commit> <refs/remotes/... or refs/heads/... branch>" >&2
  exit 2
}

if [[ $# -ne 2 ]]; then
  usage
fi

commit=$1
branch=$2

if [[ ! $commit =~ ^[0-9a-f]{40}$ ]]; then
  echo "::error::${commit} is not a full 40-character commit SHA" >&2
  usage
fi

if [[ ! $branch =~ ^refs/(remotes|heads)/.+ ]]; then
  echo "::error::${branch} is not a fully qualified branch ref, and a short name can resolve to a tag of the same name" >&2
  usage
fi

if ! git show-ref --verify --quiet "$branch"; then
  echo "::error::${branch} is not fetched, so the release commit cannot be checked against it" >&2
  exit 1
fi

tip=$(git rev-parse --verify --quiet "${branch}^{commit}") || {
  echo "::error::${branch} does not point at a commit" >&2
  exit 1
}

if ! git rev-parse --verify --quiet "${commit}^{commit}" > /dev/null; then
  echo "::error::${commit} is not a commit in this checkout" >&2
  exit 1
fi

if ! git merge-base --is-ancestor "$commit" "$tip"; then
  echo "::error::${commit} is not on ${branch}. Signing credentials are only issued to merged code, so tag a commit that is on main." >&2
  exit 1
fi

echo "${commit} is on ${branch}"
