#!/bin/sh
# Installs a released koalaty binary. Needs no Rust and no Zig.
#
#   curl -fsSL https://raw.githubusercontent.com/MaiMarincic/koalaty/main/install.sh | sh
#
# A version and a folder of your choice:
#
#   curl -fsSL .../install.sh | sh -s -- --version 0.1.0 --dir ~/bin
#
# --force replaces a symbolic link named koalaty in that folder. Without it
# the script stops there, because the link was put there by something else.
#
# The same as environment variables:
#
#   KOALATY_VERSION       version to install, with or without the leading v. Default: the latest release
#   KOALATY_INSTALL_DIR   folder the binary goes to. Default: ~/.local/bin
#   KOALATY_RELEASES_URL  where the releases are. Default: the GitHub releases of koalaty
#
# It downloads the archive for this system, checks it against the release's
# SHA256SUMS and copies one file, `koalaty`. It never asks for root.
#
# Koalaty needs herdr-core's `hc` on PATH: https://github.com/herdrdev/herdr-core

set -eu

REPO_URL="https://github.com/MaiMarincic/koalaty"
BUILD_URL="$REPO_URL/blob/main/docs/src/getting-started.md#build-from-source"
HC_INSTALL="curl -fsSL https://releases.herdr.dev/core/install.sh | sh"

say() { printf '%s\n' "$*"; }
fail() {
    printf 'install.sh: %s\n' "$*" >&2
    exit 1
}
have() { command -v "$1" >/dev/null 2>&1; }

usage() {
    cat <<EOF
Installs koalaty from a release.

Usage: install.sh [--version <version>] [--dir <folder>] [--force]

  --version <version>  version to install, such as 0.1.0. Default: the latest release
  --dir <folder>       folder the binary goes to. Default: ~/.local/bin
  --force              replace a symbolic link named koalaty in that folder
  -h, --help           this text

KOALATY_VERSION and KOALATY_INSTALL_DIR set the same.
EOF
}

# The Rust target triple of the release archive for this system.
detect_target() {
    os=$(uname -s)
    arch=$(uname -m)
    case "$arch" in
        x86_64 | amd64) arch=x86_64 ;;
        aarch64 | arm64) arch=aarch64 ;;
        *) fail "no release for the CPU '$arch'. Build from source: $BUILD_URL" ;;
    esac
    case "$os" in
        Linux) say "$arch-unknown-linux-musl" ;;
        Darwin)
            # A shell under Rosetta reports x86_64 on Apple silicon.
            if [ "$arch" = x86_64 ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
                arch=aarch64
            fi
            say "$arch-apple-darwin"
            ;;
        *) fail "no release for '$os'. Releases are for Linux and macOS. Build from source: $BUILD_URL" ;;
    esac
}

# fetch <url> <file>
fetch() {
    case "$1" in
        https://*) secure=1 ;;
        *) secure=0 ;;
    esac
    if have curl; then
        if [ "$secure" = 1 ]; then
            curl -fsSL --proto '=https' --proto-redir '=https' --tlsv1.2 -o "$2" "$1"
        else
            curl -fsSL -o "$2" "$1"
        fi
    elif have wget; then
        # wget has no way to hold a redirect to https. The checksum below still has to match.
        wget -q -O "$2" "$1"
    else
        fail "curl or wget is needed to download"
    fi
}

# sha256 <file>
sha256() {
    if have sha256sum; then
        sha256sum "$1" | cut -d ' ' -f 1
    elif have shasum; then
        shasum -a 256 "$1" | cut -d ' ' -f 1
    elif have openssl; then
        openssl dgst -sha256 -r "$1" | cut -d ' ' -f 1
    else
        fail "sha256sum, shasum or openssl is needed to check the download"
    fi
}

main() {
    version=${KOALATY_VERSION:-}
    dir=${KOALATY_INSTALL_DIR:-}
    base=${KOALATY_RELEASES_URL:-$REPO_URL/releases}
    base=${base%/}
    force=0
    new=""

    while [ $# -gt 0 ]; do
        case "$1" in
            --version)
                [ $# -ge 2 ] || fail "--version needs a value"
                version=$2
                shift 2
                ;;
            --version=*)
                version=${1#--version=}
                shift
                ;;
            --dir)
                [ $# -ge 2 ] || fail "--dir needs a value"
                dir=$2
                shift 2
                ;;
            --dir=*)
                dir=${1#--dir=}
                shift
                ;;
            --force)
                force=1
                shift
                ;;
            -h | --help)
                usage
                exit 0
                ;;
            *) fail "unknown argument '$1' (try --help)" ;;
        esac
    done

    version=${version#v}
    case "$version" in
        *[!0-9A-Za-z.+-]*) fail "'$version' is not a version" ;;
    esac
    if [ -z "$dir" ]; then
        [ -n "${HOME:-}" ] || fail "HOME is not set. Pass --dir <folder>"
        dir=$HOME/.local/bin
    fi
    have tar || fail "tar is needed to unpack the download"
    have mktemp || fail "mktemp is needed"

    # A link is not from this script: a package manager or a build from source
    # made it. Replacing it with a file would cut that off without a word.
    if [ -L "$dir/koalaty" ] && [ "$force" != 1 ]; then
        fail "$dir/koalaty is a symbolic link to $(readlink "$dir/koalaty" 2>/dev/null || echo "another file").
