---
title: ARGVUS Backup
description: Cadangkan berkas Anda dengan restic dan pulihkan, di jendela atau di terminal.
---

# ARGVUS Backup

ARGVUS Backup mencadangkan berkas yang Anda pilih dan memulihkannya saat Anda membutuhkannya. Mesinnya adalah [restic](https://restic.net/): enkripsi dan deduplikasi dilakukan oleh restic, jadi ARGVUS Backup tidak memiliki format cadangan sendiri. Ada jendela (GTK 4), antarmuka terminal (Ratatui), dan overlay cepat, dan semuanya menampilkan profil dan cadangan yang sama.

ARGVUS Backup adalah proyek mandiri. Aplikasi ini berjalan tanpa desktop ARGVUS. Jika paket `argvus` terpasang, `argvus backup` juga menjalankannya, dan pilihan jendela atau terminal mengikuti Pusat Kendali ARGVUS.

```bash
argvus-backup                  # jendela, atau antarmuka terminal jika tidak ada layar
argvus-backup --gui            # jendela
argvus-backup --tui            # antarmuka terminal
argvus-backup quick            # overlay kecil untuk memulai cadangan
argvus-backup presets          # daftar profil
argvus-backup run home         # cadangkan profil "home" sekarang
argvus-backup status           # cadangan terakhir dan jadwal berikutnya tiap profil
```

## Profil

**Profil** menentukan apa yang dicadangkan, di mana disimpan, kapan dijalankan, dan berapa lama salinan lama disimpan. ARGVUS Backup memiliki lima profil bawaan:

| Profil | Isinya |
|---|---|
| Full HOME | Seluruh folder home Anda |
| Essentials | Dokumen, Gambar, Video, dan Musik |
| Settings | `~/.config`, `~/.local/share`, dan dotfiles Anda |
| Development | `~/Projects`, tanpa folder `target` dan `node_modules` |
| Keys and access | `~/.ssh` dan `~/.gnupg` |

Profil bawaan tetap tercantum sampai Anda menyimpannya. Menyimpan atau menduplikasi profil menulis berkas di konfigurasi Anda; profil tersimpan dengan ID yang sama menggantikan profil bawaan. Profil bawaan tidak dapat dihapus: duplikasi untuk membuat profil sendiri. **Menghapus profil tidak pernah menghapus cadangannya**; cadangan tetap ada di repositori.

Di editor profil, Anda mengatur:

- **Disertakan**: folder dan sumber seperti `~/folder`, `/jalur`, `home`, `dotfiles`, atau `xdg:documents`.
- **Dikecualikan**: pola seperti `*.tmp`, `~/Videos/raw`, atau `node_modules`.
- **Pengecualian bawaan**: sakelar untuk pengecualian yang dijelaskan di bawah.
- **Tujuan**, **Jadwal**, dan **Retensi**.

Pengecualian bawaan adalah: `~/.cache`, tempat sampah desktop, folder `node_modules`, folder `target` Rust, pustaka game Steam (`steamapps`), mount FUSE seperti drive ARGVUS Connect, dan tujuan cadangan itu sendiri bila berada di dalam folder yang dicadangkan. Setiap pengecualian, kecuali tujuan cadangan itu sendiri, dapat dimatikan untuk satu profil; tujuan selalu dikecualikan agar repositori tidak mencadangkan dirinya sendiri. Editor mengukur ukuran profil saat Anda memintanya (Enter di antarmuka terminal), sehingga Anda tahu apa yang akan dibaca oleh satu kali jalan.

## Tujuan

Tujuan sebuah profil menyimpan repositori restic. Ada dua jenis:

- **Folder atau disk eksternal**: folder lokal. Untuk folder di disk eksternal, ARGVUS Backup mencatat sistem berkas disk itu saat Anda memilih tujuan, dan setiap jalan memeriksa bahwa disk yang sama masih terpasang. Jika disk tidak terhubung, profil menampilkan "Disk not connected" dan jalan berhenti. Repositori tidak pernah dibuat di disk yang salah.
- **Server (SFTP)**: `pengguna@server:/folder`, atau `pengguna@server:2222:/folder` dengan port. ARGVUS Backup menjalankan `ssh` dalam mode batch, yang tidak pernah mengajukan pertanyaan. Kunci SSH harus sudah dimuat di `ssh-agent` sebelumnya, dan kunci host server harus sudah dikenal. Jika tidak, jalan langsung gagal.

Jika sumber dan tujuan berada di disk yang sama, ARGVUS Backup memberi peringatan, karena salinan di disk itu ikut hilang bersama aslinya jika disk rusak.

Sebelum tujuan dipakai, ARGVUS Backup mengukur profil (pengukuran dapat dibatalkan) dan menampilkan perkiraan ukuran serta jumlah berkas cadangan pertama, ruang kosong di tujuan, dan peringatan apa pun: saat cadangan pertama tidak muat, dan saat tujuan berada di disk yang sama dengan berkas yang dilindunginya. Peringatan disk yang sama diulang saat repositori dibuat, dan `run` di baris perintah hanya mencetaknya, sehingga cadangan terjadwal tetap berjalan. Ruang kosong pada server SFTP atau disk yang tidak terhubung tidak diketahui. Tujuan hanya dipakai setelah Anda memilih **Gunakan tujuan ini**; saat ada peringatan, fokus ada pada **Batal**. Ukuran itu perkiraan maksimum untuk cadangan pertama; cadangan berikutnya hanya menyimpan perubahan.

Tujuan lokal yang merupakan salah satu folder yang dicadangkan, atau berisi salah satunya, ditolak saat profil disimpan, repositori dibuat, dan cadangan dijalankan. Repositori yang sudah berada di tempat seperti itu tetap dapat dibaca dan dipulihkan.

## Kata sandi repositori

Saat membuat repositori, kata sandi diminta dua kali, lalu muncul peringatan: kata sandi mengenkripsi setiap cadangan, dan jika Anda kehilangannya, tidak seorang pun dapat memulihkan cadangan, baik ARGVUS maupun restic. Catatlah di tempat yang aman.

- Kata sandi hanya disimpan di **Secret Service** (keyring Anda, misalnya GNOME Keyring atau KWallet), dan diteruskan ke restic melalui environment.
- Kata sandi tidak pernah muncul di berkas profil, `config.toml`, riwayat, log, atau baris perintah.
- Profil yang memakai repositori yang sama berbagi kata sandinya.
- Jika Secret Service tidak dapat dijangkau, ARGVUS Backup tidak dapat membaca kata sandi, dan repositori ditampilkan sebagai belum disiapkan.

Saat terhubung ke repositori yang sudah ada, kata sandi juga diminta dengan cara yang sama.

## Mencadangkan

Cadangan dapat dimulai dengan **Ctrl+R** di jendela, `r` di halaman Ikhtisar antarmuka terminal, Enter di overlay cepat, atau dari baris perintah:

```bash
argvus-backup run home                # cadangkan sekarang
argvus-backup run home --dry-run      # baca semuanya dan laporkan, tanpa menyimpan apa pun
```

Dry run tidak dicatat di riwayat. Saat cadangan berjalan, jendela dan antarmuka terminal menampilkan kemajuannya, dan `s` di antarmuka terminal menanyakan apakah cadangan akan dihentikan. Di baris perintah, Ctrl+C menghentikannya.

Setiap jalan berakhir dengan salah satu hasil berikut:

- **Berhasil**: semua berkas tersimpan.
- **Tidak lengkap**: sebuah snapshot tersimpan, tetapi beberapa berkas tidak dapat dibaca. Baris perintah keluar dengan kode 3, dan notifikasi dikirim.
- **Dibatalkan**: Anda menghentikan jalan. Baris perintah keluar dengan kode 130.
- **Gagal**: jalan tidak selesai. Notifikasi dikirim.

Dua operasi pada repositori yang sama tidak dapat berjalan bersamaan. Cadangan, pemulihan, atau jalan retensi yang dimulai dari jendela lain, antarmuka terminal, overlay cepat, atau timer akan ditolak selama operasi lain sedang memegang repositori.

## Memulihkan

Pemulihan menelusuri snapshot sebuah profil: Anda memilih satu snapshot, masuk ke folder-foldernya, menandai berkas yang diinginkan, lalu memulihkan item yang ditandai atau semuanya. Tujuan pemulihan adalah salah satu dari berikut:

- **Ke folder baru** (bawaan): berkas masuk ke folder baru di folder home Anda, dinamai `Restored` diikuti tanggal dan waktu. Anda dapat mengubah folder ini. Berkas Anda yang sekarang tidak disentuh.
- **Menimpa berkas asli**: versi cadangan menggantikan berkas di tempatnya. Berkas yang berubah sejak snapshot diganti, dan ini tidak dapat dibatalkan. ARGVUS Backup meminta konfirmasi lebih dulu, dan **Batal** yang mendapat fokus.

Pemulihan dari baris perintah:

```bash
argvus-backup restore latest --target ~/Restored --include /home/me/Documents/report.odt
argvus-backup restore 4f2a9c1b --target /          # menimpa berkas asli, meminta konfirmasi dulu
```

Snapshot dapat berupa ID, ID pendek, atau `latest`. `--preset` membatasi pencarian ke satu profil; tanpa opsi ini, semua profil dicari. `--include` memulihkan hanya jalur itu, dan opsi ini dapat diulang. `--target /` memulihkan dengan menimpa berkas asli dan meminta konfirmasi dulu. Gunakan `--yes` untuk melewati pertanyaan. Seperti yang tertulis di bantuan baris perintah, folder baru atau kosong dianjurkan sebagai tujuan.

## Retensi

Retensi menentukan berapa banyak snapshot lama yang disimpan. Fitur ini **nonaktif secara bawaan**, sehingga tidak ada yang dihapus sampai Anda mengaktifkannya. Jika diaktifkan, nilai bawaan menyimpan 7 snapshot harian, 4 mingguan, dan 6 bulanan, dan Anda dapat mengubah setiap angka. Sekurang-kurangnya satu angka harus lebih besar dari nol.

Saat Anda menjalankan retensi sendiri, ARGVUS Backup lebih dulu menampilkan **pratinjau** snapshot yang akan dihapus dan yang akan disimpan, dan meminta konfirmasi sebelum menghapus apa pun. Cadangan terjadwal menerapkan retensi setelah jalan yang berhasil, tanpa pratinjau, dan hanya jika retensi diaktifkan untuk profil itu.

## Penjadwalan

Sebuah profil dapat berjalan menurut jadwal: setiap hari pukul 03:00, setiap Minggu pukul 03:00, setiap jam, atau dengan ekspresi kalender systemd kustom, seperti `Mon..Fri 18:00`.

Penjadwalan menggunakan **timer pengguna systemd**; tidak diperlukan akses root:

- Setiap profil terjadwal memiliki timer, `argvus-backup@<profil>.timer`, dengan `Persistent=true`. Jalan yang terlewat saat komputer mati dijalankan pada start berikutnya. Setiap jalan memiliki penundaan acak hingga lima menit.
- Jadwal itu sendiri adalah berkas drop-in, `$XDG_CONFIG_HOME/systemd/user/argvus-backup@<profil>.timer.d/schedule.conf`, yang ditulis saat Anda menyimpan jadwal. Paket itu sendiri tidak menulis apa pun ke folder home Anda.
- Cadangan terjadwal berjalan dengan prioritas CPU rendah dan prioritas disk idle, sehingga tidak memperlambat sesi.
- Timer pemeriksaan, `argvus-backup-check.timer`, menjalankan `argvus-backup status --notify` sepuluh menit setelah manajer pengguna dimulai, lalu setiap enam jam. Timer ini aktif selama setidaknya satu profil terjadwal. Timer ini memberi peringatan tentang cadangan yang terlambat: profil terjadwal yang cadangan suksesnya terakhir lebih lama dari satu interval jadwalnya ditambah margin dua jam.

ARGVUS Backup mengirim notifikasi desktop saat jalan terjadwal atau manual **gagal**, berakhir **tidak lengkap**, atau cadangan terjadwal **terlambat**. Jalan yang berhasil tidak mengganggu; hasilnya ada di riwayat. Matikan notifikasi di **Pengaturan** jika tidak menginginkannya.

Profil yang diimpor tidak pernah memulai jadwal sendiri: jadwalnya tetap mati sampai Anda menyalakannya.

## Mengimpor dan mengekspor profil

Untuk **mengekspor** profil, gunakan `e` di antarmuka terminal (nama berkas yang disarankan adalah `~/<ID>.toml`), atau **Ekspor** di jendela. Ekspor berupa berkas TOML sederhana yang berisi sumber, pengecualian, tujuan, dan jadwal profil.

Untuk **mengimpor** profil, gunakan `i` di antarmuka terminal, atau **Impor** di jendela. ARGVUS Backup membaca dan memeriksa berkas, lalu menampilkan pratinjau dengan nama, sumber, dan tujuan. Tidak ada yang disimpan sebelum Anda mengonfirmasi. Jika sudah ada profil dengan ID yang sama, profil yang diimpor mendapat ID baru. Impor tidak pernah membawa kata sandi: berkas yang berisi kunci seperti kata sandi akan ditolak.

## Riwayat

Setiap cadangan dan pemulihan dicatat, apa pun hasilnya. Riwayat disimpan di `$XDG_STATE_HOME/argvus/backup/history/`, dengan satu berkas per profil (`<profil>.jsonl`). Dry run tidak dicatat. Di halaman **Riwayat**, pilih sebuah jalan untuk melihat waktu mulai, durasi, hasil, jumlah dan ukuran berkas, snapshot, dan galat jika ada.

## Jendela

Jendela memiliki lima halaman: **Ikhtisar**, **Profil**, **Pulihkan**, **Riwayat**, dan **Pengaturan**. Ikhtisar menampilkan profil yang dipilih dengan tujuannya, status repositorinya, cadangan terakhir, cadangan berikutnya, dan ruang penyimpanan yang digunakan. Baris **Perkiraan ukuran** pada ikhtisar diukur di latar belakang dan menampilkan ruang kosong di tujuan; sebelum cadangan pertama yang berhasil, baris ini memperingatkan jika ukuran tidak muat. Saat diukur, baris ini menampilkan **Mengukur…** atau ukuran cadangan terakhir yang berhasil. Profil tanpa tujuan juga menampilkannya, untuk membantu memilih disk.

| Tombol | Aksi |
|---|---|
| Alt + 1 sampai 5 | Pindah ke halaman dengan nomor itu |
| Ctrl+R | Mulai cadangan profil yang dipilih |
| Ctrl+S | Simpan profil yang sedang diedit |
| Esc | Kembali; di Ikhtisar, tutup jendela |
| Ctrl+Q | Tutup jendela |

Menutup jendela saat operasi panjang berjalan akan meminta konfirmasi lebih dulu, dan menghentikan operasi sebelum jendela ditutup.

## Antarmuka terminal

Jalankan dengan `argvus-backup --tui`. Antarmuka ini memiliki lima halaman yang sama; pindah di antaranya dengan Tab, Shift+Tab, atau tombol 1 sampai 5.

| Tombol | Aksi |
|---|---|
| ↑ ↓, j k | Pindahkan pilihan |
| Home, End, PgUp, PgDn | Pergi ke baris pertama atau terakhir, atau bergerak sepuluh baris |
| Enter | Aktifkan baris yang dipilih |
| Esc | Kembali |
| ? | Tampilkan semua tombol |
| q, Ctrl+C | Keluar |
| r | Ikhtisar: mulai cadangan |
| s | Hentikan cadangan yang sedang berjalan (meminta konfirmasi) |
| u | Profil: gunakan profil yang dipilih di Ikhtisar |
| n | Profil: profil baru |
| c | Profil: duplikasi profil yang dipilih |
| r | Profil: ganti nama profil yang dipilih |
| d | Profil: hapus profil tersimpan (meminta konfirmasi); di editor, hapus item yang dipilih |
| e | Profil: ekspor profil yang dipilih |
| i | Profil: impor berkas profil |
| Spasi | Pulihkan: tandai atau batalkan tanda sebuah item |
| r | Pulihkan: pulihkan item yang ditandai, atau yang dipilih |
| a | Pulihkan: pulihkan seluruh isi snapshot |
| l | Pulihkan: muat ulang snapshot |
| Backspace, Kiri | Pulihkan: naik satu folder |
| Ctrl+S | Editor: simpan profil |

Enter pada baris Riwayat menampilkan rincian jalan tersebut.

## Overlay cepat

`argvus-backup quick` membuka overlay kecil, yang juga tersedia sebagai aksi desktop **Cadangan cepat**. Overlay ini mendaftar profil yang memiliki tujuan, beserta status tiap repositori. Pilih satu dengan tombol panah lalu tekan Enter: cadangan dimulai dan kemajuannya ditampilkan. Esc menutup overlay; saat cadangan berjalan, Esc pertama menanyakan apakah cadangan akan dihentikan, dan Esc kedua menghentikannya. Menutup overlay menghentikan cadangan yang dimulainya. Pada compositor Wayland yang mendukung layer-shell, overlay melayang di atas desktop; jika tidak, ia adalah jendela biasa yang kecil.

## Memilih antarmuka

Tanpa opsi, `argvus-backup` memilih antarmuka dengan urutan berikut:

1. Opsi `--gui` atau `--tui`.
2. Jika ARGVUS terpasang, pilihan di Pusat Kendali ARGVUS: Appearance → Application Style → Application Interfaces → ARGVUS Backup (atau `argvus control-center appearance backup`).
3. Tanpa ARGVUS, pengaturan `interface` di `config.toml` (`gui` atau `tui`).
4. Jendela jika ada layar (`WAYLAND_DISPLAY` atau `DISPLAY`), selain itu antarmuka terminal.

Jika ARGVUS terpasang, pilihan dibagi dengan Pusat Kendali, dan halaman **Pengaturan** menyatakannya. Jika ARGVUS berada dalam mode jendela mengambang, jendela dibuka menggantikan antarmuka terminal. Saat antarmuka terminal dijalankan di luar terminal, misalnya dari menu aplikasi, ARGVUS Backup membuka jendela terminal untuknya melalui `argvus tui-terminal`; ini membutuhkan paket `argvus`.

### Satu jendela

Setiap antarmuka hanya dibuka sekali. Jika jendela sudah terbuka, menjalankannya lagi (`argvus-backup` atau `argvus-backup --gui`) memfokuskan jendela itu, dan Hyprland berpindah ke ruang kerja tempat jendela tersebut berada. Antarmuka terminal bekerja dengan cara yang sama saat jendela terminalnya sudah terbuka. Kunci mulai di `$XDG_RUNTIME_DIR` juga mencegah dua peluncuran cepat membuka dua jendela terminal. Di luar Hyprland, ARGVUS tidak dapat menemukan atau memfokuskan jendela yang terbuka: jendela kemudian mengandalkan GApplication, yang memunculkan jendela yang sudah terbuka, dan kunci hanya mencakup saat jendela terminal dimulai. Antarmuka terminal yang dijalankan di dalam terminal yang sudah ada selalu berjalan di terminal itu. Overlay cepat memiliki identitas sendiri dan tidak terpengaruh.

## Pengaturan

Buka **Pengaturan** dari halamannya di jendela atau antarmuka terminal. Pengaturan hanya disimpan ke `config.toml` saat Anda menyimpannya:

- **Antarmuka**: jendela atau antarmuka terminal, yang dipakai saat tidak ada opsi yang diberikan. Ditampilkan sebagai dibagi dengan ARGVUS saat ARGVUS yang mengendalikannya.
- **Notifikasi**: apakah cadangan yang gagal, tidak lengkap, dan terlambat mengirim notifikasi desktop.

Halaman ini juga menampilkan folder profil dan riwayat.

## Tempat data Anda

```text
~/.config/argvus/backup/                 (atau $XDG_CONFIG_HOME/argvus/backup/)
├── config.toml                          pengaturan, hanya ditulis saat Anda menyimpannya
└── presets/<id>.toml                    profil tersimpan

~/.local/state/argvus/backup/            (atau $XDG_STATE_HOME/argvus/backup/)
└── history/<id>.jsonl                   riwayat jalan, satu berkas per profil

~/.config/systemd/user/argvus-backup@<id>.timer.d/schedule.conf
                                         jadwal sebuah profil, jika profil itu terjadwal
$XDG_RUNTIME_DIR/argvus-backup/          kunci repositori (tanpa XDG_RUNTIME_DIR, di folder state)
$XDG_RUNTIME_DIR/argvus-backup-tui.lock  kunci mulai jendela terminal (tanpa XDG_RUNTIME_DIR, di /tmp)
```

Repositori itu sendiri berada di tempat yang Anda pilih: folder, disk eksternal, atau server. Cadangan Anda disimpan di sana, bukan di folder-folder ini.

## Referensi baris perintah

| Perintah | Fungsi |
|---|---|
| `argvus-backup` | Buka antarmuka yang dipilih oleh opsi atau pengaturan |
| `argvus-backup --gui`, `--tui` | Buka jendela atau antarmuka terminal |
| `argvus-backup quick` | Buka overlay cepat |
| `argvus-backup presets [--json]` | Daftar profil: ID, nama, tujuan, dan jadwal |
| `argvus-backup run PROFIL [--dry-run]` | Cadangkan profil sekarang; `--dry-run` tidak menyimpan apa pun |
| `argvus-backup snapshots PROFIL [--json]` | Daftar snapshot sebuah profil, yang terbaru lebih dulu |
| `argvus-backup restore SNAPSHOT --target FOLDER [--preset PROFIL] [--include JALUR]... [--yes]` | Pulihkan snapshot, atau bagiannya, ke sebuah folder |
| `argvus-backup status [--json] [--notify]` | Tampilkan cadangan terakhir tiap profil; `--notify` mengirim notifikasi untuk setiap cadangan yang terlambat; `--json` menambahkan kolom `estimated_bytes` pada setiap profil, yaitu ukuran berkas yang dibaca oleh cadangan terakhir yang berhasil, atau `null` |

`PROFIL` adalah ID profil atau namanya. `SNAPSHOT` adalah ID, ID pendek, atau `latest`. `--json` mencetak informasi yang sama sebagai JSON, untuk skrip.

`argvus backup` menjalankan perintah yang sama dengan argumen yang sama saat paket `argvus` terpasang. Tanpa paket `argvus-backup`, perintah ini berhenti dan menampilkan `sudo pacman -S argvus-backup`.

## Paket

Paket `argvus-backup` memasang:

- programnya sebagai `/usr/lib/argvus/commands/backup`, dengan tautan `/usr/bin/argvus-backup`;
- entri desktop `org.argvus.Backup.desktop`, dengan aksi **Buka di terminal** dan **Cadangan cepat**, serta ikonnya;
- unit pengguna systemd `argvus-backup@.service`, `argvus-backup@.timer`, `argvus-backup-check.service`, dan `argvus-backup-check.timer`;
- katalog bahasa di `/usr/share/argvus/i18n/`, dalam 18 bahasa.

Paket ini bergantung pada `restic`, `dbus`, `gtk4`, `gtk4-layer-shell`, `glib2`, dan `hicolor-icon-theme`. Opsional: `argvus` (perintah `argvus backup`, tema dan bahasa ARGVUS, serta jendela terminal untuk antarmuka terminal), `openssh` (tujuan SFTP), dan `gnome-keyring` atau `kwallet` (penyedia Secret Service yang menyimpan kata sandi repositori). Memasang paket tidak pernah menulis ke folder home Anda.

## Pemecahan masalah

- **"Disk not connected"**: sambungkan disk eksternal yang menyimpan repositori, lalu coba lagi. ARGVUS Backup tidak pernah menulis ke disk lain sebagai gantinya.
- **"Not set up"**: kata sandi repositori tidak ada di keyring. Hubungkan ke repositori yang sudah ada, atau buat yang baru.
- **Jalan ditolak karena repositori sibuk**: cadangan, pemulihan, atau jalan retensi lain sedang memakai repositori. Tunggu sampai selesai.
- **SFTP langsung gagal**: pastikan kunci SSH sudah dimuat di `ssh-agent`, dan hubungkan sekali dengan `ssh pengguna@server` untuk menerima kunci host server.
- **Tidak ada notifikasi**: periksa pengaturan **Notifikasi**, dan pastikan layanan notifikasi berjalan di sesi Anda.
- **"Tujuan adalah salah satu folder yang dicadangkan, atau berisi salah satunya"**: pilih folder di luarnya. Profil tidak dapat disimpan, dan tidak ada repositori yang dibuat atau dicadangkan, sebelum Anda melakukannya.
