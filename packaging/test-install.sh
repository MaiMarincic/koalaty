#!/bin/sh
# Tests install.sh against a made-up release in a temporary folder.
#
#   sh packaging/test-install.sh
#
# The made-up `koalaty` is a shell script that prints its version. Nothing is
# downloaded from the network and nothing outside the temporary folder is
# written. Set SH to try another shell: SH=dash sh packaging/test-install.sh
set -eu

root=$(CDPATH='' cd -- "$(dirname "$0")/.." && pwd)
shell=$(command -v "${SH:-sh}") || {
    echo "test-install.sh: no shell '${SH:-sh}'" >&2
    exit 1
}
work=$(mktemp -d "${TMPDIR:-/tmp}/koalaty-test-install.XXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM

if command -v sha256sum >/dev/null 2>&1; then
    sum() { sha256sum "$@"; }
else
    sum() { shasum -a 256 "$@"; }
fi

targets="x86_64-unknown-linux-musl aarch64-unknown-linux-musl x86_64-apple-darwin aarch64-apple-darwin"

# release <version> <targets> [exit code of its koalaty] [its koalaty, as a script]: a release folder as GitHub
# serves it.
release() {
    dest=$work/releases/download/v$1
    mkdir -p "$dest" "$work/build"
    for target in $2; do
        name=koalaty-$1-$target
        mkdir -p "$work/build/$name"
        printf '#!/bin/sh\necho "koalaty %s"\necho "matches Herdr app v0"\nexit %s\n' "$1" "${3:-0}" >"$work/build/$name/koalaty"
        [ -z "${4:-}" ] || printf '%s\n' "$4" >"$work/build/$name/koalaty"
        chmod 755 "$work/build/$name/koalaty"
        tar -czf "$dest/$name.tar.gz" -C "$work/build" "$name"
    done
    (cd "$dest" && sum koalaty-*.tar.gz >SHA256SUMS)
}

release 0.1.0 "$targets"
release 0.2.0 "$targets"
# `latest` is 0.2.0.
mkdir -p "$work/releases/latest"
cp -R "$work/releases/download/v0.2.0" "$work/releases/latest/download"
# 0.3.0 has no archive for any system install.sh knows.
release 0.3.0 riscv64-unknown-linux-musl
# The koalaty of 0.4.0 prints three lines, as the real one does, and takes a reader that left as a crash.
release 0.4.0 "$targets" 0 '#!/bin/sh
trap "" PIPE
echo "koalaty 0.4.0"
sleep 0.2
{ echo "matches Herdr app v0" && echo "protocol generation 1"; } 2>/dev/null || echo "koalaty crashed: Broken pipe" >&2'
# The koalaty of 0.8.0 does not run.
release 0.8.0 "$targets" 3
# 0.9.0 has archives that changed after SHA256SUMS was written.
release 0.9.0 "$targets"
for file in "$work"/releases/download/v0.9.0/koalaty-*.tar.gz; do
    echo tampered >>"$file"
done

export KOALATY_RELEASES_URL="file://$work/releases"
unset KOALATY_VERSION KOALATY_INSTALL_DIR
failed=0
count=0

# check <what> <expected exit: ok or fail> <text the output must hold> <command...>
check() {
    what=$1
    expect=$2
    text=$3
    shift 3
    count=$((count + 1))
    if out=$("$@" 2>&1); then got=ok; else got=fail; fi
    if [ "$got" != "$expect" ]; then
        echo "FAIL $what: expected $expect, got $got"
        printf '%s\n' "$out" | sed 's/^/    /'
        failed=$((failed + 1))
    elif ! printf '%s\n' "$out" | grep -qF -- "$text"; then
        echo "FAIL $what: the output does not hold '$text'"
        printf '%s\n' "$out" | sed 's/^/    /'
        failed=$((failed + 1))
    else
        echo "ok   $what"
    fi
}
# is <what> <command...>: the command succeeds.
is() {
    what=$1
    shift
    count=$((count + 1))
    if "$@"; then echo "ok   $what"; else
        echo "FAIL $what"
        failed=$((failed + 1))
    fi
}

install() { "$shell" "$root/install.sh" "$@"; }

check "latest goes to ~/.local/bin" ok "Installed koalaty 0.2.0" env HOME="$work/home" "$shell" "$root/install.sh"
is "the binary is there and runs" [ "$("$work/home/.local/bin/koalaty" --version | head -n 1)" = "koalaty 0.2.0" ]

check "--version pins" ok "Installed koalaty 0.1.0" install --version 0.1.0 --dir "$work/a"
check "--version=v0.1.0 and --dir= work" ok "Installed koalaty 0.1.0" install --version=v0.1.0 --dir="$work/b"
check "KOALATY_VERSION and KOALATY_INSTALL_DIR" ok "Installed koalaty 0.1.0 to $work/c/koalaty" \
    env KOALATY_VERSION=v0.1.0 KOALATY_INSTALL_DIR="$work/c" "$shell" "$root/install.sh"
check "an install over an older one" ok "Installed koalaty 0.2.0" install --dir "$work/a"
is "the newer binary replaced it" [ "$("$work/a/koalaty" --version | head -n 1)" = "koalaty 0.2.0" ]
is "no temporary file is left" [ "$(find "$work/a" -mindepth 1 | wc -l)" -eq 1 ]

check "a koalaty that prints three lines" ok "Installed koalaty 0.4.0 to" install --version 0.4.0 --dir "$work/e"
is "is read to its end, so it reports no closed pipe" [ -z "$(install --version 0.4.0 --dir "$work/e" 2>&1 | grep crashed)" ]

check "a wrong checksum stops it" fail "checksum mismatch" install --version 0.9.0 --dir "$work/a"
is "and the installed binary stays" [ "$("$work/a/koalaty" --version | head -n 1)" = "koalaty 0.2.0" ]
check "a wrong checksum installs nothing" fail "checksum mismatch" install --version 0.9.0 --dir "$work/d"
is "the folder was not made" [ ! -e "$work/d" ]

check "a binary that does not run stops it" fail "does not run on this system. Nothing was changed" install --version 0.8.0 --dir "$work/a"
is "and the installed binary stays" [ "$("$work/a/koalaty" --version | head -n 1)" = "koalaty 0.2.0" ]
is "no temporary file is left" [ "$(find "$work/a" -mindepth 1 | wc -l)" -eq 1 ]

# A symbolic link is left alone unless --force.
mkdir -p "$work/link" "$work/elsewhere"
printf '#!/bin/sh\necho "koalaty built here"\n' >"$work/elsewhere/koalaty"
chmod 755 "$work/elsewhere/koalaty"
ln -s "$work/elsewhere/koalaty" "$work/link/koalaty"
check "a symbolic link stops it" fail "is a symbolic link to $work/elsewhere/koalaty" install --dir "$work/link"
is "and the link stays" [ -L "$work/link/koalaty" ]
check "--force replaces the link" ok "Installed koalaty 0.2.0" install --dir "$work/link" --force
is "with a file" [ ! -L "$work/link/koalaty" ]
is "and what the link named is untouched" [ "$("$work/elsewhere/koalaty" --version)" = "koalaty built here" ]

check "a version that does not exist" fail "Is there a release 7.7.7?" install --version 7.7.7 --dir "$work/d"
check "a release without this system's archive" fail "has no archive for" install --version 0.3.0 --dir "$work/d"
check "a version with odd characters" fail "is not a version" install --version '../x' --dir "$work/d"
check "an unknown argument" fail "unknown argument" install --frobnicate
check "--help" ok "Usage: install.sh" install --help

check "says when the folder is not on PATH" ok "is not on PATH" install --dir "$work/e"
check "is quiet when the folder is on PATH" ok "Start it with: koalaty" env PATH="$work/e:$PATH" "$shell" "$root/install.sh" --dir "$work/e"
# shellcheck disable=SC2016 # the inner sh expands these
is "no PATH hint then" sh -c '! env PATH="$1:$PATH" "$2" "$3" --dir "$1" | grep -q "is not on PATH"' sh "$work/e" "$shell" "$root/install.sh"

# hc: found on PATH, or said to be missing.
mkdir -p "$work/hcbin"
printf '#!/bin/sh\n' >"$work/hcbin/hc"
chmod 755 "$work/hcbin/hc"
check "finds hc" ok "Found hc at $work/hcbin/hc" env PATH="$work/hcbin:$PATH" "$shell" "$root/install.sh" --dir "$work/f"
# A PATH with only what install.sh needs: no hc, and no sudo to call.
mkdir -p "$work/tools"
for tool in sh uname awk sed tar gzip mktemp rm cp mv chmod mkdir cut cat sysctl readlink curl sha256sum shasum; do
    path=$(command -v "$tool" 2>/dev/null) || continue
    ln -s "$path" "$work/tools/$tool"
done
check "says hc is missing" ok "there is no 'hc' on PATH" env PATH="$work/tools" "$shell" "$root/install.sh" --dir "$work/g"
# shellcheck disable=SC2016 # the inner sh expands these
is "never mentions sudo" sh -c '! grep -nw sudo "$1"' sh "$root/install.sh"

echo
if [ "$failed" -ne 0 ]; then
    echo "$failed of $count checks failed"
    exit 1
fi
echo "all $count checks passed"
