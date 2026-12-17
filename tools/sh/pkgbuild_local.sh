#!/usr/bin/env bash
set -euo pipefail

# Builds the local Arch package from the working tree.
#
# A package built from the same inputs is not built again: like a repeated
# `cargo build`, a second `make build` without changes ends at once and keeps
# the package in build/dist. With --up-to-date the script only answers whether
# that package is current (exit 0) or must be built (exit 1), so the Makefile
# can skip `make check` as well. ARGVUS_FORCE_BUILD=1 (make build FORCE=1),
# MAKEPKG_FLAGS or extra makepkg arguments always build.

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd -- "$SCRIPT_DIR/../.." && pwd)"

BUILD_DIR="$ROOT_DIR/build"
ARTIFACTS_DIR="$BUILD_DIR/artifacts"
DIST_DIR="$BUILD_DIR/dist"
CARGO_TARGET_CACHE="$BUILD_DIR/cargo-target"

PKGBUILD_DIR="$ROOT_DIR/packaging/archlinux/pkgbuilds/local"
PKGBUILD="$PKGBUILD_DIR/PKGBUILD"

# Checkout of the argvus workspace whose crates the project may use as path
# dependencies (`../argvus/crates/...`).
SHARED_ROOT="$ROOT_DIR/../argvus"

# Paths of the checkout that are not package sources: they stay out of the
# source archive and of the input fingerprint.
EXCLUDED_PATHS=(
  './.git'
  './.release'
  './packages-repo'
  './build'
  './dist'
  './target'
  './tools'
  './argvus-src'
  './packaging/archlinux/pkgbuilds/local/src'
  './packaging/archlinux/pkgbuilds/local/pkg'
  './packaging/archlinux/pkgbuilds/local/PKGBUILD.local'
  './packaging/archlinux/pkgbuilds/local/*.pkg.tar*'
  './packaging/archlinux/pkgbuilds/local/*.tar.gz'
  './packaging/archlinux/pkgbuilds/remote/src'
  './packaging/archlinux/pkgbuilds/remote/pkg'
)

# Paths of the argvus checkout that its crates never compile in.
SHARED_EXCLUDED_PATHS=(
  './.git'
  './.release'
  './packages-repo'
  './build'
  './dist'
  './target'
  './tmp'
  './tools'
  './docs'
)

only_check=0
if [[ "${1:-}" == --up-to-date ]]; then
  only_check=1
  shift
fi

read -r pkgname pkgver <<<"$(bash -c 'source "$1"; printf "%s %s" "$pkgname" "$pkgver"' bash "$PKGBUILD")"

uses_shared_crates() {
  grep -qs '\.\./argvus/' "$ROOT_DIR/Cargo.toml"
}

# Prints the checksum of every file under $1, skipping the paths given next.
tree_digest() {
  local root="$1" path
  shift
  local -a prune=()
  for path in "$@"; do
    prune+=(-path "$path" -o)
  done
  unset 'prune[-1]'
  (
    cd -- "$root"
    find . \( "${prune[@]}" \) -prune -o -type f -print0 | LC_ALL=C sort -z | xargs -0 -r sha256sum
  )
}

