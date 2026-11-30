#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 4 ]]; then
  echo "usage: package-linux.sh <target> <rust-release-dir> <manager-ui> <outdir>" >&2
  exit 2
fi

target=$1
rust_dir=$2
manager_ui=$3
outdir=$4

for path in "$rust_dir/zone" "$rust_dir/zone-desktop" "$manager_ui/index.html"; do
  if [[ ! -e $path ]]; then
    echo "missing: $path" >&2
    exit 1
  fi
done

name="zone-$target"
workdir=$(mktemp -d)
trap 'rm -rf "$workdir"' EXIT

mkdir -p "$workdir/$name/bin" "$workdir/$name/share/manager" "$outdir"
cp "$rust_dir/zone" "$rust_dir/zone-desktop" "$workdir/$name/bin/"
chmod +x "$workdir/$name/bin/"*
cp -R "$manager_ui/." "$workdir/$name/share/manager/"
tar -C "$workdir" -czf "$outdir/$name.tar.gz" "$name"

cp "$rust_dir/zone" "$outdir/zone-$target"
cp "$rust_dir/zone-desktop" "$outdir/zone-desktop-$target"
chmod +x "$outdir/zone-$target" "$outdir/zone-desktop-$target"
