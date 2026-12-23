# One command each for what CI runs. `make help` lists them.
#
# Zig 0.16 builds libghostty-vt (see build.rs). It is taken from ZIG when set,
# else from .scratch/zig, where `make zig` puts it, else from PATH.
#
#   make setup    once: the Ghostty submodule and Zig 0.16
#   make check    fmt, clippy, tests
#
# Another cargo or toolchain: make test CARGO='cargo +stable'

CARGO ?= cargo
ZIG_VERSION := 0.16.0

uname_s := $(shell uname -s)
uname_m := $(shell uname -m)
zig_os := $(if $(filter Darwin,$(uname_s)),macos,linux)
zig_arch := $(if $(filter arm64 aarch64,$(uname_m)),aarch64,x86_64)
zig_name := zig-$(zig_arch)-$(zig_os)-$(ZIG_VERSION)
zig_dir := .scratch/zig
zig_tarball := $(zig_dir)/$(zig_name).tar.xz
zig_local := $(CURDIR)/$(zig_dir)/$(zig_name)/zig

# sha256 of https://ziglang.org/download/$(ZIG_VERSION)/$(zig_name).tar.xz
zig_sha256_x86_64-linux := 70e49664a74374b48b51e6f3fdfbf437f6395d42509050588bd49abe52ba3d00
zig_sha256_aarch64-linux := ea4b09bfb22ec6f6c6ceac57ab63efb6b46e17ab08d21f69f3a48b38e1534f17
zig_sha256_x86_64-macos := 0387557ed1877bc6a2e1802c8391953baddba76081876301c522f52977b52ba7
zig_sha256_aarch64-macos := b23d70deaa879b5c2d486ed3316f7eaa53e84acf6fc9cc747de152450d401489
zig_sha256 := $(zig_sha256_$(zig_arch)-$(zig_os))

ifndef ZIG
ifneq ($(wildcard $(zig_local)),)
ZIG := $(zig_local)
endif
endif
ifdef ZIG
export ZIG
endif

.DEFAULT_GOAL := help
.PHONY: help setup submodule zig build release test fmt fmt-check clippy lint check docs scripts

help: ## list the targets
	@awk -F ':.*## ' '/^[a-z-]+:.*## / { printf "  %-10s %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

setup: submodule zig ## once: the Ghostty submodule and Zig 0.16

submodule: ## fetch vendor/ghostty
	git submodule update --init --depth 1

zig: ## download Zig 0.16 to .scratch/zig, unless ZIG is set or it is there
ifdef ZIG
	@echo "using Zig at $(ZIG)"
else
	@mkdir -p $(zig_dir)
	curl -fsSL -o $(zig_tarball) https://ziglang.org/download/$(ZIG_VERSION)/$(zig_name).tar.xz
	@got=$$( (sha256sum $(zig_tarball) 2>/dev/null || shasum -a 256 $(zig_tarball)) | cut -d ' ' -f 1); \
	[ "$$got" = "$(zig_sha256)" ] || { echo "checksum mismatch for $(zig_tarball): $$got"; exit 1; }
	tar -xJf $(zig_tarball) -C $(zig_dir)
	@rm -f $(zig_tarball)
	@echo "Zig $(ZIG_VERSION) is at $(zig_local)"
endif

build: ## debug build
	$(CARGO) build --locked

release: ## optimized build, target/release/koalaty
	$(CARGO) build --locked --release

test: ## run the tests
	$(CARGO) test --locked

fmt: ## format the code
	$(CARGO) fmt --all

fmt-check: ## fail when the code is not formatted
	$(CARGO) fmt --all -- --check

clippy: ## clippy, warnings are errors
	$(CARGO) clippy --locked --all-targets -- -D warnings

lint: fmt-check clippy ## fmt-check and clippy

check: lint test ## lint and test: the main checks of CI

docs: ## build the guide to docs/book (needs mdbook)
	mdbook build docs

scripts: ## shellcheck the scripts and test install.sh (needs shellcheck)
	shellcheck install.sh packaging/*.sh packaging/homebrew/*.sh
	sh packaging/test-install.sh