# Prints a fingerprint of everything the package is built from: the project
# sources, the shared argvus crates, this script, the makepkg configuration
# (build flags), the Rust toolchain and the Cargo/Rust environment.
input_fingerprint() {
  {
    printf '== project\n'
    tree_digest "$ROOT_DIR" "${EXCLUDED_PATHS[@]}"
    if uses_shared_crates; then
      printf '== argvus\n'
      tree_digest "$SHARED_ROOT" "${SHARED_EXCLUDED_PATHS[@]}"
    fi
    printf '== build\n'
    sha256sum "${BASH_SOURCE[0]}"
    cat /etc/makepkg.conf /etc/makepkg.conf.d/*.conf \
      "${XDG_CONFIG_HOME:-$HOME/.config}/pacman/makepkg.conf" "$HOME/.makepkg.conf" 2>/dev/null || true
    (cd -- "$ROOT_DIR" && rustc -vV && cargo -V)
    env | LC_ALL=C sort | grep -E '^(CARGO|RUST)[A-Z0-9_]*=' || true
  } | sha256sum | cut -d ' ' -f 1
}

# Succeeds when the packages recorded in the stamp $2 exist and were built
# from the inputs $1, and prints them. They are touched, so the workspace
# `make build`, which removes packages a build did not renew, keeps them.
packages_are_current() {
  local fingerprint="$1" stamp="$2" recorded package
  local -a listed=()
  [[ -f "$stamp" ]] || return 1
  { IFS= read -r recorded && mapfile -t listed; } < "$stamp" || return 1
  [[ "$recorded" == "$fingerprint" ]] && (( ${#listed[@]} > 0 )) || return 1
  for package in "${listed[@]}"; do
    [[ -f "$DIST_DIR/$package" ]] || return 1
  done
  for package in "${listed[@]}"; do
    touch -- "$DIST_DIR/$package"
  done
  printf '  %s\n' "${listed[@]}"
}

if uses_shared_crates && [[ ! -f "$SHARED_ROOT/Cargo.toml" ]]; then
  printf 'error: argvus checkout not found beside %s\n' "$ROOT_DIR" >&2
  exit 1
fi

mkdir -p "$ARTIFACTS_DIR" "$DIST_DIR" "$CARGO_TARGET_CACHE"
stamp="$ARTIFACTS_DIR/${pkgname}-${pkgver}.inputs"
fingerprint="$(input_fingerprint)"
if [[ "${ARGVUS_FORCE_BUILD:-}" != 1 && -z "${MAKEPKG_FLAGS:-}" && $# -eq 0 ]] \
  && current="$(packages_are_current "$fingerprint" "$stamp")"; then
  printf '%s %s is up to date: nothing changed since the last build.\n' "$pkgname" "$pkgver"
  printf 'Packages kept in %s:\n%s\n' "$DIST_DIR" "$current"
  printf 'Run "make build FORCE=1" to build it again.\n'
  exit 0
fi
(( only_check == 0 )) || exit 1

build_dependencies="$(bash -c '
	source "$1"
	for dependency in "${makedepends[@]}" "${checkdepends[@]}"; do
		[[ -n "$dependency" ]] && printf "%s\n" "$dependency"
	done
' bash "$PKGBUILD")"
if [[ -n "$build_dependencies" ]]; then
	mapfile -t build_dependencies <<< "$build_dependencies"
	command -v pacman >/dev/null 2>&1 || {
		printf 'error: pacman is required to check build dependencies\n' >&2
		exit 1
	}
	if missing_dependencies="$(pacman -T "${build_dependencies[@]}")"; then
		:
	else
		pacman_status=$?
		if (( pacman_status == 127 )); then
			printf 'error: missing build/check dependencies for %s:\n%s\n' \
				"$pkgname" "$missing_dependencies" >&2
		else
			printf 'error: pacman could not check build dependencies for %s (exit %s)\n' \
				"$pkgname" "$pacman_status" >&2
		fi
		exit 1
	fi
fi

rm -f "$stamp"
find "$DIST_DIR" -maxdepth 1 -type f -name "${pkgname}-*.pkg.tar.*" -delete

archive="$ARTIFACTS_DIR/${pkgname}-${pkgver}.tar.gz"

echo "Creating local source archive: $archive"
tar -czf "$archive" \
  "${EXCLUDED_PATHS[@]/#/--exclude=}" \
  --transform "s#^\./#${pkgname}-${pkgver}/#" \
  -C "$ROOT_DIR" .

if [[ -n "${MAKEPKG_FLAGS:-}" ]]; then
  # shellcheck disable=SC2206
  flags=(${MAKEPKG_FLAGS})
else
  flags=(--nodeps --noconfirm --needed --cleanbuild --force --check)
fi

cd "$PKGBUILD_DIR"
export BUILDDIR="$ARTIFACTS_DIR"
export SRCDEST="$ARTIFACTS_DIR"
export PKGDEST="$DIST_DIR"

# Let Cargo track source changes in the checkout across package builds.
export ARGVUS_LOCAL_CARGO_ROOT="$ROOT_DIR"

{
  printf 'export CARGO_TARGET_DIR=%q\n' "$CARGO_TARGET_CACHE"
  cat "$PKGBUILD"
} > "$PKGBUILD_DIR/PKGBUILD.local"
trap 'rm -f "$PKGBUILD_DIR/PKGBUILD.local"' EXIT

sha256="$(sha256sum "$archive" | awk '{print $1}')"
sed -i "s/^sha256sums=.*/sha256sums=(\"${sha256}\")/" "$PKGBUILD_DIR/PKGBUILD.local"

makepkg -p PKGBUILD.local "${flags[@]}" "$@"

# Record the packages, with the inputs they were built from.
mapfile -t built < <(find "$DIST_DIR" -maxdepth 1 -type f -name "${pkgname}-*.pkg.tar.zst" -printf '%f\n' | LC_ALL=C sort)
if (( ${#built[@]} > 0 )); then
  printf '%s\n' "$fingerprint" "${built[@]}" > "$stamp.tmp"
  mv -f -- "$stamp.tmp" "$stamp"
fi

printf 'Packages created in %s:\n' "$DIST_DIR"
find "$DIST_DIR" -maxdepth 1 -type f -name "${pkgname}-*.pkg.tar.zst" -printf '  %f\n' | sort

printf 'Artifacts kept in %s:\n' "$ARTIFACTS_DIR"
find "$ARTIFACTS_DIR" -mindepth 1 -maxdepth 1 -printf '  %f\n' | sort
