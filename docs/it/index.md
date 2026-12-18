---
title: ARGVUS Backup
description: Esegui il backup dei tuoi file con restic e ripristinali, in una finestra o nel terminale.
---

# ARGVUS Backup

ARGVUS Backup esegue il backup dei file che scegli e li ripristina quando ti servono. Usa [restic](https://restic.net/) come motore: restic si occupa della cifratura e della deduplicazione, quindi ARGVUS Backup non ha un formato di backup proprio. Ha una finestra (GTK 4), un'interfaccia da terminale (Ratatui) e una sovrapposizione rapida, e tutte mostrano gli stessi profili e gli stessi backup.

ARGVUS Backup è un progetto indipendente. Funziona senza il desktop ARGVUS. Quando il pacchetto `argvus` è installato, `argvus backup` lo esegue anch'esso, e la scelta tra finestra e terminale segue il Centro di controllo ARGVUS.

```bash
argvus-backup                  # finestra, oppure l'interfaccia da terminale senza schermo
argvus-backup --gui            # finestra
argvus-backup --tui            # interfaccia da terminale
argvus-backup quick            # piccola sovrapposizione per avviare un backup
argvus-backup presets          # elenca i profili
argvus-backup run home         # esegui ora il backup del profilo «home»
argvus-backup status           # ultimo backup e prossima esecuzione di ogni profilo
```

## Profili

Un **profilo** stabilisce cosa salvare, dove conservarlo, quando eseguirlo e per quanto tempo tenere le copie vecchie. ARGVUS Backup include cinque profili predefiniti:

| Profilo | Cosa include |
|---|---|
| Full HOME | L'intera cartella home |
| Essentials | Documenti, Immagini, Video e Musica |
| Settings | `~/.config`, `~/.local/share` e i dotfile |
| Development | `~/Projects`, senza le cartelle `target` e `node_modules` |
| Keys and access | `~/.ssh` e `~/.gnupg` |

Un profilo predefinito resta nell'elenco finché non lo salvi. Salvarlo o duplicarlo scrive un file nella configurazione; un profilo salvato con lo stesso id sostituisce quello predefinito. Un profilo predefinito non può essere eliminato: duplicalo per creare il tuo. **Eliminare un profilo non cancella mai i suoi backup**; restano nel repository.

Nell'editor dei profili imposti:

- **Incluso**: cartelle e sorgenti come `~/cartella`, `/percorso`, `home`, `dotfiles` o `xdg:documents`.
- **Escluso**: pattern come `*.tmp`, `~/Videos/raw` o `node_modules`.
- **Esclusioni predefinite**: interruttori per le esclusioni elencate sotto.
- **Destinazione**, **Pianificazione** e **Conservazione**.

Le esclusioni predefinite sono: `~/.cache`, il cestino del desktop, le cartelle `node_modules`, le cartelle `target` di Rust, le librerie di giochi Steam (`steamapps`), i mount FUSE come il disco di ARGVUS Connect, e la destinazione stessa quando si trova in una cartella sottoposta a backup. Ognuna, tranne la destinazione stessa dei backup, si può disattivare per un singolo profilo; la destinazione è sempre esclusa, così un repository non fa il backup di sé stesso. L'editor misura la dimensione di un profilo quando lo chiedi (Invio nell'interfaccia da terminale), così vedi cosa leggerà un'esecuzione.

## Destinazioni

La destinazione di un profilo contiene un repository restic. Ce ne sono due tipi:

- **Cartella o disco esterno**: una cartella locale. Per una cartella su un disco esterno, ARGVUS Backup registra il file system di quel disco quando scegli la destinazione, e ogni esecuzione verifica che proprio quel disco sia montato. Se il disco non è collegato, il profilo mostra «Disk not connected» e l'esecuzione si interrompe. Un repository non viene mai creato sul disco sbagliato.
- **Server (SFTP)**: `utente@server:/cartella`, oppure `utente@server:2222:/cartella` con una porta. ARGVUS Backup avvia `ssh` in modalità batch, che non fa mai domande. La chiave SSH deve essere caricata in anticipo in `ssh-agent`, e la chiave host del server deve essere già nota. Altrimenti l'esecuzione fallisce subito.

