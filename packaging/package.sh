#!/bin/sh
# Packs a built koalaty binary as a release archive.
#
#   packaging/package.sh <binary> <target> <output folder>
#
# Writes <output folder>/koalaty-<version>-<target>.tar.gz with one folder of
# the same name inside: the binary, LICENSE, NOTICE, THIRD-PARTY-NOTICES,
# README.md, CHANGELOG.md and config.example.toml. THIRD-PARTY-NOTICES has the
# licence texts of everything compiled into the binary. The version is the one
# in Cargo.toml.
set -eu
export COPYFILE_DISABLE=1 # no ._ files from macOS tar

if [ "$#" -ne 3 ]; then
    echo "usage: packaging/package.sh <binary> <target> <output folder>" >&2
    exit 2
fi
bin=$1
target=$2
out=$3

root=$(CDPATH='' cd -- "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)
[ -n "$version" ] || {
    echo "package.sh: no version in Cargo.toml" >&2
    exit 1
}
[ -f "$bin" ] || {
    echo "package.sh: $bin is not a file" >&2
    exit 1
}
files="LICENSE NOTICE THIRD-PARTY-NOTICES README.md CHANGELOG.md config.example.toml"
for file in $files; do
    [ -f "$root/$file" ] || {
        echo "package.sh: $file is missing" >&2
        exit 1
    }
done

name=koalaty-$version-$target
work=$(mktemp -d "${TMPDIR:-/tmp}/koalaty-package.XXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM

mkdir -p "$work/$name" "$out"
cp "$bin" "$work/$name/koalaty"
chmod 755 "$work/$name/koalaty"
for file in $files; do
    cp "$root/$file" "$work/$name/$file"
done

tar -czf "$out/$name.tar.gz" -C "$work" "$name"
echo "$out/$name.tar.gz"
