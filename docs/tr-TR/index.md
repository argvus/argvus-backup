---
title: ARGVUS Backup
description: Dosyalarınızı restic ile yedekleyin ve geri yükleyin; pencerede ya da terminalde.
---

# ARGVUS Backup

ARGVUS Backup seçtiğiniz dosyaları yedekler ve ihtiyacınız olduğunda geri yükler. Motor olarak [restic](https://restic.net/) kullanır: şifreleme ve tekrar eden verilerin ayıklanması restic tarafından yapılır, bu yüzden ARGVUS Backup'ın kendine özgü bir yedek biçimi yoktur. Bir pencere (GTK 4), bir terminal arayüzü (Ratatui) ve bir hızlı katman vardır; hepsi aynı profilleri ve aynı yedekleri gösterir.

ARGVUS Backup bağımsız bir projedir. ARGVUS masaüstü olmadan da çalışır. `argvus` paketi kuruluyken `argvus backup` komutu da onu çalıştırır; pencere ya da terminal seçimi ARGVUS Denetim Merkezi'ni izler.

```bash
argvus-backup                  # pencere; ekran yoksa terminal arayüzü
argvus-backup --gui            # pencere
argvus-backup --tui            # terminal arayüzü
argvus-backup quick            # yedek başlatmak için küçük katman
argvus-backup presets          # profilleri listele
argvus-backup run home         # "home" profilinin yedeğini şimdi al
argvus-backup status           # her profilin son yedeği ve sonraki çalışması
```

## Profiller

**Profil**, neyin yedekleneceğini, nereye kaydedileceğini, ne zaman çalışacağını ve eski kopyaların ne kadar süre saklanacağını belirler. ARGVUS Backup beş hazır profil içerir:

| Profil | İçeriği |
|---|---|
| Full HOME | Tüm ana klasörünüz |
| Essentials | Belgeler, Resimler, Videolar ve Müzik |
| Settings | `~/.config`, `~/.local/share` ve dotfiles dosyalarınız |
| Development | `~/Projects`; `target` ve `node_modules` klasörleri hariç |
| Keys and access | `~/.ssh` ve `~/.gnupg` |

Hazır profil, kaydedene kadar listede görünür. Kaydetmek ya da çoğaltmak yapılandırmanızda bir dosya yazar; aynı kimlikle kaydedilmiş bir profil, hazır profilin yerini alır. Hazır profil silinemez: kendi profilinizi oluşturmak için çoğaltın. **Bir profili silmek yedeklerini asla silmez**; yedekler depoda kalır.

Profil düzenleyicisinde şunları ayarlarsınız:

- **Dahil edilenler**: `~/klasör`, `/yol`, `home`, `dotfiles` veya `xdg:documents` gibi klasörler ve kaynaklar.
- **Hariç tutulanlar**: `*.tmp`, `~/Videos/raw` veya `node_modules` gibi desenler.
- **Varsayılan dışlamalar**: aşağıda listelenen dışlamaların anahtarları.
- **Hedef**, **Zamanlama** ve **Saklama**.

Varsayılan dışlamalar şunlardır: `~/.cache`, masaüstü çöp kutusu, `node_modules` klasörleri, Rust `target` klasörleri, Steam oyun kitaplıkları (`steamapps`), ARGVUS Connect sürücüsü gibi FUSE bağlamaları ve hedefin kendisi, yedeklenen bir klasörün içindeyse. Yedek hedefinin kendisi dışındaki her biri tek bir profil için kapatılabilir; hedef her zaman hariç tutulur, böylece bir depo kendi kendini yedeklemez. Düzenleyici, istediğinizde profilin boyutunu ölçer (terminal arayüzünde Enter); böylece bir çalıştırmanın neleri okuyacağını görebilirsiniz.

## Hedefler

Bir profilin hedefi bir restic deposu tutar. İki türü vardır:

- **Klasör ya da harici disk**: yerel bir klasör. Harici bir diskteki klasör için ARGVUS Backup, hedefi seçtiğinizde o diskin dosya sistemini kaydeder ve her çalıştırmada aynı diskin bağlı olduğunu denetler. Disk bağlı değilse profilde "Disk not connected" görünür ve çalıştırma durur. Depo asla yanlış diske oluşturulmaz.
- **Sunucu (SFTP)**: `kullanıcı@sunucu:/klasör` ya da bağlantı noktalı `kullanıcı@sunucu:2222:/klasör`. ARGVUS Backup `ssh`'yi, hiçbir zaman soru sormayan toplu modda çalıştırır. SSH anahtarı önceden `ssh-agent` içinde yüklü olmalı ve sunucunun anahtar parmak izi daha önceden bilinmelidir. Aksi halde çalıştırma hemen başarısız olur.

Kaynaklar ile hedef aynı diskteyse ARGVUS Backup uyarır; çünkü o diskteki bir kopya, disk arızalanırsa asıl veriyle birlikte kaybolur.

Bir hedef kullanılmadan önce ARGVUS Backup profili ölçer (ölçüm iptal edilebilir) ve ilk yedeğin tahmini boyutunu, dosya sayısını, hedefteki boş alanı ve uyarıları gösterir. İlk yedek sığmadığında ve hedef, koruduğu dosyalarla aynı diskte olduğunda uyarır. Depo oluşturulurken aynı disk uyarısı yinelenir; komut satırındaki `run` ise yalnızca bunu yazdırır, böylece zamanlanmış yedekler çalışmaya devam eder. Bir SFTP sunucusunun veya bağlı olmayan bir diskin boş alanı bilinmez. Hedef, yalnızca **Bu hedefi kullan** seçildikten sonra kullanılır; uyarı gösterilirken odak **İptal** düğmesindedir. Boyut, ilk yedek için bir üst tahmindir; sonraki yedekler yalnızca değişenleri saklar.

Yedeklenecek klasörlerden biri olan ya da birini içeren yerel bir hedef; profil kaydedilirken, depo oluşturulurken ve yedek çalıştırılırken reddedilir. Böyle bir yerde zaten bulunan depolar yine de okunabilir ve geri yüklenebilir.

## Depo parolası

Depo oluştururken parola iki kez istenir, ardından bir uyarı gösterilir: Parola her yedeği şifreler ve kaybedilirse yedekleri kimse geri getiremez; ne ARGVUS ne de restic. Güvenli bir yere not edin.

- Parola yalnızca **Secret Service** içinde (anahtarlığınız; örneğin GNOME Keyring veya KWallet) saklanır ve ortam değişkenleri üzerinden restic'e verilir.
- Profil dosyasında, `config.toml` içinde, geçmişte, günlüklerde ya da komut satırında asla görünmez.
- Aynı depoyu kullanan profiller parolayı paylaşır.
- Secret Service'e erişilemezse ARGVUS Backup parolayı okuyamaz ve depo kurulmamış olarak görünür.

Mevcut bir depoya bağlanırken de parola aynı şekilde istenir.

## Yedek alma

Bir yedeği pencerede **Ctrl+R** ile, terminal arayüzünün Genel Bakış sayfasında `r` ile, hızlı katmanda Enter ile ya da komut satırından başlatabilirsiniz:

```bash
argvus-backup run home                # şimdi yedekle
argvus-backup run home --dry-run      # her şeyi oku ve rapor ver, hiçbir şey kaydetme
```

Deneme çalıştırması geçmişe kaydedilmez. Bir yedek çalışırken pencere ve terminal arayüzü ilerlemesini gösterir; terminal arayüzünde `s` tuşu, durdurup durdurmayacağınızı sorar. Komut satırında Ctrl+C durdurur.

Her çalıştırma şu sonuçlardan biriyle biter:

- **Başarılı**: tüm dosyalar kaydedildi.
- **Eksik**: bir anlık görüntü kaydedildi, ancak bazı dosyalar okunamadı. Komut satırı 3 çıkış koduyla biter ve bir bildirim gönderilir.
- **İptal edildi**: çalıştırmayı durdurdunuz. Komut satırı 130 çıkış koduyla biter.
- **Başarısız**: çalıştırma tamamlanamadı. Bir bildirim gönderilir.

Aynı depo üzerinde iki işlem aynı anda çalışamaz. Başka bir pencereden, terminal arayüzünden, hızlı katmandan ya da zamanlayıcıdan başlatılan bir yedekleme, geri yükleme ya da saklama çalıştırması, depoyu başka bir işlem tutuyorsa reddedilir.

## Geri yükleme

Geri yükleme, bir profilin anlık görüntülerine göz atar: bir anlık görüntü seçersiniz, klasörlerine girersiniz, istediğiniz dosyaları işaretlersiniz, sonra işaretli öğeleri ya da hepsini geri yüklersiniz. Geri yükleme hedefi şunlardan biridir:

- **Yeni bir klasöre** (varsayılan): dosyalar, ana klasörünüzdeki yeni bir klasöre gider; klasör adı `Restored` ve ardından tarih ve saat olur. Klasörü değiştirebilirsiniz. Mevcut dosyalarınıza dokunulmaz.
- **Özgün dosyaların üzerine**: yedek sürümü, dosyaları yerlerinde değiştirir. Anlık görüntüden sonra değişen dosyalar değiştirilir ve bu geri alınamaz. ARGVUS Backup önce onay ister ve odak **İptal** düğmesindedir.

Komut satırından geri yükleme:

```bash
argvus-backup restore latest --target ~/Restored --include /home/me/Documents/report.odt
argvus-backup restore 4f2a9c1b --target /          # özgün dosyaların üzerine; önce sorar
```

Anlık görüntü bir kimlik, kısa kimlik veya `latest` olabilir. `--preset` aramayı tek bir profille sınırlar; verilmezse tüm profiller aranır. `--include` yalnızca o yolu geri yükler ve birden fazla kez verilebilir. `--target /` özgün dosyaların üzerine geri yükler ve önce sorar. Soruyu atlamak için `--yes` kullanın. Komut satırı yardımının belirttiği gibi, hedef olarak yeni ya da boş bir klasör önerilir.

## Saklama

Saklama, kaç eski anlık görüntünün tutulacağını belirler. **Varsayılan olarak kapalıdır**; siz açana kadar hiçbir şey silinmez. Açıldığında varsayılan olarak 7 günlük, 4 haftalık ve 6 aylık anlık görüntü tutulur; her sayıyı değiştirebilirsiniz. En az bir sayı sıfırdan büyük olmalıdır.

Saklamayı kendiniz çalıştırdığınızda ARGVUS Backup önce silinecek ve tutulacak anlık görüntülerin bir **önizlemesini** gösterir ve hiçbir şeyi silmeden önce onay ister. Zamanlanmış bir yedek, başarılı bir çalıştırmadan sonra saklamayı önizleme olmadan uygular ve yalnızca o profil için açıksa.

## Zamanlama

Bir profil zamanlamayla çalışabilir: her gün 03:00'te, her Pazar 03:00'te, her saat başı ya da `Mon..Fri 18:00` gibi özel bir systemd takvim ifadesiyle.

Zamanlamalar **systemd kullanıcı zamanlayıcılarını** kullanır; root erişimi gerekmez:

- Zamanlanmış her profilin bir zamanlayıcısı vardır: `argvus-backup@<profil>.timer`, `Persistent=true` ayarıyla. Bilgisayar kapalıyken kaçırılan bir çalıştırma bir sonraki açılışta yapılır. Her çalıştırmanın en fazla beş dakikalık rastgele bir gecikmesi vardır.
- Zamanlamanın kendisi bir drop-in dosyasıdır: `$XDG_CONFIG_HOME/systemd/user/argvus-backup@<profil>.timer.d/schedule.conf`; zamanlamayı kaydettiğinizde yazılır. Paket kendisi ana klasörünüze hiçbir şey yazmaz.
- Zamanlanmış yedekler düşük CPU önceliği ve boşta disk önceliğiyle çalışır; oturumunuzu yavaşlatmaz.
- Denetim zamanlayıcısı `argvus-backup-check.timer`, kullanıcı yöneticisi başladıktan on dakika sonra `argvus-backup status --notify` komutunu çalıştırır, ardından altı saatte bir çalıştırır. En az bir profil zamanlanmışsa etkin kalır. Gecikmiş yedekler için uyarır: zamanlanmış bir profilin son başarılı yedeği, zamanlamasının bir aralığı artı iki saatlik bir payı kadar eskiyse.

ARGVUS Backup, zamanlanmış ya da elle başlatılan bir çalıştırma **başarısız** olduğunda, **eksik** bittiğinde ya da zamanlanmış bir yedek **gecikmiş** olduğunda masaüstü bildirimi gönderir. Başarılı çalıştırmalar sessizdir; sonucu geçmişte kalır. İstemiyorsanız bildirimleri **Ayarlar**'dan kapatın.

İçe aktarılan bir profil kendi başına zamanlama başlatmaz: siz açana kadar zamanlaması kapalı kalır.

## Profilleri içe ve dışa aktarma

Bir profili **dışa aktarmak** için terminal arayüzünde `e` tuşunu kullanın (önerilen dosya adı `~/<kimlik>.toml`) ya da pencerede **Dışa aktar**'ı. Dışa aktarma; profilin kaynaklarını, dışlamalarını, hedefini ve zamanlamasını içeren basit bir TOML dosyasıdır.

Bir profili **içe aktarmak** için terminal arayüzünde `i` tuşunu ya da pencerede **İçe aktar**'ı kullanın. ARGVUS Backup dosyayı okur ve denetler, ardından ad, kaynaklar ve hedefle birlikte bir önizleme gösterir. Siz onaylayana kadar hiçbir şey kaydedilmez. Aynı kimliğe sahip bir profil zaten varsa, içe aktarılan profil yeni bir kimlik alır. İçe aktarma asla parola taşımaz: parola benzeri bir anahtar içeren dosya reddedilir.

## Geçmiş

Her yedek ve geri yükleme, sonucu ne olursa olsun kaydedilir. Geçmiş, `$XDG_STATE_HOME/argvus/backup/history/` içinde, profil başına bir dosya olarak (`<profil>.jsonl`) tutulur. Deneme çalıştırmaları kaydedilmez. **Geçmiş** sayfasında bir çalıştırmayı seçerek başlangıç zamanını, süresini, sonucunu, dosya sayısını ve boyutunu, anlık görüntüyü ve varsa hataları görebilirsiniz.

## Pencere

Pencerede beş sayfa vardır: **Genel Bakış**, **Profiller**, **Geri Yükle**, **Geçmiş** ve **Ayarlar**. Genel Bakış, seçili profili hedefi, deposunun durumu, son yedeği, sonraki yedeği ve kullanılan depolama alanını gösterir. Genel bakıştaki **Tahmini boyut** satırı arka planda ölçülür ve hedefteki boş alanı gösterir; ilk başarılı yedekten önce boyut sığmıyorsa uyarır. Ölçüm sırasında **Ölçülüyor…** ya da son başarılı yedeğin boyutu gösterilir. Hedefi olmayan bir profil de bunu gösterir; böylece bir disk seçmek kolaylaşır.

| Tuş | İşlem |
|---|---|
| Alt + 1 ila 5 | Bu numaralı sayfaya geç |
| Ctrl+R | Seçili profilin yedeğini başlat |
| Ctrl+S | Düzenlenen profili kaydet |
| Esc | Geri dön; Genel Bakış'ta pencereyi kapat |
| Ctrl+Q | Pencereyi kapat |

Uzun bir işlem sürerken pencereyi kapatmak önce onay ister ve kapanmadan işlemi durdurur.

## Terminal arayüzü

`argvus-backup --tui` ile başlatın. Aynı beş sayfası vardır; aralarında Tab, Shift+Tab ya da 1 ila 5 tuşlarıyla geçiş yapın.

| Tuş | İşlem |
|---|---|
| ↑ ↓, j k | Seçimi taşı |
| Home, End, PgUp, PgDn | İlk ya da son satıra git, ya da on satır kaydır |
| Enter | Seçili satırı etkinleştir |
| Esc | Geri dön |
| ? | Tüm tuşları göster |
| q, Ctrl+C | Çık |
| r | Genel Bakış: yedek başlat |
| s | Çalışan yedeği durdur (önce sorar) |
| u | Profiller: seçili profili Genel Bakış'ta kullan |
| n | Profiller: yeni profil |
| c | Profiller: seçili profili çoğalt |
| r | Profiller: seçili profilin adını değiştir |
| d | Profiller: kayıtlı bir profili sil (önce sorar); düzenleyicide seçili öğeyi kaldır |
| e | Profiller: seçili profili dışa aktar |
| i | Profiller: bir profil dosyasını içe aktar |
| Boşluk | Geri yükle: bir öğeyi işaretle ya da işareti kaldır |
| r | Geri yükle: işaretli öğeleri ya da seçili olanı geri yükle |
| a | Geri yükle: anlık görüntünün tamamını geri yükle |
| l | Geri yükle: anlık görüntüleri yeniden yükle |
| Backspace, Sol | Geri yükle: bir klasör yukarı çık |
| Ctrl+S | Düzenleyici: profili kaydet |

Geçmiş sayfasında bir satırda Enter, o çalıştırmanın ayrıntılarını gösterir.

## Hızlı katman

`argvus-backup quick` küçük bir katman açar; bu katman **Hızlı yedek** masaüstü eylemi olarak da kullanılabilir. Hedefi olan profilleri ve her deponun durumunu listeler. Ok tuşlarıyla birini seçin ve Enter'a basın: yedek başlar ve ilerlemesi gösterilir. Esc katmanı kapatır; bir yedek çalışırken ilk Esc durdurup durdurmayacağınızı sorar, ikinci Esc durdurur. Katmanı kapatmak, onun başlattığı yedeği durdurur. layer-shell destekleyen bir Wayland birleştiricisinde katman masaüstünün üstünde yüzer; aksi halde küçük, normal bir pencerdir.

## Arayüz seçimi

Seçenek verilmezse `argvus-backup` arayüzü şu sırayla seçer:

1. `--gui` ya da `--tui` seçeneği.
2. ARGVUS kuruluysa, ARGVUS Denetim Merkezi'ndeki seçim: Görünüm → Uygulama Stili → Uygulama Arayüzleri → ARGVUS Backup (ya da `argvus control-center appearance backup`).
3. ARGVUS yoksa, `config.toml` içindeki `interface` ayarı (`gui` ya da `tui`).
4. Ekran kullanılabiliyorsa (`WAYLAND_DISPLAY` ya da `DISPLAY`) pencere, yoksa terminal arayüzü.

ARGVUS kuruluyken seçim Denetim Merkezi ile paylaşılır ve **Ayarlar** sayfası bunu belirtir. ARGVUS yüzen pencereler modundaysa terminal arayüzü yerine pencere açılır. Terminal arayüzü bir terminalin dışından başlatıldığında, örneğin uygulama menüsünden, ARGVUS Backup bunun için `argvus tui-terminal` aracılığıyla bir terminal penceresi açar; bunun için `argvus` paketi gerekir.

### Tek pencere

Her arayüz yalnızca bir kez açılır. Pencere zaten açıksa `argvus-backup` (veya `argvus-backup --gui`) yeniden başlatıldığında o pencere öne getirilir ve Hyprland, pencerenin bulunduğu çalışma alanına geçer. Terminal arayüzü de terminal penceresi zaten açıksa aynı şekilde davranır. `$XDG_RUNTIME_DIR` içindeki başlatma kilidi, iki hızlı başlatmanın iki terminal penceresi açmasını da engeller. Hyprland dışında ARGVUS açık pencereyi bulamaz ya da odaklayamaz: pencere bu durumda, açık olanı öne çıkaran GApplication'a güvenir ve kilit yalnızca terminal penceresinin başladığı anı kapsar. Zaten açık bir terminalin içinde başlatılan terminal arayüzü her zaman o terminalde çalışır. Hızlı katman kendi kimliğine sahiptir ve bu durumdan etkilenmez.

## Ayarlar

Pencerede ya da terminal arayüzünde sayfasından **Ayarlar**'ı açın. Ayarlar yalnızca kaydettiğinizde `config.toml` dosyasına yazılır:

- **Arayüz**: hiçbir seçenek verilmediğinde kullanılan pencere ya da terminal arayüzü. ARGVUS denetliyorsa ARGVUS ile paylaşıldığı gösterilir.
- **Bildirimler**: başarısız, eksik ve gecikmiş yedekler için masaüstü bildirimi gönderilip gönderilmeyeceği.

Sayfa ayrıca profil ve geçmiş klasörlerini de gösterir.

## Verilerinizin yeri

```text
~/.config/argvus/backup/                 (ya da $XDG_CONFIG_HOME/argvus/backup/)
├── config.toml                          ayarlar; yalnızca kaydettiğinizde yazılır
└── presets/<id>.toml                    kayıtlı profiller

~/.local/state/argvus/backup/            (ya da $XDG_STATE_HOME/argvus/backup/)
└── history/<id>.jsonl                   çalıştırma geçmişi; profil başına bir dosya

~/.config/systemd/user/argvus-backup@<id>.timer.d/schedule.conf
                                         bir profilin zamanlaması (zamanlanmışsa)
$XDG_RUNTIME_DIR/argvus-backup/          depo kilitleri (XDG_RUNTIME_DIR yoksa durum klasöründe)
$XDG_RUNTIME_DIR/argvus-backup-tui.lock  terminal penceresinin başlatma kilidi (XDG_RUNTIME_DIR yoksa /tmp içinde)
```

Depo kendisi seçtiğiniz yerdedir: bir klasör, harici bir disk ya da bir sunucu. Yedekleriniz oraya kaydedilir, bu klasörlere değil.

## Komut satırı başvurusu

| Komut | Amaç |
|---|---|
| `argvus-backup` | Seçenek ya da ayarla seçilen arayüzü aç |
| `argvus-backup --gui`, `--tui` | Pencereyi ya da terminal arayüzünü aç |
| `argvus-backup quick` | Hızlı katmanı aç |
| `argvus-backup presets [--json]` | Profilleri listele: kimlik, ad, hedef ve zamanlama |
| `argvus-backup run PROFİL [--dry-run]` | Bir profilin yedeğini şimdi al; `--dry-run` hiçbir şey kaydetmez |
| `argvus-backup snapshots PROFİL [--json]` | Bir profilin anlık görüntülerini listele, en yenisi önce |
| `argvus-backup restore ANLIK_GÖRÜNTÜ --target KLASÖR [--preset PROFİL] [--include YOL]... [--yes]` | Bir anlık görüntüyü ya da bir bölümünü bir klasöre geri yükle |
| `argvus-backup status [--json] [--notify]` | Her profilin son yedeğini göster; `--notify` her gecikmiş yedek için bildirim gönderir; `--json` her profile `estimated_bytes` alanını ekler; bu, son başarılı yedeğin okuduğu boyuttur, yoksa `null` |

`PROFİL` profilin kimliği ya da adıdır. `ANLIK_GÖRÜNTÜ` bir kimlik, kısa kimlik ya da `latest` olabilir. `--json`, aynı bilgiyi JSON olarak yazdırır; betikler için.

`argvus` paketi kuruluyken `argvus backup` aynı komutu aynı argümanlarla çalıştırır. `argvus-backup` paketi yoksa durur ve `sudo pacman -S argvus-backup` gösterir.

## Paketler

`argvus-backup` paketi şunları kurar:

- programı `/usr/lib/argvus/commands/backup` olarak, `/usr/bin/argvus-backup` bağlantısıyla;
- **Terminalde aç** ve **Hızlı yedek** eylemleriyle `org.argvus.Backup.desktop` masaüstü girdisini ve simgelerini;
- `argvus-backup@.service`, `argvus-backup@.timer`, `argvus-backup-check.service` ve `argvus-backup-check.timer` systemd kullanıcı birimlerini;
- `/usr/share/argvus/i18n/` altında 18 dilde dil kataloglarını.

`restic`, `dbus`, `gtk4`, `gtk4-layer-shell`, `glib2` ve `hicolor-icon-theme` paketlerine bağlıdır. İsteğe bağlı olanlar: `argvus` (`argvus backup` komutu, ARGVUS teması ve dili ile terminal arayüzünün terminal penceresi), `openssh` (SFTP hedefleri) ve `gnome-keyring` ya da `kwallet` (depo parolalarını tutan bir Secret Service sağlayıcısı). Paketi kurmak ana klasörünüze asla yazmaz.

## Sorun giderme

- **"Disk not connected"**: depoyu içeren harici diski bağlayın, sonra yeniden deneyin. ARGVUS Backup onun yerine asla başka bir diske yazmaz.
- **"Not set up"**: depo parolası anahtarlıkta yok. Mevcut bir depoya bağlanın ya da yenisini oluşturun.
- **Depo meşgul olduğu için çalıştırma reddedildi**: başka bir yedekleme, geri yükleme ya da saklama çalıştırması depoyu kullanıyor. Bitmesini bekleyin.
- **SFTP hemen başarısız oluyor**: SSH anahtarının `ssh-agent` içinde yüklü olduğunu denetleyin ve sunucunun anahtar parmak izini kabul etmek için bir kez `ssh kullanıcı@sunucu` ile bağlanın.
- **Bildirim gelmiyor**: **Bildirimler** ayarını denetleyin ve oturumunuzda bir bildirim hizmetinin çalıştığından emin olun.
- **"Hedef, yedeklenecek klasörlerden biri ya da birini içeriyor"**: bunların dışında bir klasör seçin. Bunu yapana kadar profil kaydedilemez; depo oluşturulmaz ve yedek alınmaz.
