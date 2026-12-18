---
title: ARGVUS Backup
description: Dateien mit restic sichern und wiederherstellen, im Fenster oder im Terminal.
---

# ARGVUS Backup

ARGVUS Backup sichert die Dateien, die du auswählst, und stellt sie wieder her, wenn du sie brauchst. Als Motor nutzt es [restic](https://restic.net/): restic übernimmt die Verschlüsselung und die Deduplizierung, daher hat ARGVUS Backup kein eigenes Sicherungsformat. Es gibt ein Fenster (GTK 4), eine Terminal-Oberfläche (Ratatui) und ein Schnell-Overlay, und alle zeigen dieselben Profile und dieselben Sicherungen.

ARGVUS Backup ist ein eigenständiges Projekt. Es funktioniert ohne den ARGVUS-Desktop. Wenn das Paket `argvus` installiert ist, führt `argvus backup` es ebenfalls aus, und die Wahl zwischen Fenster und Terminal folgt der ARGVUS-Systemsteuerung.

```bash
argvus-backup                  # Fenster, oder die Terminal-Oberfläche ohne Anzeige
argvus-backup --gui            # Fenster
argvus-backup --tui            # Terminal-Oberfläche
argvus-backup quick            # kleines Overlay, um eine Sicherung zu starten
argvus-backup presets          # Profile auflisten
argvus-backup run home         # Profil „home“ jetzt sichern
argvus-backup status           # letzte Sicherung und nächster Lauf jedes Profils
```

## Profile

Ein **Profil** legt fest, was gesichert wird, wohin es kommt, wann es läuft und wie lange alte Kopien aufbewahrt werden. ARGVUS Backup hat fünf eingebaute Profile:

| Profil | Enthält |
|---|---|
| Full HOME | Deinen gesamten Home-Ordner |
| Essentials | Dokumente, Bilder, Videos und Musik |
| Settings | `~/.config`, `~/.local/share` und deine Dotfiles |
| Development | `~/Projects`, ohne `target`- und `node_modules`-Ordner |
| Keys and access | `~/.ssh` und `~/.gnupg` |

Ein eingebautes Profil wird aufgelistet, bis du es speicherst. Beim Speichern oder Duplizieren entsteht eine Datei in deiner Konfiguration; ein gespeichertes Profil mit derselben ID ersetzt das eingebaute. Ein eingebautes Profil kann nicht gelöscht werden: dupliziere es, um dein eigenes zu erstellen. **Das Löschen eines Profils löscht nie seine Sicherungen**; sie bleiben im Repository.

Im Profil-Editor legst du fest:

- **Einbezogen**: Ordner und Quellen wie `~/Ordner`, `/Pfad`, `home`, `dotfiles` oder `xdg:documents`.
- **Ausgeschlossen**: Muster wie `*.tmp`, `~/Videos/raw` oder `node_modules`.
- **Standardausschlüsse**: Schalter für die unten aufgeführten Ausschlüsse.
- **Ziel**, **Zeitplan** und **Aufbewahrung**.

Die Standardausschlüsse sind: `~/.cache`, der Papierkorb des Desktops, `node_modules`-Ordner, Rust-`target`-Ordner, Steam-Spielbibliotheken (`steamapps`), FUSE-Einhängungen wie das Laufwerk von ARGVUS Connect und das Sicherungsziel selbst, wenn es in einem gesicherten Ordner liegt. Jeder außer dem Sicherungsziel selbst lässt sich für ein einzelnes Profil abschalten; das Ziel ist immer ausgeschlossen, damit sich ein Repository nie selbst sichert. Der Editor misst die Größe eines Profils, wenn du es verlangst (Enter in der Terminal-Oberfläche), damit du siehst, was ein Lauf lesen wird.

## Ziele

Das Ziel eines Profils enthält ein restic-Repository. Es gibt zwei Arten:

- **Ordner oder externe Festplatte**: ein lokaler Ordner. Bei einem Ordner auf einer externen Festplatte merkt sich ARGVUS Backup das Dateisystem dieser Platte, wenn du das Ziel wählst, und jeder Lauf prüft, dass genau diese Platte eingehängt ist. Ist die Platte nicht angeschlossen, zeigt das Profil „Disk not connected“ und der Lauf endet. Ein Repository wird nie auf der falschen Platte angelegt.
- **Server (SFTP)**: `benutzer@server:/ordner`, oder `benutzer@server:2222:/ordner` mit Port. ARGVUS Backup startet `ssh` im Batch-Modus, der nie eine Rückfrage stellt. Der SSH-Schlüssel muss vorher im `ssh-agent` geladen sein, und der Host-Schlüssel des Servers muss bereits bekannt sein. Andernfalls schlägt der Lauf sofort fehl.

Liegen die Quellen und das Ziel auf derselben Platte, warnt ARGVUS Backup, denn eine Kopie auf dieser Platte geht zusammen mit dem Original verloren, wenn die Platte ausfällt.

Bevor ein Ziel verwendet wird, misst ARGVUS Backup das Profil (das Messen lässt sich abbrechen) und zeigt die geschätzte Größe und Dateizahl der ersten Sicherung, den freien Speicher am Ziel und alle Warnungen. Es warnt, wenn die erste Sicherung nicht passt, und wenn das Ziel auf demselben Datenträger liegt wie die Dateien. Die Warnung zum selben Datenträger wird beim Anlegen eines Repositorys wiederholt; `run` in der Befehlszeile gibt sie nur aus, damit geplante Sicherungen weiterlaufen. Der freie Speicher eines SFTP-Servers oder eines nicht verbundenen Datenträgers ist unbekannt. Das Ziel wird erst verwendet, nachdem du **Dieses Ziel verwenden** gewählt hast; wird eine Warnung angezeigt, hat **Abbrechen** den Fokus. Die Größe ist eine obere Schätzung für die erste Sicherung; spätere speichern nur die Änderungen.

Ein lokales Ziel, das einer der zu sichernden Ordner ist oder einen davon enthält, wird beim Speichern des Profils, beim Anlegen des Repositorys und beim Starten einer Sicherung abgelehnt. Ein Repository, das bereits an einer solchen Stelle liegt, lässt sich weiterhin lesen und wiederherstellen.

## Repository-Passwort

Beim Anlegen eines Repositorys wird das Passwort zweimal abgefragt, danach folgt eine Warnung: Das Passwort verschlüsselt jede Sicherung, und wer es verliert, kann die Sicherungen nicht mehr wiederherstellen, weder ARGVUS noch restic. Schreibe es dir an einem sicheren Ort auf.

- Das Passwort wird nur im **Secret Service** gespeichert (dein Schlüsselbund, zum Beispiel GNOME Keyring oder KWallet) und über die Umgebung an restic übergeben.
- Es erscheint nie in einer Profil-Datei, in `config.toml`, im Verlauf, in einem Protokoll oder in einer Befehlszeile.
- Profile, die dasselbe Repository nutzen, teilen sich sein Passwort.
- Ist der Secret Service nicht erreichbar, kann ARGVUS Backup das Passwort nicht lesen, und das Repository wird als nicht eingerichtet angezeigt.

Beim Verbinden mit einem bestehenden Repository wird das Passwort auf dieselbe Weise abgefragt.

## Sichern

Einen Lauf startest du mit **Strg+R** im Fenster, mit `r` auf der Übersicht der Terminal-Oberfläche, mit Enter im Schnell-Overlay oder auf der Befehlszeile:

```bash
argvus-backup run home                # jetzt sichern
argvus-backup run home --dry-run      # alles lesen und melden, nichts speichern
```

Ein Probelauf wird nicht im Verlauf festgehalten. Während eine Sicherung läuft, zeigen Fenster und Terminal-Oberfläche ihren Fortschritt; `s` in der Terminal-Oberfläche fragt, ob sie gestoppt werden soll. Auf der Befehlszeile stoppt Strg+C den Lauf.

Jeder Lauf endet mit einem dieser Ergebnisse:

- **Erfolgreich**: Alle Dateien wurden gesichert.
- **Unvollständig**: Ein Snapshot wurde gespeichert, aber einige Dateien konnten nicht gelesen werden. Die Befehlszeile endet mit Code 3, und eine Benachrichtigung wird gesendet.
- **Abgebrochen**: Du hast den Lauf gestoppt. Die Befehlszeile endet mit Code 130.
- **Fehlgeschlagen**: Der Lauf wurde nicht beendet. Eine Benachrichtigung wird gesendet.

Zwei Vorgänge auf demselben Repository können nicht gleichzeitig laufen. Eine Sicherung, eine Wiederherstellung oder ein Aufbewahrungslauf aus einem anderen Fenster, der Terminal-Oberfläche, dem Schnell-Overlay oder dem Timer wird abgelehnt, solange ein anderer das Repository belegt.

## Wiederherstellen

Die Wiederherstellung durchsucht die Snapshots eines Profils: Du wählst einen Snapshot, gehst in seine Ordner, markierst die gewünschten Dateien und stellst die markierten Einträge oder alles wieder her. Als Ziel gibt es:

- **In einen neuen Ordner** (Standard): Die Dateien landen in einem neuen Ordner in deinem Home-Verzeichnis, benannt `Restored` mit Datum und Uhrzeit. Du kannst den Ordner ändern. Deine aktuellen Dateien bleiben unberührt.
- **Über die Originaldateien**: Die Sicherungsversion ersetzt die Dateien an ihrem Platz. Dateien, die seit dem Snapshot geändert wurden, werden ersetzt, und das lässt sich nicht rückgängig machen. ARGVUS Backup fragt zuerst nach, und **Abbrechen** hat den Fokus.

Wiederherstellung auf der Befehlszeile:

```bash
argvus-backup restore latest --target ~/Restored --include /home/me/Documents/report.odt
argvus-backup restore 4f2a9c1b --target /          # über die Originaldateien, fragt vorher nach
```

Der Snapshot kann eine ID, eine Kurz-ID oder `latest` sein. `--preset` begrenzt die Suche auf ein Profil; ohne sie werden alle durchsucht. `--include` stellt nur diesen Pfad wieder her, und du kannst die Option wiederholen. `--target /` stellt über die Originaldateien wieder her und fragt vorher nach. Mit `--yes` entfällt die Rückfrage. Ein neuer oder leerer Ordner ist als Ziel empfohlen, wie die Hilfe der Befehlszeile sagt.

## Aufbewahrung

Die Aufbewahrung legt fest, wie viele alte Snapshots bleiben. Sie ist **standardmäßig aus**, daher wird nichts entfernt, solange du sie nicht einschaltest. Eingeschaltet behalten die Vorgaben 7 tägliche, 4 wöchentliche und 6 monatliche Snapshots, und du kannst jede Zahl ändern. Mindestens eine Zahl muss größer als null sein.

Wenn du die Aufbewahrung selbst ausführst, zeigt ARGVUS Backup zuerst eine **Vorschau** der Snapshots, die entfernt bzw. behalten würden, und fragt, bevor etwas entfernt wird. Eine geplante Sicherung wendet die Aufbewahrung nach einem erfolgreichen Lauf an, ohne Vorschau, und nur wenn sie für dieses Profil eingeschaltet ist.

## Zeitplan

Ein Profil kann nach Zeitplan laufen: täglich um 03:00, wöchentlich sonntags um 03:00, stündlich oder mit einem eigenen Kalenderausdruck von systemd, wie `Mon..Fri 18:00`.

Zeitpläne nutzen **systemd-Benutzer-Timer**; dafür ist kein Root-Zugriff nötig:

- Jedes geplante Profil hat einen Timer, `argvus-backup@<profil>.timer`, mit `Persistent=true`. Ein Lauf, der verpasst wurde, während der Computer aus war, findet beim nächsten Start statt. Jeder Lauf hat eine Zufallsverzögerung von bis zu fünf Minuten.
- Der Zeitplan selbst ist eine Drop-in-Datei, `$XDG_CONFIG_HOME/systemd/user/argvus-backup@<profil>.timer.d/schedule.conf`, die beim Speichern des Zeitplans geschrieben wird. Das Paket selbst schreibt nichts in dein Home-Verzeichnis.
- Geplante Sicherungen laufen mit niedriger CPU-Priorität und Leerlauf-Priorität für die Festplatte, damit sie die Sitzung nicht ausbremsen.
- Der Prüf-Timer, `argvus-backup-check.timer`, führt `argvus-backup status --notify` zehn Minuten nach dem Start des Benutzer-Managers und danach alle sechs Stunden aus. Er ist eingeschaltet, solange mindestens ein Profil geplant ist. Er warnt vor überfälligen Sicherungen: ein geplantes Profil, dessen letzte erfolgreiche Sicherung älter ist als ein Intervall seines Zeitplans plus zwei Stunden Reserve.

ARGVUS Backup sendet eine Desktop-Benachrichtigung, wenn ein geplanter oder manueller Lauf **fehlschlägt**, **unvollständig** endet oder eine geplante Sicherung **überfällig** ist. Erfolgreiche Läufe sind still; ihr Ergebnis steht im Verlauf. Schalte die Benachrichtigungen unter **Einstellungen** ab, wenn du sie nicht willst.

Ein importiertes Profil startet nie von selbst einen Zeitplan: sein Zeitplan bleibt aus, bis du ihn einschaltest.

## Profile importieren und exportieren

Zum **Exportieren** eines Profils nutzt du `e` in der Terminal-Oberfläche (der vorgeschlagene Dateiname ist `~/<id>.toml`) oder **Exportieren** im Fenster. Der Export ist eine einfache TOML-Datei mit den Quellen, Ausschlüssen, dem Ziel und dem Zeitplan des Profils.

Zum **Importieren** eines Profils nutzt du `i` in der Terminal-Oberfläche oder **Importieren** im Fenster. ARGVUS Backup liest die Datei, prüft sie und zeigt dann eine Vorschau mit Name, Quellen und Ziel. Erst nach deiner Bestätigung wird etwas gespeichert. Gibt es bereits ein Profil mit derselben ID, erhält das importierte eine neue ID. Der Import trägt nie ein Passwort: Eine Datei mit einem passwortähnlichen Schlüssel wird abgelehnt.

## Verlauf

Jede Sicherung und Wiederherstellung wird festgehalten, unabhängig vom Ergebnis. Der Verlauf liegt in `$XDG_STATE_HOME/argvus/backup/history/`, mit einer Datei pro Profil (`<profil>.jsonl`). Probeläufe werden nicht festgehalten. Auf der Seite **Verlauf** wählst du einen Lauf aus, um Startzeit, Dauer, Ergebnis, Anzahl und Größe der Dateien, den Snapshot und eventuelle Fehler zu sehen.

## Fenster

Das Fenster hat fünf Seiten: **Übersicht**, **Profile**, **Wiederherstellen**, **Verlauf** und **Einstellungen**. Die Übersicht zeigt das gewählte Profil mit seinem Ziel, dem Zustand seines Repositorys, der letzten Sicherung, der nächsten Sicherung und dem belegten Speicher. Die Zeile **Geschätzte Größe** der Übersicht wird im Hintergrund gemessen und zeigt den freien Speicher am Ziel; vor der ersten erfolgreichen Sicherung warnt sie, wenn die Größe nicht passt. Während gemessen wird, zeigt sie **Wird gemessen…** oder die Größe der letzten erfolgreichen Sicherung. Auch ein Profil ohne Ziel zeigt sie, damit du einen Datenträger auswählen kannst.

| Taste | Aktion |
|---|---|
| Alt + 1 bis 5 | Zur Seite mit dieser Nummer wechseln |
| Strg+R | Sicherung des gewählten Profils starten |
| Strg+S | Das gerade bearbeitete Profil speichern |
| Esc | Zurück; auf der Übersicht das Fenster schließen |
| Strg+Q | Fenster schließen |

Wird das Fenster geschlossen, während ein langer Vorgang läuft, fragt es zuerst nach und stoppt den Vorgang, bevor es schließt.

## Terminal-Oberfläche

Starte sie mit `argvus-backup --tui`. Sie hat dieselben fünf Seiten; du wechselst mit Tab, Umschalt+Tab oder den Tasten 1 bis 5.

| Taste | Aktion |
|---|---|
| ↑ ↓, j k | Auswahl bewegen |
| Pos1, Ende, Bild↑, Bild↓ | Zur ersten oder letzten Zeile springen, oder zehn Zeilen bewegen |
| Enter | Gewählte Zeile aktivieren |
| Esc | Zurück |
| ? | Alle Tasten anzeigen |
| q, Strg+C | Beenden |
| r | Übersicht: Sicherung starten |
| s | Laufende Sicherung stoppen (fragt vorher) |
| u | Profile: gewähltes Profil auf der Übersicht verwenden |
| n | Profile: neues Profil |
| c | Profile: gewähltes Profil duplizieren |
| r | Profile: gewähltes Profil umbenennen |
| d | Profile: gespeichertes Profil löschen (fragt vorher); im Editor den gewählten Eintrag entfernen |
| e | Profile: gewähltes Profil exportieren |
| i | Profile: Profildatei importieren |
| Leertaste | Wiederherstellen: Eintrag markieren oder Markierung aufheben |
| r | Wiederherstellen: markierte Einträge oder den gewählten wiederherstellen |
| a | Wiederherstellen: alles im Snapshot wiederherstellen |
| l | Wiederherstellen: Snapshots neu laden |
| Rücktaste, Links | Wiederherstellen: einen Ordner nach oben |
| Strg+S | Editor: Profil speichern |

Enter auf einer Zeile des Verlaufs zeigt die Details dieses Laufs.

## Schnell-Overlay

`argvus-backup quick` öffnet ein kleines Overlay, das auch als Desktop-Aktion **Schnellsicherung** verfügbar ist. Es listet die Profile mit einem Ziel und den Zustand jedes Repositorys. Wähle eines mit den Pfeiltasten und drücke Enter: Die Sicherung startet und ihr Fortschritt wird angezeigt. Esc schließt das Overlay; läuft gerade eine Sicherung, fragt das erste Esc, ob sie gestoppt werden soll, und ein zweites Esc stoppt sie. Das Schließen des Overlays stoppt eine Sicherung, die es gestartet hat. Unter einem Wayland-Compositor mit layer-shell schwebt das Overlay über dem Desktop; sonst ist es ein kleines normales Fenster.

## Wahl der Oberfläche

Ohne Option wählt `argvus-backup` die Oberfläche in dieser Reihenfolge:

1. Die Option `--gui` oder `--tui`.
2. Mit installiertem ARGVUS die Wahl in der ARGVUS-Systemsteuerung: Darstellung → Anwendungsstil → Anwendungsoberflächen → ARGVUS Backup (oder `argvus control-center appearance backup`).
3. Ohne ARGVUS die Einstellung `interface` in `config.toml` (`gui` oder `tui`).
4. Das Fenster, wenn eine Anzeige verfügbar ist (`WAYLAND_DISPLAY` oder `DISPLAY`), sonst die Terminal-Oberfläche.

Mit installiertem ARGVUS wird die Wahl mit der Systemsteuerung geteilt, und die Seite **Einstellungen** zeigt das an. Im schwebenden Fenstermodus von ARGVUS öffnet sich das Fenster statt der Terminal-Oberfläche. Wird die Terminal-Oberfläche außerhalb eines Terminals gestartet, etwa aus dem Anwendungsmenü, öffnet ARGVUS Backup dafür ein Terminalfenster über `argvus tui-terminal`; das braucht das Paket `argvus`.

### Ein Fenster

Jede Oberfläche öffnet sich nur einmal. Ist das Fenster bereits offen, holt ein erneuter Start (`argvus-backup` oder `argvus-backup --gui`) dieses Fenster nach vorn, und Hyprland wechselt zu dem Arbeitsbereich, in dem es liegt. Bei der Terminal-Oberfläche ist es genauso, wenn ihr Terminalfenster schon offen ist. Eine Startsperre in `$XDG_RUNTIME_DIR` verhindert außerdem, dass zwei schnelle Starts zwei Terminalfenster öffnen. Außerhalb von Hyprland kann ARGVUS ein offenes Fenster nicht finden oder fokussieren: Das Fenster verlässt sich dann auf GApplication, das das offene Fenster nach vorn holt, und die Sperre gilt nur für den Moment, in dem das Terminalfenster startet. Eine Terminal-Oberfläche, die in einem bereits vorhandenen Terminal gestartet wird, läuft immer dort. Das Schnell-Overlay hat eine eigene Kennung und ist davon nicht betroffen.

## Einstellungen

Öffne **Einstellungen** über ihre Seite im Fenster oder in der Terminal-Oberfläche. Die Einstellungen werden nur gespeichert, wenn du sie speicherst, in `config.toml`:

- **Oberfläche**: Fenster oder Terminal-Oberfläche, wenn keine Option angegeben ist. Sie wird als mit ARGVUS geteilt angezeigt, wenn ARGVUS sie steuert.
- **Benachrichtigungen**: ob fehlgeschlagene, unvollständige und überfällige Sicherungen eine Desktop-Benachrichtigung senden.

Die Seite zeigt außerdem die Ordner der Profile und des Verlaufs.

## Wo deine Daten liegen

```text
~/.config/argvus/backup/                 (oder $XDG_CONFIG_HOME/argvus/backup/)
├── config.toml                          Einstellungen, nur beim Speichern geschrieben
└── presets/<id>.toml                    gespeicherte Profile

~/.local/state/argvus/backup/            (oder $XDG_STATE_HOME/argvus/backup/)
└── history/<id>.jsonl                   Laufverlauf, eine Datei pro Profil

~/.config/systemd/user/argvus-backup@<id>.timer.d/schedule.conf
                                         Zeitplan eines Profils, wenn es geplant ist
$XDG_RUNTIME_DIR/argvus-backup/          Sperren der Repositorys (ohne XDG_RUNTIME_DIR im Statusordner)
$XDG_RUNTIME_DIR/argvus-backup-tui.lock  Startsperre des Terminalfensters (ohne XDG_RUNTIME_DIR in /tmp)
```

Das Repository selbst liegt dort, wo du es gewählt hast: in einem Ordner, auf einer externen Festplatte oder auf einem Server. Deine Sicherungen liegen dort, nicht in diesen Ordnern.

## Referenz der Befehlszeile

| Befehl | Zweck |
|---|---|
| `argvus-backup` | Die Oberfläche öffnen, die Option oder Einstellung wählt |
| `argvus-backup --gui`, `--tui` | Fenster oder Terminal-Oberfläche öffnen |
| `argvus-backup quick` | Schnell-Overlay öffnen |
| `argvus-backup presets [--json]` | Profile auflisten: ID, Name, Ziel und Zeitplan |
| `argvus-backup run PROFIL [--dry-run]` | Profil jetzt sichern; `--dry-run` speichert nichts |
| `argvus-backup snapshots PROFIL [--json]` | Snapshots eines Profils auflisten, neueste zuerst |
| `argvus-backup restore SNAPSHOT --target ORDNER [--preset PROFIL] [--include PFAD]... [--yes]` | Snapshot oder einen Teil davon in einen Ordner wiederherstellen |
| `argvus-backup status [--json] [--notify]` | Letzte Sicherung jedes Profils anzeigen; `--notify` sendet für jede überfällige Sicherung eine Benachrichtigung; mit `--json` erhält jedes Profil das Feld `estimated_bytes`, die Größe der Dateien, die die letzte erfolgreiche Sicherung gelesen hat, oder `null` |

`PROFIL` ist die Profil-ID oder ihr Name. `SNAPSHOT` ist eine ID, eine Kurz-ID oder `latest`. `--json` gibt dieselben Angaben als JSON aus, für Skripte.

`argvus backup` führt denselben Befehl mit denselben Argumenten aus, wenn das Paket `argvus` installiert ist. Ohne das Paket `argvus-backup` bricht es ab und zeigt `sudo pacman -S argvus-backup`.

## Pakete

Das Paket `argvus-backup` installiert:

- das Programm als `/usr/lib/argvus/commands/backup`, mit dem Link `/usr/bin/argvus-backup`;
- den Desktop-Eintrag `org.argvus.Backup.desktop` mit den Aktionen **Im Terminal öffnen** und **Schnellsicherung**, und seine Symbole;
- die systemd-Benutzer-Units `argvus-backup@.service`, `argvus-backup@.timer`, `argvus-backup-check.service` und `argvus-backup-check.timer`;
- die Sprachkataloge unter `/usr/share/argvus/i18n/`, in 18 Sprachen.

Es hängt von `restic`, `dbus`, `gtk4`, `gtk4-layer-shell`, `glib2` und `hicolor-icon-theme` ab. Optional sind `argvus` (der Befehl `argvus backup`, das ARGVUS-Design und die Sprache sowie das Terminalfenster der Terminal-Oberfläche), `openssh` (SFTP-Ziele) und `gnome-keyring` oder `kwallet` (ein Secret-Service-Anbieter, der die Repository-Passwörter hält). Die Installation des Pakets schreibt nie in dein Home-Verzeichnis.

## Fehlerbehebung

- **„Disk not connected“**: Schließe die externe Festplatte an, auf der das Repository liegt, und versuche es erneut. ARGVUS Backup schreibt nie stattdessen auf eine andere Platte.
- **„Not set up“**: Das Repository-Passwort ist nicht im Schlüsselbund. Verbinde dich mit dem bestehenden Repository oder lege ein neues an.
- **Ein Lauf wird abgelehnt, weil das Repository belegt ist**: Ein anderer Sicherungs-, Wiederherstellungs- oder Aufbewahrungslauf nutzt das Repository. Warte, bis er fertig ist.
- **SFTP schlägt sofort fehl**: Prüfe, dass der SSH-Schlüssel im `ssh-agent` geladen ist, und verbinde dich einmal mit `ssh benutzer@server`, um den Host-Schlüssel des Servers zu akzeptieren.
- **Keine Benachrichtigungen**: Prüfe die Einstellung **Benachrichtigungen** und ob in deiner Sitzung ein Benachrichtigungsdienst läuft.
- **"Das Ziel ist einer der zu sichernden Ordner oder enthält einen davon"**: Wähle einen Ordner außerhalb davon. Das Profil lässt sich nicht speichern, und es wird kein Repository angelegt oder gesichert, bis du das tust.
