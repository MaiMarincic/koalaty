# Packaging

How koalaty is built, released and installed.

| File | What it is for |
| --- | --- |
| `../.github/workflows/ci.yml` | every push to `main` and every pull request: fmt, the oldest Rust, clippy, tests, the scripts. On Linux the tests run against a real herdr-core, installed with its own installer at the version `HC_VERSION` names |
| `../.github/workflows/release.yml` | a tag `v<version>`: four binaries, checksums, provenance, the GitHub release |
| `../.github/workflows/docs.yml` | builds the guide in `docs/` and publishes it to GitHub Pages |
| `../install.sh` | installs a released binary to `~/.local/bin` |
| `../Makefile` | `make setup`, `make check`: the same checks on your machine |
| `package.sh` | packs a built binary as `koalaty-<version>-<target>.tar.gz` |
| `changelog-section.sh` | prints the notes of one version from `CHANGELOG.md` |
| `test-install.sh` | tests `install.sh` against a made-up release |
| `zig-stub.sh` | stands in for Zig where the code is only type-checked |
| `homebrew/koalaty.rb.in`, `homebrew/render.sh` | the Homebrew formula of a release |

## What a release holds

| Asset | System |
| --- | --- |
| `koalaty-<version>-x86_64-unknown-linux-musl.tar.gz` | Linux, x86_64 |
| `koalaty-<version>-aarch64-unknown-linux-musl.tar.gz` | Linux, arm64 |
| `koalaty-<version>-aarch64-apple-darwin.tar.gz` | macOS 13 or later, Apple silicon |
| `koalaty-<version>-x86_64-apple-darwin.tar.gz` | macOS 13 or later, Intel |
| `SHA256SUMS` | the sha256 of each archive |

An archive has one folder, `koalaty-<version>-<target>/`, with `koalaty`, `LICENSE`, `NOTICE`, `THIRD-PARTY-NOTICES`, `README.md`, `CHANGELOG.md` and `config.example.toml`. `THIRD-PARTY-NOTICES` has the licence texts of Ghostty, of the libraries that come with libghostty-vt and of the Cargo dependencies, all of which are compiled into the binary.

The Linux binaries are static and link musl. They need no libc of the system, so one binary runs on glibc distributions of any age, on Alpine and on NixOS. herdr-core ships `hc` the same way. A build against glibc would only start on systems with the glibc of the build machine or a newer one. The price is musl's slower memory allocator, which a terminal UI does not notice.

libghostty-vt is a static archive that `build.rs` builds with Zig. The release sets `GHOSTTY_CPU=baseline`, so it uses no CPU instruction that only the build machine has. The macOS binaries link only what macOS ships. They need macOS 13, because that is what Ghostty builds libghostty-vt for.

Each archive has a build provenance attestation. To check a download:

```sh
gh attestation verify koalaty-0.1.0-x86_64-unknown-linux-musl.tar.gz --repo MaiMarincic/koalaty
```

The binaries are not signed with an Apple certificate. A download with `curl`, which is what `install.sh` and Homebrew do, runs without a prompt. A download with a browser is quarantined by macOS and needs `xattr -d com.apple.quarantine koalaty` once.

## What has not run yet

All four builds were made on developers' machines with the settings of `release.yml`: Linux on x86_64 (arm64 cross-compiled), macOS on Apple silicon (Intel run under Rosetta). Each was packed, started and driven in a core session of its own: typing, a split, a tab, `doctor`, quitting. The Linux x86_64 archive was installed with `install.sh` on Alpine 3.20, Debian 10 and Ubuntu 18.04.

Nothing here has run on GitHub: the workflows themselves, the caches of `ci`, the attestation, the creation of the release, the Pages deployment, the push to the tap. No build was started on an Intel Mac.

So before the first tag, run the `release` workflow by hand from the Actions tab. It builds and packs all four and publishes nothing. Also look at the second run of `ci` on `main`: its `test` jobs should restore libghostty-vt from the cache and not build it again with Zig.

## Once, when the repository is public

