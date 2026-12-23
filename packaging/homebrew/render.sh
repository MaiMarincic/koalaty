#!/bin/sh
# Prints the Homebrew formula of a release.
#
#   packaging/homebrew/render.sh <version> <SHA256SUMS> > koalaty.rb
#
# SHA256SUMS is the file of that name in the release.
set -eu

if [ "$#" -ne 2 ]; then
    echo "usage: packaging/homebrew/render.sh <version> <SHA256SUMS>" >&2
    exit 2
fi
version=${1#v}
sums=$2
case "$version" in
    "" | *[!0-9A-Za-z.+-]*)
        echo "render.sh: '$version' is not a version" >&2
        exit 1
        ;;
esac
template=$(dirname "$0")/koalaty.rb.in

# The checksum SHA256SUMS has for the archive of a target.
sum() {
    found=$(awk -v name="koalaty-$version-$1.tar.gz" '{ file = $2; sub(/^\*/, "", file) } file == name { print $1; exit }' "$sums")
    case "$found" in
        *[!0-9a-f]* | "") found="" ;;
    esac
    if [ "${#found}" -ne 64 ]; then
        echo "render.sh: $sums has no sha256 for koalaty-$version-$1.tar.gz" >&2
        exit 1
    fi
    printf '%s' "$found"
}

aarch64_darwin=$(sum aarch64-apple-darwin)
x86_64_darwin=$(sum x86_64-apple-darwin)
aarch64_linux=$(sum aarch64-unknown-linux-musl)
x86_64_linux=$(sum x86_64-unknown-linux-musl)

# The first two lines of the template are about the template itself.
sed -e '1,2d' \
    -e "s/@VERSION@/$version/g" \
    -e "s/@SHA256_AARCH64_APPLE_DARWIN@/$aarch64_darwin/" \
    -e "s/@SHA256_X86_64_APPLE_DARWIN@/$x86_64_darwin/" \
    -e "s/@SHA256_AARCH64_UNKNOWN_LINUX_MUSL@/$aarch64_linux/" \
    -e "s/@SHA256_X86_64_UNKNOWN_LINUX_MUSL@/$x86_64_linux/" \
    "$template"
