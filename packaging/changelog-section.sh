#!/bin/sh
# Prints the section of CHANGELOG.md for one version, without its heading.
#
#   packaging/changelog-section.sh <version> [CHANGELOG.md]
#
# The heading is `## [0.1.0] - 2026-01-31`, `## 0.1.0` or `## v0.1.0`. The
# section ends at the next `## ` heading or at the link definitions at the end
# of the file. Fails when the version has no section, when the section is
# empty, and when its heading still says "Unreleased" where the date goes.
set -eu

if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
    echo "usage: packaging/changelog-section.sh <version> [CHANGELOG.md]" >&2
    exit 2
fi
version=${1#v}
file=${2:-CHANGELOG.md}

notes=$(awk -v version="$version" '
    /^## / {
        if (found) exit
        heading = $2
        gsub(/^\[|\]$/, "", heading)
        sub(/^v/, "", heading)
        if (heading == version) {
            found = 1
            if (tolower($0) ~ /unreleased/) print "\001unreleased"
        }
        next
    }
    found && /^\[[^]]+\]: / { exit }
    found { print }
' "$file")
case "$notes" in
    *"$(printf '\001')unreleased"*)
        echo "changelog-section.sh: the heading of $version in $file still says Unreleased. Put the release date there" >&2
        exit 1
        ;;
esac
# Drop the empty lines around the section.
notes=$(printf '%s\n' "$notes" | sed -e '/./,$!d')
if [ -z "$notes" ]; then
    echo "changelog-section.sh: $file has no notes under a '## [$version]' heading" >&2
    exit 1
fi
printf '%s\n' "$notes"
