#!/usr/bin/env bash
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/package-linux.sh"
target=x86_64-unknown-linux-gnu
workdir=$(mktemp -d)
trap 'rm -rf "$workdir"' EXIT
failures=0

fail() {
  echo "FAIL: $1" >&2
  failures=$((failures + 1))
}

mkdir -p "$workdir/release" "$workdir/ui" "$workdir/dist"
printf '#!/bin/sh\necho zone\n' > "$workdir/release/zone"
printf '#!/bin/sh\necho desktop\n' > "$workdir/release/zone-desktop"
echo '<html></html>' > "$workdir/ui/index.html"

bash "$script" "$target" "$workdir/release" "$workdir/ui" "$workdir/dist"

[[ -f "$workdir/dist/zone-$target" ]] || fail "zone-$target is not a file"
[[ -x "$workdir/dist/zone-$target" ]] || fail "zone-$target is not executable"
[[ $("$workdir/dist/zone-$target") == zone ]] || fail "zone-$target is not the CLI"
[[ -x "$workdir/dist/zone-desktop-$target" ]] || fail "zone-desktop-$target is not executable"

listing=$(tar -tzf "$workdir/dist/zone-$target.tar.gz")
for entry in "zone-$target/bin/zone" "zone-$target/bin/zone-desktop" "zone-$target/share/manager/index.html"; do
  grep -qx "$entry" <<< "$listing" || fail "the archive has no $entry"
done

leftovers=$(find "$workdir/dist" -mindepth 1 -maxdepth 1 -type d)
[[ -z $leftovers ]] || fail "staging left directories in the output: $leftovers"

if bash "$script" "$target" "$workdir/missing" "$workdir/ui" "$workdir/other" 2> /dev/null; then
  fail "a missing binary was packaged"
fi

if [[ $failures -gt 0 ]]; then
  exit 1
fi
echo "package-linux.sh: all checks passed"