Quando le sorgenti e la destinazione si trovano sullo stesso disco, ARGVUS Backup lo segnala, perché una copia su quel disco va persa insieme all'originale se il disco si guasta.

Prima di usare una destinazione, ARGVUS Backup misura il profilo (la misurazione si può annullare) e mostra la dimensione stimata e il numero di file del primo backup, lo spazio libero nella destinazione e gli avvisi. Avvisa quando il primo backup non ci sta, e quando la destinazione si trova sullo stesso disco dei file. L’avviso sullo stesso disco viene ripetuto quando crei un repository, e `run` da riga di comando lo mostra soltanto, così i backup programmati continuano a funzionare. Lo spazio libero di un server SFTP o di un disco non collegato non è noto. La destinazione viene usata solo dopo che scegli **Usa questa destinazione**; quando c’è un avviso, il focus è su **Annulla**. La dimensione è una stima massima per il primo backup; i successivi salvano solo le modifiche.

Una destinazione locale che è una delle cartelle da copiare, o ne contiene una, viene rifiutata quando salvi il profilo, crei il repository ed esegui un backup. Un repository già presente in un posto del genere può comunque essere letto e ripristinato.

## Password del repository

Creando un repository la password viene chiesta due volte, poi appare un avviso: la password cifra ogni backup, e se la perdi nessuno può recuperare i backup, né ARGVUS né restic. Annotala in un luogo sicuro.

- La password è conservata solo nel **Secret Service** (il tuo portachiavi, per esempio GNOME Keyring o KWallet) e passata a restic tramite il suo ambiente.
- Non compare mai in un file di profilo, in `config.toml`, nella cronologia, in un registro o in una riga di comando.
- I profili che usano lo stesso repository condividono la sua password.
- Se il Secret Service non è raggiungibile, ARGVUS Backup non può leggere la password e il repository risulta non configurato.

Collegandosi a un repository esistente, la password viene chiesta allo stesso modo.

## Eseguire un backup

Avvia un backup con **Ctrl+R** nella finestra, con `r` nella pagina Panoramica dell'interfaccia da terminale, con Invio nella sovrapposizione rapida, oppure dalla riga di comando:

```bash
argvus-backup run home                # esegui il backup ora
argvus-backup run home --dry-run      # leggi tutto e riferisci, senza salvare nulla
```

Un'esecuzione di prova non viene registrata nella cronologia. Mentre un backup è in corso, la finestra e l'interfaccia da terminale ne mostrano l'avanzamento, e `s` nell'interfaccia da terminale chiede di fermarlo. Sulla riga di comando, Ctrl+C lo interrompe.

Ogni esecuzione termina con uno di questi risultati:

- **Riuscito**: tutti i file sono stati salvati.
- **Incompleto**: è stato salvato uno snapshot, ma alcuni file non si sono potuti leggere. La riga di comando termina con codice 3, e viene inviata una notifica.
- **Annullato**: hai interrotto l'esecuzione. La riga di comando termina con codice 130.
- **Non riuscito**: l'esecuzione non è terminata. Viene inviata una notifica.

Due operazioni sullo stesso repository non possono essere eseguite contemporaneamente. Un backup, un ripristino o un'esecuzione di conservazione avviata da un'altra finestra, dall'interfaccia da terminale, dalla sovrapposizione rapida o dal timer viene rifiutata finché un'altra operazione tiene il repository.

## Ripristinare

Il ripristino sfoglia gli snapshot di un profilo: scegli uno snapshot, entri nelle sue cartelle, contrassegni i file che ti servono, poi ripristini gli elementi contrassegnati o tutto. La destinazione del ripristino è una di queste:

- **In una nuova cartella** (predefinita): i file finiscono in una nuova cartella nella tua home, chiamata `Restored` seguito da data e ora. Puoi cambiare la cartella. I tuoi file attuali non vengono toccati.
- **Sui file originali**: la versione del backup sostituisce i file nel loro posto. I file modificati dopo lo snapshot vengono sostituiti, e l'operazione non si può annullare. ARGVUS Backup chiede prima conferma, e **Annulla** ha il focus.

Ripristino dalla riga di comando:

```bash
argvus-backup restore latest --target ~/Restored --include /home/me/Documents/report.odt
argvus-backup restore 4f2a9c1b --target /          # sui file originali, chiede conferma
```

Lo snapshot può essere un id, un id breve o `latest`. `--preset` limita la ricerca a un profilo; senza di esso, vengono cercati tutti. `--include` ripristina solo quel percorso, e l'opzione si può ripetere. `--target /` ripristina sui file originali e chiede prima conferma. Usa `--yes` per saltare la domanda. Come indica l'aiuto della riga di comando, è consigliata una cartella nuova o vuota come destinazione.

## Conservazione

La conservazione decide quanti snapshot vecchi tenere. È **disattivata per impostazione predefinita**, quindi non viene rimosso nulla finché non la attivi. Quando è attiva, i valori predefiniti conservano 7 snapshot giornalieri, 4 settimanali e 6 mensili, e puoi modificare ogni numero. Almeno un numero deve essere maggiore di zero.

Quando lanci tu la conservazione, ARGVUS Backup mostra prima un'**anteprima** degli snapshot che rimuoverebbe e di quelli che manterrebbe, e chiede conferma prima di rimuovere qualcosa. Un backup pianificato applica la conservazione dopo un'esecuzione riuscita, senza anteprima, e solo se è attiva per quel profilo.

## Pianificazione

Un profilo può essere eseguito secondo una pianificazione: ogni giorno alle 03:00, ogni domenica alle 03:00, ogni ora, oppure con un'espressione di calendario personalizzata di systemd, come `Mon..Fri 18:00`.

Le pianificazioni usano i **timer utente di systemd**; non serve l'accesso root:

- Ogni profilo pianificato ha un timer, `argvus-backup@<profilo>.timer`, con `Persistent=true`. Un'esecuzione saltata mentre il computer era spento avviene al successivo avvio. Ogni esecuzione ha un ritardo casuale fino a cinque minuti.
- La pianificazione vera e propria è un file drop-in, `$XDG_CONFIG_HOME/systemd/user/argvus-backup@<profilo>.timer.d/schedule.conf`, scritto quando salvi la pianificazione. Il pacchetto non scrive nulla nella tua home.
- I backup pianificati girano con priorità CPU bassa e priorità disco «idle», così non rallentano la sessione.
- Il timer di controllo, `argvus-backup-check.timer`, esegue `argvus-backup status --notify` dieci minuti dopo l'avvio del gestore utente, e poi ogni sei ore. È attivo finché almeno un profilo è pianificato. Avvisa dei backup in ritardo: un profilo pianificato il cui ultimo backup riuscito è più vecchio di un intervallo della sua pianificazione più un margine di due ore.

ARGVUS Backup invia una notifica del desktop quando un'esecuzione pianificata o manuale **fallisce**, termina **incompleta**, oppure quando un backup pianificato è **in ritardo**. Le esecuzioni riuscite non fanno rumore; il loro esito è nella cronologia. Disattiva le notifiche in **Impostazioni** se non le vuoi.

Un profilo importato non avvia mai da solo una pianificazione: la sua pianificazione resta disattivata finché non la attivi.

## Importare ed esportare profili

Per **esportare** un profilo usa `e` nell'interfaccia da terminale (il nome file proposto è `~/<id>.toml`) oppure **Esporta** nella finestra. L'esportazione è un semplice file TOML con sorgenti, esclusioni, destinazione e pianificazione del profilo.

