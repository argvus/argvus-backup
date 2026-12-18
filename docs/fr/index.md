---
title: ARGVUS Backup
description: Sauvegardez vos fichiers avec restic et restaurez-les, dans une fenêtre ou dans le terminal.
---

# ARGVUS Backup

ARGVUS Backup sauvegarde les fichiers que vous choisissez et les restaure quand vous en avez besoin. Il utilise [restic](https://restic.net/) comme moteur : restic assure le chiffrement et la déduplication, donc ARGVUS Backup n'a pas de format de sauvegarde propre. Il dispose d'une fenêtre (GTK 4), d'une interface terminal (Ratatui) et d'une superposition rapide, et toutes affichent les mêmes profils et les mêmes sauvegardes.

ARGVUS Backup est un projet indépendant. Il fonctionne sans le bureau ARGVUS. Lorsque le paquet `argvus` est installé, `argvus backup` le lance aussi, et le choix entre fenêtre et terminal suit le Centre de contrôle ARGVUS.

```bash
argvus-backup                  # fenêtre, ou l'interface terminal sans affichage
argvus-backup --gui            # fenêtre
argvus-backup --tui            # interface terminal
argvus-backup quick            # petite superposition pour lancer une sauvegarde
argvus-backup presets          # liste les profils
argvus-backup run home         # sauvegarde le profil « home » maintenant
argvus-backup status           # dernière sauvegarde et prochaine exécution de chaque profil
```

## Profils

Un **profil** indique quoi sauvegarder, où le conserver, quand l'exécuter et combien de temps garder les anciennes copies. ARGVUS Backup propose cinq profils intégrés :

| Profil | Ce qu'il inclut |
|---|---|
| Full HOME | Tout votre dossier personnel |
| Essentials | Documents, Images, Vidéos et Musique |
| Settings | `~/.config`, `~/.local/share` et vos fichiers dotfiles |
| Development | `~/Projects`, sans les dossiers `target` et `node_modules` |
| Keys and access | `~/.ssh` et `~/.gnupg` |

Un profil intégré reste listé tant que vous ne l'enregistrez pas. L'enregistrer ou le dupliquer écrit un fichier dans votre configuration ; un profil enregistré avec le même identifiant remplace le profil intégré. Un profil intégré ne peut pas être supprimé : dupliquez-le pour créer le vôtre. **Supprimer un profil ne supprime jamais ses sauvegardes** ; elles restent dans le dépôt.

Dans l'éditeur de profil, vous réglez :

- **Inclus** : dossiers et sources comme `~/dossier`, `/chemin`, `home`, `dotfiles` ou `xdg:documents`.
- **Exclus** : motifs comme `*.tmp`, `~/Videos/raw` ou `node_modules`.
- **Exclusions par défaut** : interrupteurs pour les exclusions décrites ci-dessous.
- **Destination**, **Planification** et **Conservation**.

Les exclusions par défaut sont : `~/.cache`, la corbeille du bureau, les dossiers `node_modules`, les dossiers `target` de Rust, les bibliothèques de jeux Steam (`steamapps`), les montages FUSE comme le lecteur d'ARGVUS Connect, et la destination elle-même lorsqu'elle se trouve dans un dossier sauvegardé. Chacune, sauf la destination des sauvegardes elle-même, peut être désactivée pour un seul profil ; la destination est toujours exclue, pour qu’un dépôt ne se sauvegarde jamais lui-même. L'éditeur mesure la taille d'un profil lorsque vous le demandez (Entrée dans l'interface terminal), afin de voir ce qu'une exécution lira.

## Destinations

La destination d'un profil contient un dépôt restic. Il existe deux types :

- **Dossier ou disque externe** : un dossier local. Pour un dossier situé sur un disque externe, ARGVUS Backup enregistre le système de fichiers de ce disque lorsque vous choisissez la destination, et chaque exécution vérifie que ce même disque est monté. Si le disque n'est pas branché, le profil affiche « Disk not connected » et l'exécution s'arrête. Un dépôt n'est jamais créé sur le mauvais disque.
- **Serveur (SFTP)** : `utilisateur@serveur:/dossier`, ou `utilisateur@serveur:2222:/dossier` avec un port. ARGVUS Backup lance `ssh` en mode batch, qui ne pose jamais de question. La clé SSH doit être chargée à l'avance dans `ssh-agent`, et la clé d'hôte du serveur doit déjà être connue. Sinon, l'exécution échoue immédiatement.

Lorsque les sources et la destination sont sur le même disque, ARGVUS Backup vous en avertit, car une copie sur ce disque est perdue avec l'original si le disque tombe en panne.

Avant d’utiliser une destination, ARGVUS Backup mesure le profil (la mesure peut être annulée) et affiche la taille estimée et le nombre de fichiers de la première sauvegarde, l’espace libre sur la destination et les avertissements. Il avertit lorsque la première sauvegarde ne tient pas, et lorsque la destination est sur le même disque que les fichiers. L’avertissement du même disque est répété lors de la création d’un dépôt ; la commande `run` ne fait que l’afficher, afin que les sauvegardes planifiées continuent de fonctionner. L’espace libre d’un serveur SFTP ou d’un disque non connecté est inconnu. La destination n’est utilisée qu’après avoir choisi **Utiliser cette destination** ; lorsqu’un avertissement est affiché, **Annuler** a le focus. La taille est une estimation haute de la première sauvegarde ; les suivantes ne stockent que les changements.

Une destination locale qui est l’un des dossiers à sauvegarder, ou qui en contient un, est refusée lors de l’enregistrement du profil, de la création du dépôt et du lancement d’une sauvegarde. Un dépôt déjà situé à un tel endroit peut toujours être lu et restauré.

## Mot de passe du dépôt

La création d'un dépôt demande le mot de passe deux fois, puis avertit : le mot de passe chiffre chaque sauvegarde, et si vous le perdez, personne ne peut récupérer les sauvegardes, ni ARGVUS ni restic. Notez-le dans un endroit sûr.

- Le mot de passe n'est conservé que dans le **Secret Service** (votre trousseau, par exemple GNOME Keyring ou KWallet), et transmis à restic par son environnement.
- Il n'apparaît jamais dans un fichier de profil, dans `config.toml`, dans l'historique, dans un journal ou dans une ligne de commande.
- Les profils qui utilisent le même dépôt partagent son mot de passe.
- Si le Secret Service est injoignable, ARGVUS Backup ne peut pas lire le mot de passe, et le dépôt apparaît comme non configuré.

La connexion à un dépôt existant demande le mot de passe de la même façon.

## Sauvegarder

Lancez une sauvegarde avec **Ctrl+R** dans la fenêtre, avec `r` sur la page Vue d'ensemble de l'interface terminal, avec Entrée dans la superposition rapide, ou depuis la ligne de commande :

```bash
argvus-backup run home                # sauvegarder maintenant
argvus-backup run home --dry-run      # tout lire et signaler, sans rien enregistrer
```

Une exécution à blanc n'est pas enregistrée dans l'historique. Pendant qu'une sauvegarde tourne, la fenêtre et l'interface terminal affichent sa progression ; `s` dans l'interface terminal demande de l'arrêter. Sur la ligne de commande, Ctrl+C l'arrête.

Chaque exécution se termine par l'un de ces résultats :

- **Réussie** : tous les fichiers ont été enregistrés.
- **Incomplète** : un instantané a été enregistré, mais certains fichiers n'ont pas pu être lus. La ligne de commande se termine avec le code 3, et une notification est envoyée.
- **Annulée** : vous avez arrêté l'exécution. La ligne de commande se termine avec le code 130.
- **Échouée** : l'exécution ne s'est pas terminée. Une notification est envoyée.

Deux opérations sur le même dépôt ne peuvent pas s'exécuter en même temps. Une sauvegarde, une restauration ou une exécution de conservation lancée depuis une autre fenêtre, l'interface terminal, la superposition rapide ou la minuterie est refusée tant qu'une autre opération détient le dépôt.

## Restaurer

La restauration parcourt les instantanés d'un profil : vous choisissez un instantané, vous entrez dans ses dossiers, vous marquez les fichiers voulus, puis vous restaurez les éléments marqués ou tout. La cible de la restauration est l'une de ces options :

- **Dans un nouveau dossier** (par défaut) : les fichiers vont dans un nouveau dossier de votre répertoire personnel, nommé `Restored` suivi de la date et de l'heure. Vous pouvez changer ce dossier. Vos fichiers actuels ne sont pas modifiés.
- **Par-dessus les fichiers d'origine** : la version de la sauvegarde remplace les fichiers à leur emplacement. Les fichiers modifiés depuis l'instantané sont remplacés, et cette action est irréversible. ARGVUS Backup demande d'abord confirmation, et **Annuler** a le focus.

Restauration depuis la ligne de commande :

```bash
argvus-backup restore latest --target ~/Restored --include /home/me/Documents/report.odt
argvus-backup restore 4f2a9c1b --target /          # par-dessus les fichiers d'origine, demande confirmation
```

L'instantané peut être un identifiant, un identifiant court ou `latest`. `--preset` limite la recherche à un profil ; sans lui, tous sont cherchés. `--include` ne restaure que ce chemin, et l'option peut être répétée. `--target /` restaure par-dessus les fichiers d'origine et demande confirmation avant. Utilisez `--yes` pour ne pas être interrogé. Un dossier neuf ou vide est conseillé comme cible, comme l'indique l'aide de la ligne de commande.

## Conservation

La conservation détermine combien d'anciens instantanés garder. Elle est **désactivée par défaut**, donc rien n'est supprimé tant que vous ne l'activez pas. Une fois activée, les valeurs par défaut gardent 7 instantanés quotidiens, 4 hebdomadaires et 6 mensuels, et vous pouvez modifier chaque nombre. Au moins un nombre doit être supérieur à zéro.

Lorsque vous lancez la conservation vous-même, ARGVUS Backup affiche d'abord un **aperçu** des instantanés qu'il supprimerait et de ceux qu'il garderait, et demande confirmation avant de supprimer quoi que ce soit. Une sauvegarde planifiée applique la conservation après une exécution réussie, sans aperçu, et seulement si elle est activée pour ce profil.

## Planification

Un profil peut s'exécuter selon un calendrier : chaque jour à 03:00, chaque semaine le dimanche à 03:00, chaque heure, ou selon une expression de calendrier systemd personnalisée, comme `Mon..Fri 18:00`.

Les planifications utilisent des **minuteries utilisateur systemd** ; aucun accès root n'est nécessaire :

- Chaque profil planifié a une minuterie, `argvus-backup@<profil>.timer`, avec `Persistent=true`. Une exécution manquée pendant que l'ordinateur était éteint a lieu au démarrage suivant. Chaque exécution a un délai aléatoire pouvant atteindre cinq minutes.
- La planification elle-même est un fichier drop-in, `$XDG_CONFIG_HOME/systemd/user/argvus-backup@<profil>.timer.d/schedule.conf`, écrit lorsque vous enregistrez la planification. Le paquet n'écrit rien dans votre répertoire personnel.
- Les sauvegardes planifiées tournent avec une priorité CPU basse et une priorité disque « inactif », pour ne pas ralentir la session.
- La minuterie de contrôle, `argvus-backup-check.timer`, lance `argvus-backup status --notify` dix minutes après le démarrage du gestionnaire utilisateur, puis toutes les six heures. Elle est active tant qu'au moins un profil est planifié. Elle signale les sauvegardes en retard : un profil planifié dont la dernière sauvegarde réussie est plus ancienne qu'un intervalle de sa planification, plus une marge de deux heures.

ARGVUS Backup envoie une notification de bureau lorsqu'une exécution planifiée ou manuelle **échoue**, se termine **incomplète**, ou lorsqu'une sauvegarde planifiée est **en retard**. Les exécutions réussies restent silencieuses ; leur résultat figure dans l'historique. Désactivez les notifications dans **Réglages** si vous n'en voulez pas.

Un profil importé ne démarre jamais une planification de lui-même : sa planification reste désactivée tant que vous ne l'activez pas.

## Importer et exporter des profils

Pour **exporter** un profil, utilisez `e` dans l'interface terminal (le nom de fichier proposé est `~/<identifiant>.toml`) ou **Exporter** dans la fenêtre. L'export est un simple fichier TOML avec les sources, les exclusions, la destination et la planification du profil.

Pour **importer** un profil, utilisez `i` dans l'interface terminal ou **Importer** dans la fenêtre. ARGVUS Backup lit et vérifie le fichier, puis affiche un aperçu avec le nom, les sources et la destination. Rien n'est enregistré avant votre confirmation. Si un profil avec le même identifiant existe, le profil importé reçoit un nouvel identifiant. L'import ne transporte jamais de mot de passe : un fichier contenant une clé de type mot de passe est refusé.

## Historique

Chaque sauvegarde et chaque restauration est enregistrée, quel que soit son résultat. L'historique est conservé dans `$XDG_STATE_HOME/argvus/backup/history/`, avec un fichier par profil (`<profil>.jsonl`). Les exécutions à blanc ne sont pas enregistrées. Sur la page **Historique**, choisissez une exécution pour voir son heure de début, sa durée, son résultat, le nombre et la taille des fichiers, l'instantané et les erreurs éventuelles.

## Fenêtre

La fenêtre compte cinq pages : **Vue d'ensemble**, **Profils**, **Restaurer**, **Historique** et **Réglages**. La vue d'ensemble affiche le profil sélectionné avec sa destination, l'état de son dépôt, sa dernière sauvegarde, sa prochaine sauvegarde et l'espace utilisé. La ligne **Taille estimée** de la vue d’ensemble est mesurée en arrière-plan et affiche l’espace libre sur la destination ; avant la première sauvegarde réussie, elle avertit si la taille ne tient pas. Pendant la mesure, elle affiche **Mesure en cours…** ou la taille de la dernière sauvegarde réussie. Un profil sans destination l’affiche aussi, pour aider à choisir un disque.

| Touche | Action |
|---|---|
| Alt + 1 à 5 | Aller à la page portant ce numéro |
| Ctrl+R | Lancer une sauvegarde du profil sélectionné |
| Ctrl+S | Enregistrer le profil en cours de modification |
| Échap | Revenir ; sur la vue d'ensemble, fermer la fenêtre |
| Ctrl+Q | Fermer la fenêtre |

Fermer la fenêtre pendant qu'une opération longue tourne demande d'abord confirmation, et arrête l'opération avant la fermeture.

## Interface terminal

Lancez-la avec `argvus-backup --tui`. Elle a les mêmes cinq pages ; passez de l'une à l'autre avec Tab, Maj+Tab ou les touches 1 à 5.

| Touche | Action |
|---|---|
| ↑ ↓, j k | Déplacer la sélection |
| Début, Fin, PgPréc, PgSuiv | Aller à la première ou à la dernière ligne, ou avancer de dix lignes |
| Entrée | Activer la ligne sélectionnée |
| Échap | Revenir |
| ? | Afficher toutes les touches |
| q, Ctrl+C | Quitter |
| r | Vue d'ensemble : lancer une sauvegarde |
| s | Arrêter la sauvegarde en cours (demande confirmation) |
| u | Profils : utiliser le profil sélectionné sur la vue d'ensemble |
| n | Profils : nouveau profil |
| c | Profils : dupliquer le profil sélectionné |
| r | Profils : renommer le profil sélectionné |
| d | Profils : supprimer un profil enregistré (demande confirmation) ; dans l'éditeur, retirer l'élément sélectionné |
| e | Profils : exporter le profil sélectionné |
| i | Profils : importer un fichier de profil |
| Espace | Restaurer : marquer ou démarquer un élément |
| r | Restaurer : restaurer les éléments marqués, ou celui qui est sélectionné |
| a | Restaurer : restaurer tout le contenu de l'instantané |
| l | Restaurer : recharger les instantanés |
| Retour arrière, Gauche | Restaurer : remonter d'un dossier |
| Ctrl+S | Éditeur : enregistrer le profil |

Entrée sur une ligne de l'Historique affiche le détail de cette exécution.

## Superposition rapide

`argvus-backup quick` ouvre une petite superposition, également disponible comme action de bureau **Sauvegarde rapide**. Elle liste les profils qui ont une destination, avec l'état de chaque dépôt. Choisissez-en un avec les flèches et appuyez sur Entrée : la sauvegarde démarre et sa progression s'affiche. Échap ferme la superposition ; pendant une sauvegarde, la première pression d'Échap demande de l'arrêter, et une seconde l'arrête. Fermer la superposition arrête une sauvegarde qu'elle a lancée. Sous un compositeur Wayland qui prend en charge layer-shell, la superposition flotte au-dessus du bureau ; sinon, c'est une petite fenêtre normale.

## Choisir l'interface

Sans option, `argvus-backup` choisit l'interface dans cet ordre :

1. L'option `--gui` ou `--tui`.
2. Avec ARGVUS installé, le choix fait dans le Centre de contrôle ARGVUS : Apparence → Style des applications → Interfaces des applications → ARGVUS Backup (ou `argvus control-center appearance backup`).
3. Sans ARGVUS, le réglage `interface` de `config.toml` (`gui` ou `tui`).
4. La fenêtre, si un affichage est disponible (`WAYLAND_DISPLAY` ou `DISPLAY`), sinon l'interface terminal.

Avec ARGVUS installé, le choix est partagé avec le Centre de contrôle, et la page **Réglages** l'indique. Avec ARGVUS en mode fenêtres flottantes, la fenêtre s'ouvre à la place de l'interface terminal. Lorsque l'interface terminal est lancée hors d'un terminal, par exemple depuis le menu des applications, ARGVUS Backup ouvre pour elle une fenêtre de terminal via `argvus tui-terminal` ; cela nécessite le paquet `argvus`.

### Une seule fenêtre

Chaque interface ne s'ouvre qu'une fois. Si la fenêtre est déjà ouverte, la relancer (`argvus-backup` ou `argvus-backup --gui`) donne le focus à cette fenêtre, et Hyprland passe à l'espace de travail où elle se trouve. L'interface terminal fonctionne de la même façon lorsque sa fenêtre de terminal est déjà ouverte. Un verrou de lancement dans `$XDG_RUNTIME_DIR` empêche aussi deux lancements rapprochés d'ouvrir deux fenêtres de terminal. Hors de Hyprland, ARGVUS ne peut ni trouver ni mettre au premier plan une fenêtre ouverte : la fenêtre s'appuie alors sur GApplication, qui fait remonter celle qui est ouverte, et le verrou ne couvre que le moment où la fenêtre de terminal démarre. Une interface terminal lancée dans un terminal déjà ouvert s'exécute toujours dans ce terminal. La superposition rapide garde sa propre identité et n'est pas concernée.

## Réglages

Ouvrez **Réglages** depuis sa page dans la fenêtre ou dans l'interface terminal. Les réglages ne sont enregistrés dans `config.toml` que lorsque vous les enregistrez :

- **Interface** : la fenêtre ou l'interface terminal, utilisée lorsqu'aucune option n'est donnée. Elle apparaît comme partagée avec ARGVUS lorsque ARGVUS la contrôle.
- **Notifications** : si les sauvegardes échouées, incomplètes et en retard envoient une notification de bureau.

La page affiche aussi les dossiers des profils et de l'historique.

## Où sont vos données

```text
~/.config/argvus/backup/                 (ou $XDG_CONFIG_HOME/argvus/backup/)
├── config.toml                          réglages, écrits seulement lorsque vous les enregistrez
└── presets/<id>.toml                    profils enregistrés

~/.local/state/argvus/backup/            (ou $XDG_STATE_HOME/argvus/backup/)
└── history/<id>.jsonl                   historique des exécutions, un fichier par profil

~/.config/systemd/user/argvus-backup@<id>.timer.d/schedule.conf
                                         planification d'un profil, s'il est planifié
$XDG_RUNTIME_DIR/argvus-backup/          verrous des dépôts (sans XDG_RUNTIME_DIR, dans le dossier d'état)
$XDG_RUNTIME_DIR/argvus-backup-tui.lock  verrou de lancement de la fenêtre de terminal (sans XDG_RUNTIME_DIR, dans /tmp)
```

Le dépôt lui-même se trouve là où vous l'avez choisi : un dossier, un disque externe ou un serveur. Vos sauvegardes y sont stockées, et non dans ces dossiers.

## Référence de la ligne de commande

| Commande | Rôle |
|---|---|
| `argvus-backup` | Ouvre l'interface choisie par option ou réglage |
| `argvus-backup --gui`, `--tui` | Ouvre la fenêtre ou l'interface terminal |
| `argvus-backup quick` | Ouvre la superposition rapide |
| `argvus-backup presets [--json]` | Liste les profils : identifiant, nom, destination et planification |
| `argvus-backup run PROFIL [--dry-run]` | Sauvegarde un profil maintenant ; `--dry-run` n'enregistre rien |
| `argvus-backup snapshots PROFIL [--json]` | Liste les instantanés d'un profil, du plus récent au plus ancien |
| `argvus-backup restore INSTANTANÉ --target DOSSIER [--preset PROFIL] [--include CHEMIN]... [--yes]` | Restaure un instantané, ou une partie, dans un dossier |
| `argvus-backup status [--json] [--notify]` | Affiche la dernière sauvegarde de chaque profil ; `--notify` envoie une notification pour chaque sauvegarde en retard; `--json` ajoute à chaque profil le champ `estimated_bytes`, la taille lue par sa dernière sauvegarde réussie, ou `null` |

`PROFIL` est l'identifiant du profil ou son nom. `INSTANTANÉ` est un identifiant, un identifiant court ou `latest`. `--json` affiche les mêmes informations au format JSON, pour les scripts.

`argvus backup` lance la même commande avec les mêmes arguments lorsque le paquet `argvus` est installé. Sans le paquet `argvus-backup`, il s'arrête et affiche `sudo pacman -S argvus-backup`.

## Paquets

Le paquet `argvus-backup` installe :

- le programme sous `/usr/lib/argvus/commands/backup`, avec le lien `/usr/bin/argvus-backup` ;
- l'entrée de bureau `org.argvus.Backup.desktop`, avec les actions **Ouvrir dans le terminal** et **Sauvegarde rapide**, et ses icônes ;
- les unités utilisateur systemd `argvus-backup@.service`, `argvus-backup@.timer`, `argvus-backup-check.service` et `argvus-backup-check.timer` ;
- les catalogues de langue sous `/usr/share/argvus/i18n/`, en 18 langues.

Il dépend de `restic`, `dbus`, `gtk4`, `gtk4-layer-shell`, `glib2` et `hicolor-icon-theme`. Optionnels : `argvus` (la commande `argvus backup`, le thème et la langue ARGVUS, et la fenêtre terminal de l'interface terminal), `openssh` (destinations SFTP), et `gnome-keyring` ou `kwallet` (un fournisseur Secret Service qui conserve les mots de passe des dépôts). Installer le paquet n'écrit jamais dans votre répertoire personnel.

## Dépannage

- **« Disk not connected »** : branchez le disque externe qui contient le dépôt, puis réessayez. ARGVUS Backup n'écrit jamais sur un autre disque à sa place.
- **« Not set up »** : le mot de passe du dépôt n'est pas dans le trousseau. Connectez-vous au dépôt existant, ou créez-en un nouveau.
- **Une exécution est refusée parce que le dépôt est occupé** : une autre sauvegarde, restauration ou conservation utilise le dépôt. Attendez qu'elle se termine.
- **SFTP échoue immédiatement** : vérifiez que la clé SSH est chargée dans `ssh-agent`, et connectez-vous une fois avec `ssh utilisateur@serveur` pour accepter la clé d'hôte du serveur.
- **Pas de notifications** : vérifiez le réglage **Notifications**, et qu'un service de notifications tourne dans votre session.
- **« La destination est l’un des dossiers à sauvegarder, ou en contient un »** : choisissez un dossier en dehors. Le profil ne peut pas être enregistré, et aucun dépôt n’est créé ni sauvegardé, tant que vous ne l’avez pas fait.
