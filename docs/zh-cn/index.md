---
title: ARGVUS Backup
description: 使用 restic 备份并还原您的文件，可在窗口或终端中使用。
---

# ARGVUS Backup

ARGVUS Backup 备份您选择的文件，并在需要时将其还原。它以 [restic](https://restic.net/) 作为引擎：加密和去重由 restic 完成，因此 ARGVUS Backup 没有自己的备份格式。它提供窗口（GTK 4）、终端界面（Ratatui）和快速浮层，三者显示的是相同的配置文件和相同的备份。

ARGVUS Backup 是一个独立项目，不依赖 ARGVUS 桌面即可工作。安装了 `argvus` 软件包后，`argvus backup` 也可以启动它，窗口或终端的选择则跟随 ARGVUS 控制中心。

```bash
argvus-backup                  # 窗口；没有显示环境时使用终端界面
argvus-backup --gui            # 窗口
argvus-backup --tui            # 终端界面
argvus-backup quick            # 用于开始备份的小型浮层
argvus-backup presets          # 列出配置文件
argvus-backup run home         # 立即备份配置文件 "home"
argvus-backup status           # 每个配置文件的最近备份和下次运行时间
```

## 配置文件

**配置文件（预设）**决定要备份什么、保存到哪里、何时运行，以及旧副本保留多久。ARGVUS Backup 内置五个配置文件：

| 配置文件 | 包含内容 |
|---|---|
| Full HOME | 整个主目录 |
| Essentials | 文档、图片、视频和音乐 |
| Settings | `~/.config`、`~/.local/share` 和您的 dotfiles |
| Development | `~/Projects`，不含 `target` 和 `node_modules` 文件夹 |
| Keys and access | `~/.ssh` 和 `~/.gnupg` |

内置配置文件在您保存之前会一直显示在列表中。保存或复制它会在您的配置中写入一个文件；使用相同 ID 保存的配置文件会替换内置配置文件。内置配置文件无法删除：请复制它来创建您自己的配置文件。**删除配置文件不会删除它的备份**，备份仍保留在仓库中。

在配置文件编辑器中，您可以设置：

- **包含**：文件夹和来源，例如 `~/文件夹`、`/路径`、`home`、`dotfiles` 或 `xdg:documents`。
- **排除**：模式，例如 `*.tmp`、`~/Videos/raw` 或 `node_modules`。
- **默认排除项**：下文所列排除项的开关。
- **目标位置**、**计划**和**保留**。

默认排除项包括：`~/.cache`、桌面回收站、`node_modules` 文件夹、Rust 的 `target` 文件夹、Steam 游戏库（`steamapps`）、FUSE 挂载点（例如 ARGVUS Connect 驱动器），以及当目标位置位于已备份文件夹内时，目标位置本身。每一项都可以针对单个配置文件关闭。编辑器可在您请求时测量配置文件的大小（终端界面中按 Enter），让您了解一次运行会读取多少内容。

## 目标位置

配置文件的目标位置包含一个 restic 仓库，分为两种类型：

- **文件夹或外部磁盘**：本地文件夹。对于位于外部磁盘上的文件夹，ARGVUS Backup 会在您选择目标位置时记录该磁盘的文件系统，并且每次运行都会检查挂载的是同一块磁盘。磁盘未连接时，配置文件会显示 "Disk not connected"，运行随即停止。仓库绝不会创建到错误的磁盘上。
- **服务器（SFTP）**：`用户@服务器:/文件夹`，或带端口的 `用户@服务器:2222:/文件夹`。ARGVUS Backup 以批处理模式运行 `ssh`，该模式从不提问。SSH 密钥必须事先加载到 `ssh-agent` 中，并且服务器的主机密钥必须已经被识别。否则运行会立即失败。

当源和目标位于同一磁盘上时，ARGVUS Backup 会发出警告，因为同一磁盘上的副本会随原始数据一起在磁盘故障时丢失。

## 仓库密码

创建仓库时，系统会要求您输入两次密码，随后会出现警告：密码会加密每一份备份，如果丢失，任何人（包括 ARGVUS 和 restic）都无法恢复这些备份。请将密码记录在安全的地方。

- 密码只保存在 **Secret Service**（您的钥匙环，例如 GNOME Keyring 或 KWallet）中，并通过环境变量传递给 restic。
- 它绝不会出现在配置文件、`config.toml`、历史记录、日志或命令行中。
- 使用同一仓库的配置文件共享同一个密码。
- 如果无法访问 Secret Service，ARGVUS Backup 就无法读取密码，仓库会显示为未设置。

连接到已有仓库时，同样会要求输入密码。

## 执行备份

可以在窗口中按 **Ctrl+R**，在终端界面的概览页中按 `r`，在快速浮层中按 Enter，或从命令行开始备份：

```bash
argvus-backup run home                # 立即备份
argvus-backup run home --dry-run      # 读取全部内容并报告，但不保存任何内容
```

试运行不会记录到历史中。备份进行时，窗口和终端界面会显示进度，终端界面中按 `s` 会询问是否停止。在命令行中，Ctrl+C 会停止备份。

每次运行都会以以下结果之一结束：

- **成功**：所有文件都已保存。
- **不完整**：已保存快照，但有些文件无法读取。命令行以退出码 3 结束，并发送通知。
- **已取消**：您停止了运行。命令行以退出码 130 结束。
- **失败**：运行未能完成。会发送通知。

同一仓库上的两个操作不能同时运行。如果另一个操作正占用仓库，那么从其他窗口、终端界面、快速浮层或计时器启动的备份、还原或保留运行会被拒绝。

## 还原

还原会浏览配置文件的快照：选择一个快照，进入其文件夹，标记您需要的文件，然后还原标记的项目或全部内容。还原目标是以下之一：

- **还原到新文件夹**（默认）：文件会放入您主目录中的一个新文件夹，名称为 `Restored` 加上日期和时间。您可以更改该文件夹。您当前的文件不会受到影响。
- **覆盖原始文件**：备份版本会替换原位置的文件。快照之后修改过的文件会被替换，且此操作无法撤销。ARGVUS Backup 会先请您确认，**取消**按钮默认获得焦点。

从命令行还原：

```bash
argvus-backup restore latest --target ~/Restored --include /home/me/Documents/report.odt
argvus-backup restore 4f2a9c1b --target /          # 覆盖原始文件，会先询问
```

快照可以是 ID、短 ID 或 `latest`。`--preset` 将搜索限制在一个配置文件中；省略时会搜索所有配置文件。`--include` 只还原该路径，可以重复使用。`--target /` 会覆盖原始文件，并在此之前询问。使用 `--yes` 可跳过询问。如命令行帮助所述，建议使用新文件夹或空文件夹作为目标。

## 保留

保留决定要保留多少个旧快照。它**默认关闭**，因此在您开启之前不会删除任何内容。开启后，默认会保留 7 个每日、4 个每周和 6 个每月快照，每个数字都可以修改。至少有一个数字必须大于零。

当您手动运行保留时，ARGVUS Backup 会先显示将要删除和保留的快照的**预览**，并在删除任何内容之前请您确认。计划备份会在一次成功运行之后应用保留，不显示预览，并且只有在该配置文件开启保留时才会执行。

## 计划

配置文件可以按计划运行：每天 03:00、每周日 03:00、每小时，或使用 systemd 的自定义日历表达式，例如 `Mon..Fri 18:00`。

计划使用 **systemd 用户计时器**，不需要 root 权限：

- 每个有计划的配置文件都有一个计时器 `argvus-backup@<配置文件>.timer`，设置了 `Persistent=true`。如果计算机关机期间错过了某次运行，它会在下次启动时执行。每次运行都有最多 5 分钟的随机延迟。
- 计划本身是一个 drop-in 文件 `$XDG_CONFIG_HOME/systemd/user/argvus-backup@<配置文件>.timer.d/schedule.conf`，在您保存计划时写入。软件包本身不会写入您的主目录。
- 计划备份以较低的 CPU 优先级和空闲磁盘优先级运行，因此不会拖慢会话。
- 检查计时器 `argvus-backup-check.timer` 会在用户管理器启动 10 分钟后运行 `argvus-backup status --notify`，之后每 6 小时运行一次。只要至少有一个配置文件设置了计划，它就会启用。它会对逾期的备份发出警告：即有计划的配置文件，其最近一次成功备份早于计划间隔加上两小时的余量。

当计划运行或手动运行**失败**、以**不完整**结束，或计划备份**逾期**时，ARGVUS Backup 会发送桌面通知。成功的运行不会打扰您，其结果会保留在历史记录中。如果不需要通知，可以在**设置**中将其关闭。

导入的配置文件不会自行启动计划：其计划保持关闭，直到您将其开启。

## 导入和导出配置文件

要**导出**配置文件，请在终端界面中按 `e`（建议的文件名为 `~/<ID>.toml`），或在窗口中使用**导出**。导出的是一个普通的 TOML 文件，包含配置文件的来源、排除项、目标位置和计划。

要**导入**配置文件，请在终端界面中按 `i`，或在窗口中使用**导入**。ARGVUS Backup 会读取并检查文件，然后显示包含名称、来源和目标位置的预览。在您确认之前不会保存任何内容。如果已存在相同 ID 的配置文件，导入的配置文件会获得新的 ID。导入不会携带密码：包含类似密码键的文件会被拒绝。

## 历史记录

每次备份和还原都会被记录，无论结果如何。历史记录保存在 `$XDG_STATE_HOME/argvus/backup/history/` 中，每个配置文件一个文件（`<配置文件>.jsonl`）。试运行不会被记录。在**历史记录**页面中，选择一次运行即可查看其开始时间、持续时间、结果、文件数量和大小、快照以及错误信息。

## 窗口

窗口包含五个页面：**概览**、**配置文件**、**还原**、**历史记录**和**设置**。概览显示所选配置文件及其目标位置、仓库状态、最近备份、下次备份以及已使用的存储空间。

| 按键 | 操作 |
|---|---|
| Alt + 1 至 5 | 切换到对应编号的页面 |
| Ctrl+R | 备份所选配置文件 |
| Ctrl+S | 保存正在编辑的配置文件 |
| Esc | 返回；在概览页面中关闭窗口 |
| Ctrl+Q | 关闭窗口 |

在长时间操作运行期间关闭窗口，会先询问您，并在关闭前停止该操作。

## 终端界面

使用 `argvus-backup --tui` 启动。它有相同的五个页面，可用 Tab、Shift+Tab 或数字键 1 至 5 切换。

| 按键 | 操作 |
|---|---|
| ↑ ↓、j k | 移动选择 |
| Home、End、PgUp、PgDn | 移到第一行或最后一行，或每次移动十行 |
| Enter | 激活所选行 |
| Esc | 返回 |
| ? | 显示所有按键 |
| q、Ctrl+C | 退出 |
| r | 概览：开始备份 |
| s | 停止正在运行的备份（会先询问） |
| u | 配置文件：在概览中使用所选配置文件 |
| n | 配置文件：新建配置文件 |
| c | 配置文件：复制所选配置文件 |
| r | 配置文件：重命名所选配置文件 |
| d | 配置文件：删除已保存的配置文件（会先询问）；在编辑器中移除所选项 |
| e | 配置文件：导出所选配置文件 |
| i | 配置文件：导入配置文件 |
| 空格 | 还原：标记或取消标记某项 |
| r | 还原：还原已标记的项目，或所选项目 |
| a | 还原：还原快照中的全部内容 |
| l | 还原：重新加载快照 |
| Backspace、左方向键 | 还原：返回上一级文件夹 |
| Ctrl+S | 编辑器：保存配置文件 |

在历史记录中的某一行上按 Enter，会显示该次运行的详细信息。

## 快速浮层

`argvus-backup quick` 会打开一个小型浮层，也可以作为桌面操作**快速备份**使用。它会列出有目标位置的配置文件及每个仓库的状态。用方向键选择一个并按 Enter，备份就会开始并显示进度。Esc 会关闭浮层；备份运行时，第一次按 Esc 会询问是否停止，第二次按 Esc 则停止。关闭浮层会停止由它启动的备份。在支持 layer-shell 的 Wayland 合成器下，浮层会悬浮在桌面之上；否则它是一个普通的小窗口。

## 选择界面

不带参数运行 `argvus-backup` 时，按以下顺序选择界面：

1. `--gui` 或 `--tui` 参数。
2. 如果安装了 ARGVUS，则使用 ARGVUS 控制中心的选择：外观 → 应用样式 → 应用界面 → ARGVUS Backup（或 `argvus control-center appearance backup`）。
3. 没有 ARGVUS 时，使用 `config.toml` 中的 `interface` 设置（`gui` 或 `tui`）。
4. 如果有可用的显示环境（`WAYLAND_DISPLAY` 或 `DISPLAY`），则使用窗口；否则使用终端界面。

安装了 ARGVUS 时，该选择与控制中心共享，**设置**页面会对此加以说明。如果 ARGVUS 处于浮动窗口模式，则会打开窗口而不是终端界面。当终端界面在终端之外启动时（例如从应用菜单启动），ARGVUS Backup 会通过 `argvus tui-terminal` 为其打开一个终端窗口；这需要 `argvus` 软件包。

## 设置

在窗口或终端界面中，从其页面打开**设置**。只有在您保存设置时，才会将其写入 `config.toml`：

- **界面**：窗口或终端界面，在未指定参数时使用。当由 ARGVUS 控制时，会显示为与 ARGVUS 共享。
- **通知**：失败、不完整和逾期的备份是否发送桌面通知。

该页面还会显示配置文件和历史记录所在的文件夹。

## 您的数据位置

```text
~/.config/argvus/backup/                 （或 $XDG_CONFIG_HOME/argvus/backup/）
├── config.toml                          设置，仅在您保存时写入
└── presets/<id>.toml                    已保存的配置文件

~/.local/state/argvus/backup/            （或 $XDG_STATE_HOME/argvus/backup/）
└── history/<id>.jsonl                   运行历史，每个配置文件一个文件

~/.config/systemd/user/argvus-backup@<id>.timer.d/schedule.conf
                                         配置文件的计划（如果设置了计划）
$XDG_RUNTIME_DIR/argvus-backup/          仓库锁（没有 XDG_RUNTIME_DIR 时位于状态文件夹中）
```

仓库本身位于您选择的位置：文件夹、外部磁盘或服务器。您的备份保存在那里，而不是这些文件夹中。

## 命令行参考

| 命令 | 用途 |
|---|---|
| `argvus-backup` | 打开由参数或设置选择的界面 |
| `argvus-backup --gui`、`--tui` | 打开窗口或终端界面 |
| `argvus-backup quick` | 打开快速浮层 |
| `argvus-backup presets [--json]` | 列出配置文件：ID、名称、目标位置和计划 |
| `argvus-backup run 配置文件 [--dry-run]` | 立即备份配置文件；`--dry-run` 不保存任何内容 |
| `argvus-backup snapshots 配置文件 [--json]` | 列出配置文件的快照，最新的在前 |
| `argvus-backup restore 快照 --target 文件夹 [--preset 配置文件] [--include 路径]... [--yes]` | 将快照或其一部分还原到文件夹 |
| `argvus-backup status [--json] [--notify]` | 显示每个配置文件的最近备份；`--notify` 会为每个逾期备份发送通知 |

`配置文件` 可以是配置文件的 ID 或名称。`快照` 可以是 ID、短 ID 或 `latest`。`--json` 以 JSON 格式输出相同的信息，便于脚本使用。

安装了 `argvus` 软件包时，`argvus backup` 会以相同的参数运行相同的命令。没有 `argvus-backup` 软件包时，它会停止并显示 `sudo pacman -S argvus-backup`。

## 软件包

`argvus-backup` 软件包会安装：

- 程序 `/usr/lib/argvus/commands/backup`，以及链接 `/usr/bin/argvus-backup`；
- 桌面条目 `org.argvus.Backup.desktop`，包含操作**在终端中打开**和**快速备份**，以及其图标；
- systemd 用户单元 `argvus-backup@.service`、`argvus-backup@.timer`、`argvus-backup-check.service` 和 `argvus-backup-check.timer`；
- `/usr/share/argvus/i18n/` 下的语言目录，共 18 种语言。

它依赖 `restic`、`dbus`、`gtk4`、`gtk4-layer-shell`、`glib2` 和 `hicolor-icon-theme`。可选依赖包括：`argvus`（`argvus backup` 命令、ARGVUS 主题和语言，以及终端界面的终端窗口）、`openssh`（SFTP 目标位置），以及 `gnome-keyring` 或 `kwallet`（保存仓库密码的 Secret Service 提供者）。安装该软件包绝不会写入您的主目录。

## 故障排除

- **"Disk not connected"**：请连接保存仓库的外部磁盘，然后重试。ARGVUS Backup 绝不会改为写入其他磁盘。
- **"Not set up"**：仓库密码不在钥匙环中。请连接到已有仓库，或创建一个新仓库。
- **因仓库正被占用而拒绝运行**：另一个备份、还原或保留运行正在使用该仓库。请等待其结束。
- **SFTP 立即失败**：请检查 SSH 密钥是否已加载到 `ssh-agent` 中，并执行一次 `ssh 用户@服务器` 以接受服务器的主机密钥。
- **没有通知**：请检查**通知**设置，并确认您的会话中有通知服务在运行。
