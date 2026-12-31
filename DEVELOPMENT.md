# Development

Guide for developers who build, test and package ARGVUS Backup (part of the [ARGVUS](https://github.com/argvus) organization).

## Layout

```text
crates/
  core/    argvus-backup-core: presets, configuration, paths, the restic driver
           (restic.rs), destinations and mounts (destination.rs, mounts.rs),
           exclusions (exclude.rs), schedules (schedule.rs), notifications
           (notify.rs), Secret Service access (secret.rs), history (history.rs),
           repository locks (lock.rs), the ARGVUS interface preference
           (desktop.rs), job and task control (job.rs, tasks.rs), the engine
           (engine.rs), texts (texts.rs)
  gtk/     argvus-backup-gtk: GTK 4 window (window.rs, widgets.rs, dialogs.rs)
           and the quick overlay (quick.rs)
  tui/     argvus-backup-tui: Ratatui interface (app.rs state and keys,
           draw.rs rendering, hints.rs footer hints)
  main/    argvus-backup: binary, clap command line (main.rs), the commands and
           the choice of interface (commands.rs), Ctrl+C handling (interrupt.rs)
packaging/
  archlinux/
    pkgbuilds/
      local/   PKGBUILD for local builds (from the working tree)
      remote/  PKGBUILD for release builds (from a version tag)
    src/       package-owned files: desktop entry, icons, the systemd user units
               and the i18n catalogs (usr/share/argvus/i18n/<locale>/backup.json)
tools/sh/      source archive and makepkg driver (pkgbuild_local.sh)
hooks/         optional git hooks (see hooks/README.md)
```

The package installs `/usr/lib/argvus/commands/backup` with the link `/usr/bin/argvus-backup`, the desktop entry `org.argvus.Backup.desktop`, the icons `org.argvus.Backup` (scalable, light and symbolic variants), the systemd user units under `/usr/lib/systemd/user/` and the catalogs under `/usr/share/argvus/i18n/`. It does not install a service that starts by itself: a timer is enabled only when a preset is scheduled.

## Dependency strategy

- The shared ARGVUS crates are path dependencies on `../argvus/crates/...`: `argvus-i18n-core` (as `argvus-i18n`), `argvus-theme`, `argvus-theme-selector` and `argvus-tui`. A checkout of the `argvus` repository must sit next to this one.
- `Cargo.lock` is committed. Builds and tests use `--locked`.
- The toolchain is pinned in `rust-toolchain.toml` (with `clippy` and `rustfmt`).
- restic is not linked: the program runs the `restic` binary, which the package depends on. The restic integration test needs that binary and is skipped, with a message, when it is missing.
- The runtime dependencies of the package are `restic`, `dbus`, `glib2`, `gtk4`, `gtk4-layer-shell`, `gcc-libs`, `glibc` and `hicolor-icon-theme`. `argvus` is an optional dependency (`optdepends`), so ARGVUS Backup does not require the ARGVUS desktop.

## Requirements

- Arch Linux with `base-devel`, `cargo`, `git`, `make` and `shellcheck`.
- `restic`, for the integration test and for running backups.
- The `argvus` repository checked out next to this one (see above).
- Optional tools: `cargo-audit`, `cargo-deny` and `cargo-machete` (for `make audit`, `make deny` and `make machete`), `namcap` for package linting, and `git-cliff` for `make changelog`.

```sh
sudo pacman -S --needed base-devel cargo git make restic shellcheck
```

## Build and check

```sh
cargo build --workspace --locked   # debug build (make rust-build)
make release                       # release build, after make check
make check                         # shell lint, rustfmt check, clippy, tests
```

`.cargo/config.toml` sets `ARGVUS_I18N_DIR` to `packaging/archlinux/src/usr/share/argvus/i18n` (relative to the repository). `cargo run` and `cargo test` therefore read the catalogs of this tree before the package is installed. A value already set in the environment wins.

```sh
cargo run -p argvus-backup -- --tui
```

Individual Makefile targets:

| Target | Purpose |
|---|---|
| `make rust-build` | Debug build of the workspace |
| `make release` | Release build (runs `make check` first) |
| `make check` | `lint-shell`, `fmt-check`, `clippy` (with `-D warnings`) and `test` |
| `make lint-shell` | shellcheck and `bash -n` on the shell scripts, and `git diff --check` |
| `make fmt`, `make fmt-check` | Format the code, or check the formatting |
| `make clippy`, `make test` | Clippy with all targets, or the workspace tests (`tests` is an alias of `test`) |
| `make audit`, `make deny`, `make machete` | Security advisories, licenses and sources, unused dependencies |
| `make validate` | Skeleton sync check, shellcheck, `cargo metadata --locked`, `makepkg --printsrcinfo` for both PKGBUILDs |
| `make package` (also `make pkg`, `make build`) | The local package in `build/dist/`. `make check` runs first unless the package is up to date (nothing changed since the last build) |
| `make build FORCE=1` | Run the checks and build the package again even when nothing changed |
| `make install` | Install the local package with `sudo pacman -U` |
| `make changelog` | Regenerate `CHANGELOG.md` with git-cliff |
| `make clean` | Remove `build/` and the Cargo outputs |

## Tests

The tests live next to the code they check:

- Unit tests inside `crates/*/src/` (for example paths, configuration, exclusions, schedules and the texts).
- `crates/core/tests/engine.rs`: the engine with a scripted restic, an in-memory keyring and a sandboxed HOME.
- `crates/core/tests/restic_real.rs`: an end-to-end run with the real restic in a temporary folder (skipped when restic is missing).
- `crates/core/tests/catalogs.rs`: the catalogs pass `argvus i18n validate`, and every key the code uses is in the English catalog.
- `crates/main/tests/cli.rs`: the command line.
- `crates/tui/tests/app.rs`: the terminal interface behavior.

Run them all with `make test`, or a single crate with `cargo test -p argvus-backup-core`. The tests use temporary folders only; none of them touches the real HOME, keyring or a real repository.

## Files and the on-disk format

- Presets are versioned TOML files, `presets/<id>.toml`, with `PRESET_VERSION` in `crates/core/src/preset.rs`. A preset never holds a password: a file with a password-like key is refused on import.
- The configuration is `config.toml` (`interface`, `notifications`, `selected_preset`). It is written only when the user saves the settings.
- The history is one JSON Lines file per preset under `$XDG_STATE_HOME/argvus/backup/history/`. A line that cannot be read is skipped.
- The locks are `flock(2)` files named after the repository, under `$XDG_RUNTIME_DIR/argvus-backup/` (or the state directory without `XDG_RUNTIME_DIR`).
- Writes of the configuration and presets go through `atomic.rs`.

## Scheduling

`crates/core/src/schedule.rs` writes the drop-in `argvus-backup@<preset>.timer.d/schedule.conf` with `OnCalendar=` and runs `systemctl --user enable --now` on the timer. The check timer `argvus-backup-check.timer` is enabled while at least one preset is scheduled. The units live in `packaging/archlinux/src/usr/lib/systemd/user/`; the service runs `argvus-backup run <preset> --scheduled`, which applies the retention only when the preset has it turned on and notifies on failure.

## Translations

The interface strings are in `packaging/archlinux/src/usr/share/argvus/i18n/<locale>/backup.json`, one catalog per locale. The locales are `ar`, `bn-BD`, `de-DE`, `en-US` (canonical fallback), `es-ES`, `fr-FR`, `hi-IN`, `id-ID`, `it-IT`, `ja-JP`, `ko-KR`, `pt-BR`, `pt-PT`, `ru-RU`, `tr-TR`, `ur-PK`, `vi-VN` and `zh-CN`. `crates/core/tests/catalogs.rs` checks that every key the code uses exists in `en-US`. Add or change a key in every catalog in the same change.

## Documentation

- The user guide is `docs/<locale>/index.md`, one page per language, in the 18 locale folders listed above. Every language page must describe the same behavior as the English page.
- Whenever user-visible behavior, configuration, commands, paths or shortcuts change, update every language folder in the same change.
- The README and this file describe the project for users and contributors; keep them in step with the code.

## E2E tips

- Use a scratch configuration root so that the real data is never touched: `XDG_CONFIG_HOME` and `XDG_STATE_HOME` must be absolute paths, so `XDG_CONFIG_HOME=/some/scratch/dir argvus-backup presets` reads `/some/scratch/dir/argvus/backup/`. Keep scratch directories outside the project tree.
- A scratch repository is a local folder: create a preset whose destination is that folder, then run it with `argvus-backup run <preset> --dry-run` before a real run.
- The window needs a display (`WAYLAND_DISPLAY` or `DISPLAY`). `argvus-backup --gui` opens the window directly, whatever the `interface` setting says.
- The terminal interface needs a real terminal, or it opens one through `argvus tui-terminal`.
- The preference shared with ARGVUS is read and written in `crates/core/src/desktop.rs` through `argvus config get/set`, at the pointer `/appearance/application_interfaces/backup`. The selected `gui` or `tui` interface applies in either ARGVUS window mode; the window mode does not override it. `Config::load_with_desktop` and `Config::toggle_interface` in `crates/core/src/config.rs` use it. Tests use `Config::default()`, which never calls `argvus`.
- The quick overlay needs layer-shell to appear as an overlay; without it, the window is a normal small window.

## Changelog and release

`CHANGELOG.md` is generated from Conventional Commits with git-cliff (`make changelog`, which runs `git-cliff -o CHANGELOG.md` with `cliff.toml`). Generate it before tagging a release, commit the result, then tag.

```sh
make changelog
git add CHANGELOG.md
git commit -m "docs(changelog): update for v0.1.0"
git tag v0.1.0
git push origin v0.1.0
```

The version is `0.1.0` in `Cargo.toml` and in both PKGBUILDs (`pkgver`); keep them in step before tagging. Pushing a tag `v*` starts `.github/workflows/release.yml`, which builds the package from the `remote` PKGBUILD. That PKGBUILD downloads the pinned `argvus` commit (`_argvus_commit`) for the shared crates. The workflow validates the package, lints it with namcap, writes `SHA256SUMS`, uploads the package as a run artifact, creates a GitHub release for the tag, and then sends a publish request to the `orbitbits/packaging` repository. The workflow can also be started by hand with an existing `v*` tag. Read the workflow file for the exact steps.

## Packaging notes

- Both PKGBUILDs install the binary with `install -Dm755` and the package files with `install -Dm644`. `package()` never calls `make install` and never writes to `$HOME`.
- The local PKGBUILD builds from the working tree and reads the shared crates from `../argvus`; the remote PKGBUILD downloads the pinned `argvus` commit.
- `sha256sums` stays empty in the repository: the checksum is computed at build time.
- The local driver (`tools/sh/pkgbuild_local.sh`) passes `--nodeps` to `makepkg` and checks `makedepends` and `checkdepends` with `pacman -T`. It never installs dependencies.

## GitLab CI

`.gitlab-ci.yml` includes `ci/gitlab/arch-package.yml` from the GitLab project `orbitbits/packaging` (branch `main`). It sets only the inputs that differ from the defaults, such as `pkgbuild_dir` and `validate_command`.

- Merge request: `validate` runs `validate_command` as an unprivileged user, and `spellcheck` runs cspell on the changed files.
- Push to the default branch: the same two jobs are manual, to save GitLab compute minutes.
- Tag `v*`: `package` runs `make validate`, builds the Arch package, writes `SHA256SUMS` and keeps the artifact for one day. `release` creates the GitLab release. `publish` asks `orbitbits/packaging` to publish the package.

If the PKGBUILD names ARGVUS sources as GitHub archives, `package` creates them from the GitLab clones with `git archive`, so the PKGBUILD does not change. No secret is needed: `publish` uses `CI_JOB_TOKEN`.

GitLab and GitHub are independent. Push a tag to each platform to release there. Each platform builds its own copy, so the files of one version can differ. Configure only one of the two repositories as a package source.
