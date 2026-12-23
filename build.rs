//! Builds libghostty-vt from the pinned Ghostty submodule with Zig 0.16.
//! Adapted from herdr-core's crates/ghostty-vt/build.rs (Apache-2.0).

use std::path::{Path, PathBuf};
use std::process::Command;

/// The Zig release line Ghostty's build needs.
const ZIG_SERIES: &str = "0.16";

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = manifest.join("vendor/ghostty");
    if !src.join("build.zig").is_file() {
        fail(&format!(
            "{} has no Ghostty source. It is a git submodule. Fetch it with:\n\n    git submodule update --init --depth 1",
            src.display()
        ));
    }
    let src = src.canonicalize().unwrap();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    for path in ["src", "build.zig", "build.zig.zon", "include"] {
        println!("cargo:rerun-if-changed={}", src.join(path).display());
    }
    println!("cargo:rerun-if-env-changed=ZIG");
    println!("cargo:rerun-if-env-changed=GHOSTTY_CPU");

    let zig = PathBuf::from(std::env::var("ZIG").unwrap_or_else(|_| "zig".into()));
    check_zig(&zig);
    let mut build = Command::new(&zig);
    build.current_dir(&src).args(["build", "-Demit-lib-vt", "-Doptimize=ReleaseFast"]);
    let (target, host) = (std::env::var("TARGET").unwrap(), std::env::var("HOST").unwrap());
    // Only the static library is linked. Ghostty builds the xcframework whenever it
    // finds xcodebuild, which fails with only the Command Line Tools installed.
    if target.contains("apple") {
        build.arg("-Demit-xcframework=false");
    }
    // Building for another target than this machine, such as the static musl
    // Linux release: Zig must build for it too.
    if target != host {
        build.arg(format!("-Dtarget={}", zig_target(&target)));
    }
    // A build for this machine uses every instruction its CPU has. A binary that
    // is copied to other machines must not: releases set GHOSTTY_CPU=baseline.
    if let Some(cpu) = std::env::var("GHOSTTY_CPU").ok().filter(|cpu| !cpu.is_empty()) {
        build.arg(format!("-Dcpu={cpu}"));
    }
    let status = build
        .arg("--prefix")
        .arg(out.join("zig-out"))
        .arg("--cache-dir")
        .arg(out.join("zig-cache"))
        .status()
        .unwrap_or_else(|e| fail(&format!("cannot run {}: {e}", zig.display())));
    if !status.success() {
        fail(&format!("zig build of libghostty-vt failed: {status}. Zig's own messages are above."));
    }

    // Keep only the static archive in the search path so the linker cannot pick the shared one.
    let lib = out.join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::copy(out.join("zig-out/lib/libghostty-vt.a"), lib.join("libghostty-vt.a")).unwrap();
    println!("cargo:rustc-link-search=native={}", lib.display());
    println!("cargo:rustc-link-lib=static=ghostty-vt");
}

/// Stops the build unless `zig` runs and is a Zig 0.16.
fn check_zig(zig: &Path) {
    let how = format!(
        "koalaty builds libghostty-vt with Zig {ZIG_SERIES}. Get it from https://ziglang.org/download/ or with \
         `make zig`,\nthen put it on PATH or name it:\n\n    ZIG=/path/to/zig cargo build"
    );
    let output = match Command::new(zig).arg("version").output() {
        Ok(output) => output,
        Err(e) if std::env::var_os("ZIG").is_some() => {
            fail(&format!("ZIG is set to {}, which cannot be run: {e}.\n{how}", zig.display()))
        }
        Err(e) => fail(&format!("Zig was not found: there is no `zig` on PATH and ZIG is not set ({e}).\n{how}")),
    };
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() || version.is_empty() {
        fail(&format!("`{} version` failed, so this is not a working Zig.\n{how}", zig.display()));
    }
    if !version.starts_with(&format!("{ZIG_SERIES}.")) {
        fail(&format!("{} is Zig {version}, which cannot build Ghostty.\n{how}", zig.display()));
    }
}

/// Cargo's target triple as Zig names it: `x86_64-unknown-linux-musl` ->
/// `x86_64-linux-musl`, `aarch64-apple-darwin` -> `aarch64-macos`.
fn zig_target(triple: &str) -> String {
    let arch = triple.split('-').next().unwrap_or("native");
    let os = if triple.contains("apple-darwin") {
        "macos"
    } else if triple.contains("linux") {
        "linux"
    } else {
        fail(&format!("koalaty builds for Linux and macOS. build.rs has no Zig target for {triple}."))
    };
    let abi = ["musl", "gnu"].into_iter().find(|abi| triple.ends_with(abi));
    abi.map_or(format!("{arch}-{os}"), |abi| format!("{arch}-{os}-{abi}"))
}

/// Prints why the build cannot go on and ends it, without a panic's backtrace note.
fn fail(message: &str) -> ! {
    eprintln!("\nerror: {message}\n");
    std::process::exit(1);
}
