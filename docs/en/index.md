---
title: ARGVUS Backup
description: Back up your files with restic and restore them, in a window or in the terminal.
---

# ARGVUS Backup

ARGVUS Backup backs up the files you choose and restores them when you need them. It uses [restic](https://restic.net/) as its engine: restic does the encryption and the deduplication, so ARGVUS Backup has no backup format of its own. It has a window (GTK 4), a terminal interface (Ratatui) and a quick overlay, and they all show the same presets and the same backups.

ARGVUS Backup is an independent project. It works without the ARGVUS desktop. When the `argvus` package is installed, `argvus backup` runs it too, and the window or terminal choice follows the ARGVUS Control Center.

```bash
argvus-backup                  # window, or the terminal interface when no display is available
argvus-backup --gui            # window
argvus-backup --tui            # terminal interface
argvus-backup quick            # small overlay to start a backup
argvus-backup presets          # list the presets
argvus-backup run home         # back up the preset "home" now
argvus-backup status           # last backup and next run of each preset
```

## Presets

A **preset** says what to back up, where to keep it, when to run it and how long to keep the old copies. ARGVUS Backup has five built-in presets:

| Preset | What it includes |
|---|---|
| Full HOME | Your whole home folder |
| Essentials | Documents, Pictures, Videos and Music |
| Settings | `~/.config`, `~/.local/share` and your dotfiles |
| Development | `~/Projects`, without `target` and `node_modules` folders |
| Keys and access | `~/.ssh` and `~/.gnupg` |

A built-in preset is listed until you save it. Saving or duplicating it writes a file in your configuration; a saved preset with the same id replaces the built-in one. A built-in preset cannot be deleted: duplicate it to make your own. **Deleting a preset never deletes its backups**; they stay in the repository.

In the preset editor you set:

- **Included**: folders and sources such as `~/folder`, `/path`, `home`, `dotfiles` or `xdg:documents`.
- **Excluded**: patterns such as `*.tmp`, `~/Videos/raw` or `node_modules`.
- **Default exclusions**: switches for the exclusions listed below.
- **Destination**, **Schedule** and **Retention**.

The default exclusions are: `~/.cache`, the desktop trash, `node_modules` folders, Rust `target` folders, Steam game libraries (`steamapps`), FUSE mounts such as the ARGVUS Connect drive, and the backup destination itself when it sits inside a backed-up folder. Each one except the backup destination can be switched off for a single preset; the destination is always excluded, so a repository never backs itself up. The editor measures the size of a preset when you ask it to (Enter in the terminal interface), so you can see what a run will read.

## Destinations

A preset's destination holds a restic repository. There are two kinds:

- **Folder or external disk**: a local folder. For a folder on an external disk, ARGVUS Backup records the file system of that disk when you choose the destination, and each run checks that the same disk is mounted there. When the disk is not connected, the preset shows "Disk not connected", and the run stops. A repository is never created on the wrong disk.
- **Server (SFTP)**: `user@server:/folder`, or `user@server:2222:/folder` with a port. ARGVUS Backup runs `ssh` in batch mode, which never asks a question. The SSH key must be loaded in `ssh-agent` beforehand, and the server's host key must already be known. Otherwise the run fails at once.

When the sources and the destination are on the same disk, ARGVUS Backup warns you, because a copy on that disk is lost together with the original if the disk fails.

Before a destination is used, ARGVUS Backup measures the preset (the measurement can be cancelled) and shows the estimated size and number of files of the first backup, the free space at the destination and any warnings. It warns when the first backup does not fit, and when the destination is on the same disk as the files. The same-disk warning is repeated when you create a repository, and `run` on the command line only prints it, so scheduled backups keep working. The free space of an SFTP server, or of a disk that is not connected, is unknown. The destination is used only after you choose **Use this destination**; while a warning is shown, **Cancel** has the focus. The size is an upper estimate for the first backup; later backups store only what changed.

A local destination that is one of the folders to back up, or contains one, is refused when you save the preset, create the repository and run a backup. A repository already in such a place can still be read and restored.

## Repository password

Creating a repository asks for a password twice and then warns: the password encrypts every backup, and if you lose it, nobody can recover the backups, not ARGVUS and not restic. Write it down somewhere safe.

- The password is stored only in the **Secret Service** (your keyring, for example GNOME Keyring or KWallet), and it is passed to restic through its environment.
- It never appears in a preset file, in `config.toml`, in the history, in a log or in a command line.
- Presets that use the same repository share its password.
- If the Secret Service cannot be reached, ARGVUS Backup cannot read the password, and the repository is shown as not set up.

Connecting to a repository that already exists asks for its password in the same way.

## Backing up

Start a backup with **Ctrl+R** in the window, `r` on the Overview page of the terminal interface, Enter in the quick overlay, or from the command line:

```bash
argvus-backup run home                # back up now
argvus-backup run home --dry-run      # read everything and report, store nothing
```

A dry run is not recorded in the history. While a backup runs, the window and the terminal interface show its progress, and `s` in the terminal interface asks to stop it. On the command line, Ctrl+C stops it.

Each run ends with one of these results:

- **Success**: every file was saved.
- **Incomplete**: a snapshot was saved, but some files could not be read. The command line exits with code 3, and a notification is sent.
- **Cancelled**: you stopped the run. The command line exits with code 130.
- **Failed**: the run did not finish. A notification is sent.

Two operations on the same repository cannot run at the same time. A backup, a restore or a retention run from another window, the terminal interface, the quick overlay or the timer is refused while another one holds the repository.

## Restore

Restore browses the snapshots of a preset: pick a snapshot, go into its folders, mark the files you want, then restore the marked items or everything. The restore target is one of these:

- **Into a new folder** (the default): the files go to a new folder in your home directory, named `Restored` followed by the date and time. You can change the folder. Your current files are not touched.
- **Over the original files**: the backup version replaces the files in their place. Files changed since the snapshot are replaced, and this cannot be undone. ARGVUS Backup asks first, and **Cancel** has the focus.

Restore from the command line:

```bash
argvus-backup restore latest --target ~/Restored --include /home/me/Documents/report.odt
argvus-backup restore 4f2a9c1b --target /          # over the original files, asks first
```

The snapshot can be an id, a short id or `latest`. `--preset` limits the search to one preset; without it, ARGVUS Backup searches all of them. `--include` restores only that path, and you can repeat it. `--target /` restores over the original files and asks before it does. Use `--yes` to skip the question. A new or empty folder is the advised target, as the command line help says.

## Retention

Retention decides how many old snapshots to keep. It is **off by default**, so nothing is removed unless you turn it on. When it is on, the defaults keep 7 daily, 4 weekly and 6 monthly snapshots, and you can change each number. At least one number must be above zero.

When you run retention yourself, ARGVUS Backup first shows a **preview** of the snapshots it would remove and keep, and it asks before it removes anything. A scheduled backup applies retention after a successful run, without a preview, and only when retention is on for that preset.

## Scheduling

A preset can run on a schedule: daily at 03:00, weekly on Sunday at 03:00, every hour, or a custom calendar expression of systemd, such as `Mon..Fri 18:00`.

Schedules use **systemd user timers**; no root access is needed:

- Each scheduled preset has a timer, `argvus-backup@<preset>.timer`, with `Persistent=true`. A run that was missed while the computer was off happens at the next start. Each run has a random delay of up to five minutes.
- The schedule itself is a drop-in file, `$XDG_CONFIG_HOME/systemd/user/argvus-backup@<preset>.timer.d/schedule.conf`, written when you save the schedule. The package itself writes nothing to your home directory.
- Scheduled backups run with a low CPU priority and idle disk priority, so they do not slow the session down.
- The check timer, `argvus-backup-check.timer`, runs `argvus-backup status --notify` ten minutes after the user manager starts and then every six hours. It is enabled while at least one preset is scheduled. It warns about overdue backups: a scheduled preset whose last successful backup is older than one interval of its schedule, plus a margin of two hours.

ARGVUS Backup sends a desktop notification when a scheduled or manual run **fails**, when it is **incomplete**, or when a scheduled backup is **overdue**. Successful runs are quiet; their result is in the history. Turn notifications off in **Settings** if you do not want them.

An imported preset never starts a schedule by itself: its schedule stays off until you turn it on.

## Importing and exporting presets

To **export** a preset, use `e` in the terminal interface (the suggested file is `~/<id>.toml`) or **Export** in the window. The export is a plain TOML file with the preset's sources, exclusions, destination and schedule.

To **import** a preset, use `i` in the terminal interface or **Import** in the window. ARGVUS Backup reads and checks the file, then shows a preview with the name, the sources and the destination. Nothing is saved until you confirm. If a preset with the same id exists, the imported one gets a new id. The import never carries a password: a file that contains a password-like key is refused.

## History

Every backup and restore is recorded, whatever its result. The history is kept in `$XDG_STATE_HOME/argvus/backup/history/`, with one file per preset (`<preset>.jsonl`). Dry runs are not recorded. In the **History** page, pick a run to see its start time, duration, outcome, the number of files and their size, the snapshot and any errors.

## Window

The window has five pages: **Overview**, **Presets**, **Restore**, **History** and **Settings**. The Overview shows the selected preset with its destination, the state of its repository, its last backup, its next backup and the storage used. Its **Estimated size** line is measured in the background and shows the free space at the destination; before the first successful backup it warns when the size does not fit. While the size is measured it shows **Measuring…**, or the size of the last successful backup. A preset without a destination also shows it, to help you choose a disk.

| Key | Action |
|---|---|
| Alt + 1 to 5 | Switch to the page with that number |
| Ctrl+R | Start a backup of the selected preset |
| Ctrl+S | Save the preset being edited |
| Esc | Go back; on the Overview page, close the window |
| Ctrl+Q | Close the window |

Closing the window while a long operation runs asks first and stops the operation before it closes.

## Terminal interface

Start it with `argvus-backup --tui`. It has the same five pages; switch between them with Tab, Shift+Tab or the keys 1 to 5.

| Key | Action |
|---|---|
| ↑ ↓, j k | Move the selection |
| Home, End, PageUp, PageDown | Go to the first or last row, or move ten rows |
| Enter | Activate the selected row |
| Esc | Go back |
| ? | Show all keys |
| q, Ctrl+C | Quit |
| r | Overview: start a backup |
| s | Stop the running backup (asks first) |
| u | Presets: use the selected preset on the Overview page |
| n | Presets: new preset |
| c | Presets: duplicate the selected preset |
| r | Presets: rename the selected preset |
| d | Presets: delete a saved preset (asks first); in the editor, remove the selected item |
| e | Presets: export the selected preset |
| i | Presets: import a preset file |
| Space | Restore: mark or unmark an item |
| r | Restore: restore the marked items, or the selected one |
| a | Restore: restore everything in the snapshot |
| l | Restore: reload the snapshots |
| Backspace, Left | Restore: go up one folder |
| Ctrl+S | Editor: save the preset |

Enter on a row of the History page shows the details of that run.

## Quick overlay

`argvus-backup quick` opens a small overlay, also available as the desktop action **Quick backup**. It lists the presets that have a destination, with the state of each repository. Choose one with the arrow keys and press Enter: the backup starts and its progress is shown. Esc closes the overlay; while a backup runs, the first Esc asks to stop it and a second Esc stops it. Closing the overlay stops a backup that it started. Under a Wayland compositor with layer-shell support, the overlay floats over the desktop; otherwise it is a small normal window.

## Choosing the interface

Without a flag, `argvus-backup` chooses the interface in this order:

1. The `--gui` or `--tui` flag.
2. With ARGVUS installed, the choice made in the ARGVUS Control Center: Appearance → Application Style → Application Interfaces → ARGVUS Backup (or `argvus control-center appearance backup`).
3. Without ARGVUS, the `interface` setting in `config.toml` (`gui` or `tui`).
4. The window when a display is available (`WAYLAND_DISPLAY` or `DISPLAY`), otherwise the terminal interface.

With ARGVUS installed, the choice is shared with the Control Center, and the **Settings** page says so. With ARGVUS in Floating Windows mode, the window opens instead of the terminal interface. When the terminal interface is started outside a terminal, for example from the application menu, ARGVUS Backup opens a terminal window for it through `argvus tui-terminal`; that needs the `argvus` package.

### One window

Each interface opens only once. When the window is already open, starting it again (`argvus-backup` or `argvus-backup --gui`) focuses that window, and Hyprland switches to the workspace where it is. The terminal interface works the same way when its terminal window is already open. A start lock in `$XDG_RUNTIME_DIR` also stops two quick starts from opening two terminal windows. Outside Hyprland, ARGVUS cannot find or focus an open window: the window then relies on GApplication, which raises the open one, and the lock only covers the moment the terminal window starts. A terminal interface started inside a terminal you already have always runs in that terminal. The quick overlay keeps its own identity and is not affected.

## Settings

Open **Settings** from its page in the window or the terminal interface. The settings are saved to `config.toml` only when you save them:

- **Interface**: the window or the terminal interface, used when no flag is given. It is shown as shared with ARGVUS when ARGVUS controls it.
- **Notifications**: whether failed, incomplete and overdue backups send a desktop notification.

The page also shows the folders of the presets and of the history.

## Where your data is

```text
~/.config/argvus/backup/                 (or $XDG_CONFIG_HOME/argvus/backup/)
├── config.toml                          settings, written only when you save them
└── presets/<id>.toml                    saved presets

~/.local/state/argvus/backup/            (or $XDG_STATE_HOME/argvus/backup/)
└── history/<id>.jsonl                   run history, one file per preset

~/.config/systemd/user/argvus-backup@<id>.timer.d/schedule.conf
                                         schedule of a preset, when it is scheduled
$XDG_RUNTIME_DIR/argvus-backup/          repository locks (without XDG_RUNTIME_DIR, under the state folder)
$XDG_RUNTIME_DIR/argvus-backup-tui.lock  start lock of the terminal window (without XDG_RUNTIME_DIR, in /tmp)
```

The repository itself is where you chose it: a folder, an external disk or a server. Your backups are stored there, not in these folders.

## Command line reference

| Command | Purpose |
|---|---|
| `argvus-backup` | Open the interface chosen by flag or settings |
| `argvus-backup --gui`, `--tui` | Open the window or the terminal interface |
| `argvus-backup quick` | Open the quick overlay |
| `argvus-backup presets [--json]` | List the presets: id, name, destination and schedule |
| `argvus-backup run PRESET [--dry-run]` | Back up a preset now; `--dry-run` stores nothing |
| `argvus-backup snapshots PRESET [--json]` | List the snapshots of a preset, newest first |
| `argvus-backup restore SNAPSHOT --target FOLDER [--preset PRESET] [--include PATH]... [--yes]` | Restore a snapshot, or part of it, into a folder |
| `argvus-backup status [--json] [--notify]` | Show the last backup of each preset; `--notify` sends a notification for each overdue backup; `--json` gives each preset an `estimated_bytes` field, the size read by its last successful backup, or `null` |

`PRESET` is the preset id or its name. `SNAPSHOT` is an id, a short id or `latest`. `--json` prints the same information as JSON, for scripts.

`argvus backup` runs the same command with the same arguments when the `argvus` package is installed. Without the `argvus-backup` package, it stops and shows `sudo pacman -S argvus-backup`.

## Packages

The `argvus-backup` package installs:

- the program as `/usr/lib/argvus/commands/backup`, with the link `/usr/bin/argvus-backup`;
- the desktop entry `org.argvus.Backup.desktop`, with the actions **Open in the terminal** and **Quick backup**, and its icons;
- the systemd user units `argvus-backup@.service`, `argvus-backup@.timer`, `argvus-backup-check.service` and `argvus-backup-check.timer`;
- the interface catalogs under `/usr/share/argvus/i18n/`, in 18 locales.

It depends on `restic`, `dbus`, `gtk4`, `gtk4-layer-shell`, `glib2` and `hicolor-icon-theme`. Optional: `argvus` (the `argvus backup` command, the ARGVUS theme and language, and the terminal window of the terminal interface), `openssh` (SFTP destinations), and `gnome-keyring` or `kwallet` (a Secret Service provider that keeps the repository passwords). Installing the package never writes to your home directory.

## Troubleshooting

- **"Disk not connected"**: connect the external disk that holds the repository, then try again. ARGVUS Backup never writes to another disk in its place.
- **"Not set up"**: the repository password is not in the keyring. Connect to the existing repository, or create a new one.
- **A run is refused because the repository is busy**: another backup, restore or retention run is using the repository. Wait for it to finish.
- **SFTP fails at once**: check that the SSH key is loaded in `ssh-agent`, and connect once with `ssh user@server` to accept the server's host key.
- **No notifications**: check the **Notifications** setting, and that a notification daemon runs in your session.
- **"The destination is one of the folders to back up, or contains one"**: choose a folder outside them. The preset cannot be saved, and no repository is created or backed up, until you do.