Per **importare** un profilo usa `i` nell'interfaccia da terminale oppure **Importa** nella finestra. ARGVUS Backup legge e controlla il file, poi mostra un'anteprima con nome, sorgenti e destinazione. Non salva nulla finché non confermi. Se esiste già un profilo con lo stesso id, quello importato riceve un nuovo id. L'importazione non porta mai una password: un file con una chiave di tipo password viene rifiutato.

## Cronologia

Ogni backup e ogni ripristino viene registrato, qualunque sia il suo esito. La cronologia è conservata in `$XDG_STATE_HOME/argvus/backup/history/`, con un file per profilo (`<profilo>.jsonl`). Le esecuzioni di prova non vengono registrate. Nella pagina **Cronologia** scegli un'esecuzione per vedere ora di inizio, durata, esito, numero e dimensione dei file, lo snapshot ed eventuali errori.

## Finestra

La finestra ha cinque pagine: **Panoramica**, **Profili**, **Ripristina**, **Cronologia** e **Impostazioni**. La panoramica mostra il profilo selezionato con la sua destinazione, lo stato del suo repository, l'ultimo backup, il prossimo backup e lo spazio usato. La riga **Dimensione stimata** della panoramica viene misurata in background e mostra lo spazio libero nella destinazione; prima del primo backup riuscito avvisa se la dimensione non ci sta. Durante la misurazione mostra **Misurazione…** oppure la dimensione dell’ultimo backup riuscito. La mostra anche un profilo senza destinazione, per aiutarti a scegliere un disco.

| Tasto | Azione |
|---|---|
| Alt + da 1 a 5 | Passa alla pagina con quel numero |
| Ctrl+R | Avvia un backup del profilo selezionato |
| Ctrl+S | Salva il profilo in modifica |
| Esc | Torna indietro; nella panoramica, chiude la finestra |
| Ctrl+Q | Chiude la finestra |

Chiudere la finestra mentre è in corso un'operazione lunga chiede prima conferma e ferma l'operazione prima di chiudersi.

## Interfaccia da terminale

Avviala con `argvus-backup --tui`. Ha le stesse cinque pagine; passa da una all'altra con Tab, Maiusc+Tab o con i tasti da 1 a 5.

| Tasto | Azione |
|---|---|
| ↑ ↓, j k | Sposta la selezione |
| Home, Fine, PagSu, PagGiù | Vai alla prima o all'ultima riga, oppure scorri di dieci righe |
| Invio | Attiva la riga selezionata |
| Esc | Torna indietro |
| ? | Mostra tutti i tasti |
| q, Ctrl+C | Esci |
| r | Panoramica: avvia un backup |
| s | Ferma il backup in corso (chiede conferma) |
| u | Profili: usa il profilo selezionato nella panoramica |
| n | Profili: nuovo profilo |
| c | Profili: duplica il profilo selezionato |
| r | Profili: rinomina il profilo selezionato |
| d | Profili: elimina un profilo salvato (chiede conferma); nell'editor, rimuove l'elemento selezionato |
| e | Profili: esporta il profilo selezionato |
| i | Profili: importa un file di profilo |
| Spazio | Ripristina: contrassegna o rimuove il contrassegno da un elemento |
| r | Ripristina: ripristina gli elementi contrassegnati, o quello selezionato |
| a | Ripristina: ripristina tutto lo snapshot |
| l | Ripristina: ricarica gli snapshot |
| Backspace, Sinistra | Ripristina: torna su di una cartella |
| Ctrl+S | Editor: salva il profilo |

Invio su una riga della Cronologia mostra i dettagli di quell'esecuzione.

## Sovrapposizione rapida

