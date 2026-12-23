# Licence texts of what a binary contains beside the Cargo dependencies

`build.rs` builds libghostty-vt from the Ghostty submodule and links it statically. That library brings more than Ghostty's own code into the binary. Every binary also contains the Rust standard library and compiler runtime. The files here are the licence texts of those parts, copied from the sources Ghostty pins and from the Rust toolchain.

| File | Part |
| --- | --- |
| `Ghostty.txt` | Ghostty, the terminal emulator library. A copy of `vendor/ghostty/LICENSE` |
| `uucode*.txt` | uucode: grapheme and width tables, with its Unicode data and UTF-8 decoder |
| `Wuffs-*.txt` | Wuffs: pixel conversion for the kitty graphics protocol |
| `highway*.txt` | Highway: SIMD |
| `simdutf*.txt` | simdutf: UTF-8 decoding |
| `Zig.txt`, `musl.txt` | Zig's standard library and compiler runtime, and the musl routines in it |
| `Unicode.txt` | Unicode data |
| `Rust.txt` | the Rust standard library and compiler runtime, of Rust 1.100.1, the toolchain the releases are built with |

`scripts/third-party-notices.sh` joins them with the licences of the Cargo dependencies into `THIRD-PARTY-NOTICES`. When the Ghostty pin moves, check `vendor/ghostty/build.zig.zon` and `vendor/ghostty/pkg/*/build.zig.zon` for a changed version, and update the file and the list in the script.

`Rust.txt` is written by `scripts/rust-notices.py` from the toolchain's `COPYRIGHT-library.html` and the `LICENSE.txt` of compiler-builtins. When the releases move to another Rust version, write it again and change the version in the script's list:

```sh
scripts/rust-notices.py "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" compiler-builtins-LICENSE.txt 1.100.1 > licenses/Rust.txt
```
