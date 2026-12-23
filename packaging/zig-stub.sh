#!/bin/sh
# Stands in for Zig where the code is only type-checked: `cargo check` and
# `cargo clippy` run build.rs but link nothing, so libghostty-vt can be an
# empty file. Saves the Zig build in the job that checks the oldest Rust.
#
#   ZIG=$PWD/packaging/zig-stub.sh cargo check
#
# A `cargo build` or `cargo test` with it fails at the link step.
set -eu

if [ "${1:-}" = version ]; then
    echo 0.16.0
    exit 0
fi

prefix=""
while [ $# -gt 0 ]; do
    if [ "$1" = --prefix ] && [ $# -ge 2 ]; then
        prefix=$2
    fi
    shift
done
[ -n "$prefix" ] || {
    echo "zig-stub.sh: no --prefix" >&2
    exit 1
}
mkdir -p "$prefix/lib"
: >"$prefix/lib/libghostty-vt.a"