`argvus-backup quick` apre una piccola sovrapposizione, disponibile anche come azione del desktop **Backup rapido**. Elenca i profili che hanno una destinazione, con lo stato di ogni repository. Scegline uno con le frecce e premi Invio: il backup parte e ne viene mostrato l'avanzamento. Esc chiude la sovrapposizione; mentre un backup è in corso, il primo Esc chiede di fermarlo e un secondo Esc lo ferma. Chiudere la sovrapposizione ferma un backup che ha avviato. Con un compositor Wayland che supporta layer-shell, la sovrapposizione galleggia sopra il desktop; altrimenti è una piccola finestra normale.

## Scegliere l'interfaccia

Senza opzioni, `argvus-backup` sceglie l'interfaccia in quest'ordine:

1. L'opzione `--gui` o `--tui`.
2. Con ARGVUS installato, la scelta fatta nel Centro di controllo ARGVUS: Aspetto → Stile applicazioni → Interfacce applicazioni → ARGVUS Backup (oppure `argvus control-center appearance backup`).
3. Senza ARGVUS, l'impostazione `interface` di `config.toml` (`gui` o `tui`).
4. La finestra, se è disponibile uno schermo (`WAYLAND_DISPLAY` o `DISPLAY`), altrimenti l'interfaccia da terminale.

Con ARGVUS installato, la scelta è condivisa con il Centro di controllo, e la pagina **Impostazioni** lo indica. Con ARGVUS in modalità finestre fluttuanti, si apre la finestra invece dell'interfaccia da terminale. Quando l'interfaccia da terminale viene avviata fuori da un terminale, per esempio dal menu delle applicazioni, ARGVUS Backup apre per essa una finestra di terminale tramite `argvus tui-terminal`; questo richiede il pacchetto `argvus`.

### Una sola finestra

Ogni interfaccia si apre una sola volta. Se la finestra è già aperta, avviarla di nuovo (`argvus-backup` o `argvus-backup --gui`) porta in primo piano quella finestra, e Hyprland passa allo spazio di lavoro in cui si trova. L'interfaccia da terminale funziona allo stesso modo quando la sua finestra del terminale è già aperta. Un blocco di avvio in `$XDG_RUNTIME_DIR` impedisce inoltre che due avvii ravvicinati aprano due finestre del terminale. Fuori da Hyprland ARGVUS non può trovare né mettere a fuoco una finestra aperta: la finestra si affida allora a GApplication, che riporta in primo piano quella aperta, e il blocco copre solo il momento in cui la finestra del terminale viene avviata. Un'interfaccia da terminale avviata in un terminale già aperto viene sempre eseguita in quel terminale. La sovrapposizione rapida mantiene la propria identità e non è interessata.

## Impostazioni

Apri **Impostazioni** dalla sua pagina nella finestra o nell'interfaccia da terminale. Le impostazioni vengono salvate in `config.toml` solo quando le salvi:

- **Interfaccia**: la finestra o l'interfaccia da terminale, usata quando non è indicata alcuna opzione. Viene mostrata come condivisa con ARGVUS quando è ARGVUS a controllarla.
- **Notifiche**: se i backup non riusciti, incompleti e in ritardo inviano una notifica del desktop.

La pagina mostra anche le cartelle dei profili e della cronologia.

## Dove sono i tuoi dati

```text
~/.config/argvus/backup/                 (o $XDG_CONFIG_HOME/argvus/backup/)
├── config.toml                          impostazioni, scritte solo quando le salvi
└── presets/<id>.toml                    profili salvati

~/.local/state/argvus/backup/            (o $XDG_STATE_HOME/argvus/backup/)
└── history/<id>.jsonl                   cronologia delle esecuzioni, un file per profilo

~/.config/systemd/user/argvus-backup@<id>.timer.d/schedule.conf
                                         pianificazione di un profilo, se è pianificato
$XDG_RUNTIME_DIR/argvus-backup/          blocchi dei repository (senza XDG_RUNTIME_DIR, nella cartella di stato)
$XDG_RUNTIME_DIR/argvus-backup-tui.lock  blocco di avvio della finestra del terminale (senza XDG_RUNTIME_DIR, in /tmp)
```