Something else manages it, such as a build from source or a package manager, and
installing here would replace the link with a file. Nothing was changed.
Pass --dir <folder> to install somewhere else, or --force to replace the link."
    fi

    target=$(detect_target)

    tmp=$(mktemp -d "${TMPDIR:-/tmp}/koalaty-install.XXXXXX")
    trap 'rm -rf "$tmp"; [ -z "$new" ] || rm -f "$new"' EXIT
    trap 'exit 1' HUP INT TERM

    # SHA256SUMS names every archive of a release, so it also tells the latest version.
    if [ -n "$version" ]; then
        sums_url=$base/download/v$version/SHA256SUMS
    else
        sums_url=$base/latest/download/SHA256SUMS
    fi
    fetch "$sums_url" "$tmp/SHA256SUMS" || {
        if [ -n "$version" ]; then
            fail "cannot download $sums_url. Is there a release $version?"
        fi
        fail "cannot download $sums_url"
    }

    line=$(awk -v suffix="-$target.tar.gz" '
        {
            name = $2
            sub(/^\*/, "", name)
            if (index(name, "koalaty-") == 1 && length(name) > length(suffix) &&
                substr(name, length(name) - length(suffix) + 1) == suffix) {
                print $1 " " name
                exit
            }
        }' "$tmp/SHA256SUMS")
    [ -n "$line" ] || fail "the release has no archive for $target. Build from source: $BUILD_URL"
    want=${line%% *}
    archive=${line#* }
    case "$archive" in
        *[!0-9A-Za-z._+-]*) fail "SHA256SUMS names an archive this script does not accept: $archive" ;;
    esac
    name=${archive%.tar.gz}
    found=${name#koalaty-}
    found=${found%"-$target"}
    if [ -n "$version" ] && [ "$found" != "$version" ]; then
        fail "asked for version $version but the release holds $found"
    fi
    version=$found

    say "Downloading koalaty $version for $target"
    fetch "$base/download/v$version/$archive" "$tmp/$archive" || fail "cannot download $base/download/v$version/$archive"

    got=$(sha256 "$tmp/$archive")
    [ "$got" = "$want" ] || fail "checksum mismatch for $archive: expected $want, got $got. Nothing was installed"

    tar -xzf "$tmp/$archive" -C "$tmp"
    bin=$tmp/$name/koalaty
    [ -f "$bin" ] || fail "$archive holds no $name/koalaty"

    mkdir -p "$dir" || fail "cannot create $dir. Pass --dir <folder> for another one"
    # Copy next to the old binary, check that the copy runs, then rename it:
    # a koalaty that is running keeps working, and one that works is only
    # replaced by one that works.
    new=$dir/.koalaty.new.$$
    cp "$bin" "$new" || fail "cannot write to $dir. Pass --dir <folder> for another one"
    chmod 755 "$new"
    if ! "$new" --version >/dev/null 2>&1; then
        rm -f "$new"
        fail "koalaty $version for $target does not run on this system. Nothing was changed"
    fi
    mv -f "$new" "$dir/koalaty"
    new=""

    # The first line is `koalaty <version>`. The lines after it name the Herdr versions it matches.
    # All of it is read before the first line is taken, so koalaty never writes to a reader that left.
    installed=$("$dir/koalaty" --version 2>/dev/null) || installed="koalaty $version"
    say "Installed $(printf '%s\n' "$installed" | head -n 1) to $dir/koalaty"
    say "A koalaty that is running keeps the old version until it is started again."

    case ":${PATH:-}:" in
        *":$dir:"*) ;;
        *)
            say ""
            say "$dir is not on PATH. Add it in your shell's startup file:"
            say "  export PATH=\"$dir:\$PATH\""
            ;;
    esac

    say ""
    if have hc; then
        say "Found hc at $(command -v hc)."
    else
        say "Koalaty needs herdr-core, which was not found: there is no 'hc' on PATH."
        say "Install it first: $HC_INSTALL"
    fi
    say "Koalaty runs the 'hc' it finds on PATH and starts the core when none is running."
    say "HC_SESSION and HC_SOCKET select the core, as they do for hc."
    say ""
    say "Start it with: koalaty"
}

main "$@"
