# ARGVUS Backup

Back up your files with [restic](https://restic.net/) and restore them, in a window (GTK 4) or in the terminal (Ratatui). Restic does the encryption and the deduplication; ARGVUS Backup adds presets, schedules, notifications, a history and the interfaces.

[![CI](https://github.com/argvus/argvus-backup/actions/workflows/ci.yml/badge.svg)](https://github.com/argvus/argvus-backup/actions/workflows/ci.yml)
[![Release](https://github.com/argvus/argvus-backup/actions/workflows/release.yml/badge.svg)](https://github.com/argvus/argvus-backup/actions/workflows/release.yml)
[![License](https://img.shields.io/badge/License-GPL--3.0-blue.svg)](LICENSE)

ARGVUS Backup is an independent project. It works without the ARGVUS desktop. When the `argvus` package is installed, `argvus backup` runs it too, and the window or terminal choice follows the ARGVUS Control Center.

## Features

- Five built-in presets (Full HOME, Essentials, Settings, Development, Keys and access) and your own presets, with included sources, exclusions and default exclusions (all of them can be switched off except the backup destination, which is always excluded).
- Destinations: a local folder, an external disk (an unplugged disk is detected and never initialized) and SFTP.
- The repository password is kept only in the Secret Service keyring and is passed to restic through its environment.
- Restore browses snapshots and files and restores into a new folder by default; overwriting the originals asks first, with **Cancel** focused.
- Retention, off by default, with a preview of what will be removed before it runs.
- Scheduling with systemd user timers (`argvus-backup@<preset>.timer`), missed runs caught up at the next start, and a check timer for overdue backups.
- Desktop notifications for failed, incomplete and overdue backups.
- A run history per preset, a lock per repository, and import and export of presets (an imported preset never carries a password).
- A GTK 4 window, a Ratatui terminal interface, a quick overlay (`argvus-backup quick`) and a command line for scripts.
- Interface strings in 18 locales.

## Architecture

The Rust workspace has four crates:

| Crate | Package | Role |
|---|---|---|
| `crates/core` | `argvus-backup-core` | Presets, configuration, paths, restic driver, destinations, exclusions, schedules, notifications, Secret Service access, history, locks, texts |
| `crates/gtk` | `argvus-backup-gtk` | The GTK 4 window and the quick overlay |
| `crates/tui` | `argvus-backup-tui` | The Ratatui terminal interface |
| `crates/main` | `argvus-backup` | The `argvus-backup` binary: interface choice and command line (clap) |

All interfaces run the same operations from `argvus-backup-core`, so they show the same data.

## Dependencies

Runtime (from the Arch Linux package): `restic`, `dbus`, `glib2`, `gtk4`, `gtk4-layer-shell`, `gcc-libs`, `glibc` and `hicolor-icon-theme`. Optional: `argvus` (the `argvus backup` command, the ARGVUS theme and language, and the terminal window of the terminal interface outside a terminal), `openssh` (SFTP destinations), and `gnome-keyring` or `kwallet` (a Secret Service provider that keeps the repository passwords).

Build time: `cargo` and `pkgconf`, and the Rust toolchain pinned in `rust-toolchain.toml`.

## Build

ARGVUS Backup uses the shared ARGVUS crates through relative paths (`../argvus/crates/...`). Check out the `argvus` repository next to this one:

```sh
cargo build --workspace --locked
```

See [DEVELOPMENT.md](DEVELOPMENT.md) for the checks, the local package and the release process.

## Installation

Build the local package and install it with pacman:

```sh
make install     # builds the local package and installs it with pacman
```

The package installs `/usr/lib/argvus/commands/backup` with the link `/usr/bin/argvus-backup`, the desktop entry `org.argvus.Backup.desktop` with its icons, the systemd user units and the interface catalogs under `/usr/share/argvus/i18n/`. Installing the package never writes to your home directory, and no timer is enabled until a preset is scheduled.

## Usage

Open the window or the terminal interface:

```sh
argvus-backup                # window, or the terminal interface when no display is available
argvus-backup --gui          # window
argvus-backup --tui          # terminal interface
argvus-backup quick          # quick overlay to start a backup
```

Without a flag, the interface is chosen in this order: the `--gui` or `--tui` flag; with ARGVUS installed, the choice in the ARGVUS Control Center (Appearance → Application Style → Application Interfaces → ARGVUS Backup, or `argvus control-center appearance backup`; the row appears only when `argvus-backup` is installed); without ARGVUS, the `interface` setting in `config.toml`; then the window when a display is available, otherwise the terminal interface.

The full user guide, with the keyboard shortcuts of both interfaces, is in [`docs/en/index.md`](docs/en/index.md). Other languages are in the folders under [`docs/`](docs/).

### Command line

| Command | Purpose |
|---|---|
| `argvus-backup presets [--json]` | List the presets |
| `argvus-backup run PRESET [--dry-run]` | Back up a preset now |
| `argvus-backup snapshots PRESET [--json]` | List the snapshots of a preset, newest first |
| `argvus-backup restore SNAPSHOT --target FOLDER [--preset PRESET] [--include PATH]... [--yes]` | Restore a snapshot, or part of it, into a folder |
| `argvus-backup status [--json] [--notify]` | Show the last backup and the next run of each preset |

Exit codes of `run` and `restore`: `0` success, `3` incomplete (a snapshot was saved, some files could not be read), `130` cancelled with Ctrl+C.

## Data location

Settings and presets live under the `argvus` configuration directory; the history lives under the state directory:

```text
~/.config/argvus/backup/                 (or $XDG_CONFIG_HOME/argvus/backup/)
├── config.toml                          settings, written only when you save them
└── presets/<id>.toml                    saved presets
~/.local/state/argvus/backup/history/    run history, one JSON Lines file per preset
```

Repository passwords are not stored there: they are in the Secret Service keyring. The schedule of each preset is a drop-in at `~/.config/systemd/user/argvus-backup@<id>.timer.d/schedule.conf`.

## Backups and restic

ARGVUS Backup has no backup format of its own. Each preset points to a restic repository at its destination. Deleting a preset never deletes its backups. Forgetting old snapshots (retention) runs only when you turn it on, and a manual run shows a preview first.

See the user guide for the presets, the destinations, the restore rules, the schedule and the troubleshooting.

## Development

See [DEVELOPMENT.md](DEVELOPMENT.md) for the crate layout, the tests, the translations and the release process. Contributions are described in [CONTRIBUTING.md](CONTRIBUTING.md).

## License

SPDX: `GPL-3.0-only`. See [LICENSE](LICENSE).
