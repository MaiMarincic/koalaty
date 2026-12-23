#!/bin/sh
# Writes THIRD-PARTY-NOTICES: the licences of the Cargo dependencies, from
# cargo-about, then those of the libraries build.rs links through
# libghostty-vt, from licenses/. Run it after a change to Cargo.lock or to
# the Ghostty pin. `--check` writes nothing and fails when the file is stale.
#
# Needs cargo-about 0.9.3: https://github.com/EmbarkStudios/cargo-about
set -eu
cd "$(dirname "$0")/.."
about=${CARGO_ABOUT:-cargo-about}
out=THIRD-PARTY-NOTICES
new=$(mktemp)
trap 'rm -f "$new"' EXIT

pin=$(git ls-files -s vendor/ghostty | cut -d' ' -f2)
[ -n "$pin" ] || { echo "vendor/ghostty is not a submodule here" >&2; exit 1; }

# name | where it comes from | files of licenses/
native() {
    cat <<LIST
Ghostty (libghostty-vt)|https://github.com/ghostty-org/ghostty/tree/$pin|Ghostty.txt
uucode, with its Unicode data and UTF-8 decoder|https://github.com/jacobsandlund/uucode/tree/9d55524551411b493cca41ca06363625d90aff1e|uucode.txt uucode-LICENSE_Bjoern_Hoehrmann.txt uucode-LICENSE_unicode.txt
Wuffs|https://github.com/google/wuffs, as Ghostty pins it: wuffs-7411f488fe2e2c205c3d3b3d28638b7356522930|Wuffs-LICENSE.txt Wuffs-LICENSE-MIT.txt Wuffs-LICENSE-APACHE.txt
Highway|https://github.com/google/highway/tree/66486a10623fa0d72fe91260f96c892e41aceb06|highway.txt highway-BSD3.txt
simdutf 9.0.0|https://github.com/simdutf/simdutf/tree/v9.0.0|simdutf.txt simdutf-TH.txt
Zig 0.16.0 standard library and compiler runtime|https://github.com/ziglang/zig/tree/0.16.0|Zig.txt
musl, where the Zig toolchain links its routines|lib/libc/musl/COPYRIGHT of Zig 0.16.0|musl.txt
Unicode data|https://www.unicode.org/license.txt|Unicode.txt
Rust 1.100.1 standard library and compiler runtime|https://doc.rust-lang.org/1.100.1/COPYRIGHT-library.html|Rust.txt
LIST
}

{
    echo "koalaty third-party notices"
    echo "==========================="
    echo "Written by scripts/third-party-notices.sh. Do not edit by hand."
    echo
    echo "koalaty itself is under the Apache License 2.0: see LICENSE and NOTICE."
    echo "A koalaty binary contains the Cargo dependencies listed first, then the"
    echo "libraries build.rs links statically as libghostty-vt, and the Rust standard"
    echo "library and compiler runtime."
    echo
    "$about" generate --locked about.hbs
    echo
    echo "Libraries linked through libghostty-vt, and the Rust runtime"
    echo "============================================================"
    echo
    native | while IFS='|' read -r name source files; do
        echo "----------------------------------------------------------------------"
        echo "$name"
        echo "$source"
        for file in $files; do
            echo
            echo "--- licenses/$file ---"
            cat "licenses/$file"
        done
        echo
    done
} > "$new"

if [ "${1:-}" = "--check" ]; then
    cmp -s "$new" "$out" || { echo "$out is stale: run scripts/third-party-notices.sh" >&2; exit 1; }
    exit 0
fi
cat "$new" > "$out"
echo "wrote $out"