Il repository vero e proprio si trova dove l'hai scelto: una cartella, un disco esterno o un server. I backup sono conservati lì, non in queste cartelle.

## Riferimento della riga di comando

| Comando | Scopo |
|---|---|
| `argvus-backup` | Apre l'interfaccia scelta da opzione o impostazione |
| `argvus-backup --gui`, `--tui` | Apre la finestra o l'interfaccia da terminale |
| `argvus-backup quick` | Apre la sovrapposizione rapida |
| `argvus-backup presets [--json]` | Elenca i profili: id, nome, destinazione e pianificazione |
| `argvus-backup run PROFILO [--dry-run]` | Esegue ora il backup di un profilo; `--dry-run` non salva nulla |
| `argvus-backup snapshots PROFILO [--json]` | Elenca gli snapshot di un profilo, dal più recente |
| `argvus-backup restore SNAPSHOT --target CARTELLA [--preset PROFILO] [--include PERCORSO]... [--yes]` | Ripristina uno snapshot, o una sua parte, in una cartella |
| `argvus-backup status [--json] [--notify]` | Mostra l'ultimo backup di ogni profilo; `--notify` invia una notifica per ogni backup in ritardo; `--json` aggiunge a ogni profilo il campo `estimated_bytes`, cioè la dimensione letta dall’ultimo backup riuscito, oppure `null` |

`PROFILO` è l'id del profilo o il suo nome. `SNAPSHOT` è un id, un id breve o `latest`. `--json` stampa le stesse informazioni in JSON, per gli script.

`argvus backup` esegue lo stesso comando con gli stessi argomenti quando il pacchetto `argvus` è installato. Senza il pacchetto `argvus-backup`, si ferma e mostra `sudo pacman -S argvus-backup`.

## Pacchetti

Il pacchetto `argvus-backup` installa:

- il programma come `/usr/lib/argvus/commands/backup`, con il collegamento `/usr/bin/argvus-backup`;
- la voce del desktop `org.argvus.Backup.desktop`, con le azioni **Apri nel terminale** e **Backup rapido**, e le sue icone;
- le unità utente di systemd `argvus-backup@.service`, `argvus-backup@.timer`, `argvus-backup-check.service` e `argvus-backup-check.timer`;
- i cataloghi di lingua in `/usr/share/argvus/i18n/`, in 18 lingue.

Dipende da `restic`, `dbus`, `gtk4`, `gtk4-layer-shell`, `glib2` e `hicolor-icon-theme`. Opzionali: `argvus` (il comando `argvus backup`, il tema e la lingua di ARGVUS, e la finestra di terminale dell'interfaccia da terminale), `openssh` (destinazioni SFTP) e `gnome-keyring` o `kwallet` (un fornitore di Secret Service che conserva le password dei repository). Installare il pacchetto non scrive mai nella tua home.

## Risoluzione dei problemi

- **«Disk not connected»**: collega il disco esterno che contiene il repository, poi riprova. ARGVUS Backup non scrive mai su un altro disco al suo posto.
- **«Not set up»**: la password del repository non è nel portachiavi. Collegati al repository esistente, oppure creane uno nuovo.
- **Un'esecuzione viene rifiutata perché il repository è occupato**: un altro backup, ripristino o esecuzione di conservazione sta usando il repository. Attendi che termini.
- **SFTP fallisce subito**: verifica che la chiave SSH sia caricata in `ssh-agent`, e collegati una volta con `ssh utente@server` per accettare la chiave host del server.
- **Nessuna notifica**: controlla l'impostazione **Notifiche** e che un servizio di notifiche sia in esecuzione nella tua sessione.
- **"La destinazione è una delle cartelle da copiare, o ne contiene una"**: scegli una cartella esterna. Il profilo non può essere salvato, né viene creato o sottoposto a backup un repository, finché non lo fai.
