.PHONY: help build package pkg rust-build release install install-package clean \
	validate lint-shell fmt fmt-check clippy test tests check audit deny machete changelog

.DEFAULT_GOAL := help

help:
	@echo "Available targets:"
	@echo "  make build           - validate and create the local Arch package (skipped when nothing changed)"
	@echo "  make build FORCE=1   - validate and build the package again even when nothing changed"
	@echo "  make rust-build      - build the Rust workspace in debug mode"
	@echo "  make release         - build the Rust workspace in release mode"
	@echo "  make package         - create the package in build/dist/"
	@echo "  make install         - install the locally built package (sudo pacman -U)"
	@echo "  make clean           - remove build/ and cargo outputs"
	@echo "  make validate        - validate scripts and PKGBUILD metadata"
	@echo "  make check           - run formatting, lint and Rust tests"
	@echo "  make changelog       - regenerate CHANGELOG.md with git-cliff"

lint-shell:
	@for root in tools packaging/archlinux/common src; do \
		if [ -d "$$root" ]; then \
			find "$$root" -type f -name '*.sh' -exec shellcheck -e SC1090 -e SC2034 -e SC2154 {} +; \
		fi; \
	done
	@for root in tools packaging/archlinux/common src; do \
		if [ -d "$$root" ]; then \
			find "$$root" -type f -name '*.sh' -exec bash -n {} +; \
		fi; \
	done
	@git diff --check
	@echo "Lint Shell OK"

fmt:
	@cargo fmt --all

fmt-check:
	@cargo fmt --all -- --check

clippy:
	@cargo clippy --workspace --all-targets --all-features -- -D warnings

test:
	@cargo test --workspace --locked

tests: test

audit:
	@cargo audit

deny:
	@cargo deny check

machete:
	@cargo machete

check: lint-shell fmt-check clippy test

rust-build:
	@cargo build --workspace --locked

release: check
	@cargo build --workspace --release --locked

# The package and its checks run only when the sources, the shared argvus
# crates, the build flags or the Rust toolchain changed since the last build;
# FORCE=1 always runs them.
package:
	@ARGVUS_FORCE_BUILD='$(FORCE)' tools/sh/pkgbuild_local.sh --up-to-date \
		|| { $(MAKE) --no-print-directory check && ARGVUS_FORCE_BUILD='$(FORCE)' tools/sh/pkgbuild_local.sh; }

pkg: package

build: package

install: package
	@sudo pacman -U build/dist/*.zst --overwrite="*" --noconfirm

install-package: install

validate:
	@sh tools/sh/sync-skeleton.sh --check
	@shellcheck tools/sh/pkgbuild_local.sh
	@cargo metadata --locked --no-deps --format-version 1 >/dev/null
	@cd packaging/archlinux/pkgbuilds/remote && makepkg -p PKGBUILD --printsrcinfo >/dev/null
	@cd packaging/archlinux/pkgbuilds/local && makepkg -p PKGBUILD --printsrcinfo >/dev/null
	@echo "Validation OK"

changelog:
	@git-cliff -o CHANGELOG.md

clean:
	@cargo clean
	@rm -rf build/
