#!/usr/bin/env python3
"""Writes licenses/Rust.txt: the notices of the Rust standard library and
compiler runtime, which are linked into every binary.

    scripts/rust-notices.py <COPYRIGHT-library.html> <compiler-builtins LICENSE.txt> <version>

The first file comes with the toolchain, in share/doc/rust of
`rustc --print sysroot`. The second is library/compiler-builtins/LICENSE.txt
of https://github.com/rust-lang/rust at the tag of that version.
"""
import sys
from html.parser import HTMLParser

BLOCK = {"p", "div", "h1", "h2", "h3", "h4", "li", "ul", "ol", "pre", "details", "summary", "br", "tr", "table"}
SKIP = {"style", "script", "head"}


class Text(HTMLParser):
    def __init__(self):
        super().__init__()
        self.out = []
        self.skip = 0
        self.pre = 0

    def handle_starttag(self, tag, attrs):
        if tag in SKIP:
            self.skip += 1
        if tag == "pre":
            self.pre += 1
        if tag in BLOCK:
            self.out.append("\n")
        if tag == "li":
            self.out.append("* ")

    def handle_endtag(self, tag):
        if tag in SKIP:
            self.skip -= 1
        if tag == "pre":
            self.pre -= 1
        if tag in BLOCK:
            self.out.append("\n")

    def handle_data(self, data):
        if self.skip:
            return
        self.out.append(data if self.pre else " ".join(data.split()) + (" " if data[-1:].isspace() else ""))


def main():
    page, builtins, version = sys.argv[1:4]
    parser = Text()
    parser.feed(open(page, encoding="utf-8").read())
    lines, blank = [], False
    for line in "".join(parser.out).split("\n"):
        line = line.rstrip()
        if not line.strip():
            blank = True
            continue
        if blank and lines:
            lines.append("")
        blank = False
        lines.append(line)
    print(f"Rust {version} standard library notices (COPYRIGHT-library.html of the toolchain, converted to text).")
    print(f"Source: https://doc.rust-lang.org/{version}/COPYRIGHT-library.html")
    print()
    print("\n".join(lines))
    print()
    print("=" * 70)
    print(f"Rust {version} compiler-builtins, the compiler runtime (library/compiler-builtins/LICENSE.txt).")
    print(f"Source: https://github.com/rust-lang/rust/blob/{version}/library/compiler-builtins/LICENSE.txt")
    print()
    print(open(builtins, encoding="utf-8").read().rstrip())


main()
