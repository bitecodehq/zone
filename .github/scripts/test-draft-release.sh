#!/usr/bin/env bash
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/draft-release.sh"
workdir=$(mktemp -d)
trap 'rm -rf "$workdir"' EXIT
failures=0

fail() {
  echo "FAIL: $1" >&2
  failures=$((failures + 1))
}

mkdir -p "$workdir/bin"
cat > "$workdir/bin/gh" <<'STUB'
#!/usr/bin/env bash
echo "$*" >> "$GH_CALLS"
if [[ $1 == release && $2 == view ]]; then
  case $GH_STATE in
    missing) exit 1 ;;
    draft) echo true ;;
    published) echo false ;;
  esac
fi
STUB
chmod +x "$workdir/bin/gh"
export PATH="$workdir/bin:$PATH"
export GH_CALLS="$workdir/calls"

run() {
  : > "$GH_CALLS"
  GH_STATE=$1 bash "$script" owner/zone "$2" > /dev/null 2>&1
}

if ! run missing v1.2.3; then
  fail "a tag with no release was refused"
fi
grep -q -- "release create v1.2.3 --repo owner/zone --draft --verify-tag" "$GH_CALLS" ||
  fail "a tag with no release did not get a draft"

if ! run draft v1.2.3; then
  fail "an existing draft was refused"
fi
if grep -q "release create" "$GH_CALLS"; then
  fail "an existing draft got a second release"
fi

if run published v1.2.3; then
  fail "a published release was accepted"
fi

for tag in v1.2 1.2.3 v1.2.3-lts v01.2.3; do
  if run missing "$tag"; then
    fail "the tag ${tag} was accepted"
  fi
done

if ! run missing v1.2.3-rc.1; then
  fail "a prerelease tag was refused"
fi

if [[ $failures -gt 0 ]]; then
  exit 1
fi
echo "draft-release.sh: all checks passed"