1. **Actions.** Settings → Actions → General: allow actions. The workflows pin every action to a commit, so "Require actions to be pinned to a full-length commit SHA" can be turned on.
2. **Pages.** Settings → Pages → Source: "GitHub Actions". The `docs` workflow skips its `deploy` job while the repository is private. Then run the `docs` workflow once from the Actions tab, or push a change under `docs/`. The guide is served at `https://maimarincic.github.io/koalaty/`.
3. **Attestations.** Nothing to set. They work in public repositories only. In a private repository on a free plan the `publish` job fails at the attest step, so make the repository public before the first tag.
4. **Homebrew tap.** Optional, see below.

No secret is needed for CI, the docs or a release. The release uses the `GITHUB_TOKEN` of its run.

## Making a release

1. Set `version` in `Cargo.toml`, build once so `Cargo.lock` follows, and write the notes in `CHANGELOG.md` under `## [<version>] - <date>`.
2. Commit, push to `main` and wait for `ci` to pass.
3. Tag and push the tag:

   ```sh
   git tag v0.1.0
   git push origin v0.1.0
   ```

The `release` workflow stops before it builds when the tag and `Cargo.toml` disagree, when `Cargo.lock` has another version, when the tagged commit is not on `main`, when `CHANGELOG.md` has no notes for the version, or when the heading of the version still says `Unreleased` in place of the date. It then builds the four binaries, checks that each one runs and links nothing unexpected, and creates the release.

A tag with a `-`, such as `v0.2.0-rc.1`, becomes a prerelease. `install.sh` installs the latest release that is not a prerelease, and a prerelease only when its version is asked for.

To try the builds without a release, run the `release` workflow by hand from the Actions tab. It builds and packs, and keeps the archives as artifacts of the run for 7 days.

If a release went wrong, delete the release and the tag on GitHub, fix it, and tag again. Do not replace the assets of a release people may have installed: make a new version.

## install.sh

```sh
curl -fsSL https://raw.githubusercontent.com/MaiMarincic/koalaty/main/install.sh | sh
```

It reads `SHA256SUMS` of the release, downloads the archive for the system, checks its sha256 and copies `koalaty` to `~/.local/bin`. It does not use `sudo`. `--version 0.1.0` or `KOALATY_VERSION` installs that version, `--dir <folder>` or `KOALATY_INSTALL_DIR` picks the folder.

It starts the new binary with `--version` before it replaces an installed one. A binary that does not run on the system changes nothing.

When `koalaty` in the folder is a symbolic link, it stops and changes nothing. A build from source that links `~/.local/bin/koalaty` to `target/release/koalaty` is such a link, and replacing it with a file would silently end that. `--force` replaces the link, `--dir` installs elsewhere.

It also says whether `hc` is on PATH. Koalaty needs herdr-core: it runs the `hc` it finds on PATH and starts the core when none is running.

`sh packaging/test-install.sh` runs it against a made-up release in a temporary folder. `KOALATY_RELEASES_URL` points it at another place with the layout of GitHub's releases: `<url>/latest/download/SHA256SUMS` and `<url>/download/v<version>/<file>`.

## Homebrew tap

A tap is a repository named `homebrew-<something>` with the formula in `Formula/`.

1. Create the public repository `MaiMarincic/homebrew-koalaty`, with a README.
2. Create a fine-grained personal access token that can write "Contents" of that one repository.
3. In the koalaty repository, Settings → Secrets and variables → Actions:
   - variable `HOMEBREW_TAP` = `MaiMarincic/homebrew-koalaty`
   - secret `HOMEBREW_TAP_TOKEN` = the token

From then on each release that is not a prerelease pushes `Formula/koalaty.rb` to the tap, and this installs it:

```sh
brew install MaiMarincic/koalaty/koalaty
```

Without the variable the `homebrew` job is skipped. The formula of a release is also an artifact of its run, named `homebrew-formula`. To make it by hand:

```sh
gh release download v0.1.0 --repo MaiMarincic/koalaty --pattern SHA256SUMS
sh packaging/homebrew/render.sh 0.1.0 SHA256SUMS > koalaty.rb
```

The formula installs the released binary. It does not build from source.

## Not here yet

- crates.io: `cargo install koalaty` cannot work as the crate is today, because the Ghostty submodule is not part of a published crate.
- An AUR package and a Nix flake. Both can use the release archives.
