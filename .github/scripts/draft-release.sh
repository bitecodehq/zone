#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "usage: draft-release.sh <owner/repo> <tag>" >&2
  exit 2
fi

repository=$1
tag=$2

if [[ ! $tag =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z.-]+)?$ || $tag == *-lts ]]; then
  echo "::error::${tag} is not a vX.Y.Z release tag" >&2
  exit 1
fi

if ! draft=$(gh release view "$tag" --repo "$repository" --json isDraft --jq .isDraft 2> /dev/null); then
  gh release create "$tag" --repo "$repository" --draft --verify-tag \
    --title "Zone ${tag#v}" --generate-notes > /dev/null
  echo "Created a draft release for ${tag}"
  exit 0
fi

if [[ $draft != true ]]; then
  echo "::error::${tag} is already published. A published release is immutable and takes no assets, so release the next version instead." >&2
  exit 1
fi
echo "Using the draft release for ${tag}"
