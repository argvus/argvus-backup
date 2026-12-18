---
title: ARGVUS Backup
description: Haz copias de seguridad de tus archivos con restic y restáuralos, en una ventana o en la terminal.
---

# ARGVUS Backup

ARGVUS Backup hace copias de seguridad de los archivos que eliges y los restaura cuando los necesitas. Usa [restic](https://restic.net/) como motor: restic se encarga del cifrado y de la deduplicación, así que ARGVUS Backup no tiene un formato de copia propio. Tiene una ventana (GTK 4), una interfaz de terminal (Ratatui) y una superposición rápida, y todas muestran los mismos perfiles y las mismas copias.

ARGVUS Backup es un proyecto independiente. Funciona sin el escritorio ARGVUS. Cuando el paquete `argvus` está instalado, `argvus backup` también lo ejecuta, y la elección entre ventana y terminal sigue al Centro de control de ARGVUS.

```bash
argvus-backup                  # ventana, o la interfaz de terminal si no hay pantalla
argvus-backup --gui            # ventana
argvus-backup --tui            # interfaz de terminal
argvus-backup quick            # superposición pequeña para iniciar una copia
argvus-backup presets          # lista los perfiles
argvus-backup run home         # haz ahora la copia del perfil «home»
argvus-backup status           # última copia y próxima ejecución de cada perfil
```

## Perfiles

Un **perfil** indica qué copiar, dónde guardarlo, cuándo ejecutarlo y cuánto tiempo conservar las copias antiguas. ARGVUS Backup trae cinco perfiles integrados:

| Perfil | Qué incluye |
|---|---|
| Full HOME | Tu carpeta personal completa |
| Essentials | Documentos, Imágenes, Vídeos y Música |
| Settings | `~/.config`, `~/.local/share` y tus dotfiles |
| Development | `~/Projects`, sin carpetas `target` ni `node_modules` |
| Keys and access | `~/.ssh` y `~/.gnupg` |

Un perfil integrado aparece en la lista hasta que lo guardes. Al guardarlo o duplicarlo se escribe un archivo en tu configuración; un perfil guardado con el mismo id sustituye al integrado. Un perfil integrado no se puede eliminar: duplícalo para crear el tuyo. **Eliminar un perfil nunca borra sus copias**; permanecen en el repositorio.

En el editor de perfiles configuras:

- **Incluido**: carpetas y orígenes como `~/carpeta`, `/ruta`, `home`, `dotfiles` o `xdg:documents`.
- **Excluido**: patrones como `*.tmp`, `~/Videos/raw` o `node_modules`.
- **Exclusiones predeterminadas**: interruptores de las exclusiones que se describen abajo.
- **Destino**, **Programación** y **Retención**.

Las exclusiones predeterminadas son: `~/.cache`, la papelera del escritorio, las carpetas `node_modules`, las carpetas `target` de Rust, las bibliotecas de juegos de Steam (`steamapps`), los montajes FUSE como la unidad de ARGVUS Connect, y el propio destino de la copia cuando está dentro de una carpeta copiada. Cada una, salvo el propio destino de las copias, se puede desactivar para un solo perfil; el destino siempre está excluido, para que un repositorio nunca copie su propio contenido. El editor mide el tamaño de un perfil cuando lo pides (Intro en la interfaz de terminal), para que veas lo que leerá una ejecución.

## Destinos

El destino de un perfil contiene un repositorio de restic. Hay dos tipos:

- **Carpeta o disco externo**: una carpeta local. En una carpeta de un disco externo, ARGVUS Backup registra el sistema de archivos de ese disco cuando eliges el destino, y cada ejecución comprueba que ese mismo disco esté montado. Si el disco no está conectado, el perfil muestra «Disk not connected» y la ejecución termina. Nunca se crea un repositorio en el disco equivocado.
- **Servidor (SFTP)**: `usuario@servidor:/carpeta`, o `usuario@servidor:2222:/carpeta` con puerto. ARGVUS Backup ejecuta `ssh` en modo por lotes, que nunca hace preguntas. La clave SSH debe estar cargada antes en `ssh-agent`, y la clave de host del servidor debe ser ya conocida. Si no, la ejecución falla al instante.

Cuando los orígenes y el destino están en el mismo disco, ARGVUS Backup lo advierte, porque una copia en ese disco se pierde junto con el original si el disco falla.

Antes de usar un destino, ARGVUS Backup mide el perfil (se puede cancelar) y muestra el tamaño estimado y el número de archivos de la primera copia, el espacio libre en el destino y las advertencias. Avisa cuando la primera copia no cabe y cuando el destino está en el mismo disco que los archivos. La advertencia del mismo disco se repite al crear un repositorio, y `run` en la línea de comandos solo la muestra, para que las copias programadas sigan funcionando. El espacio libre de un servidor SFTP o de un disco no conectado es desconocido. El destino solo se usa después de elegir **Usar este destino**; cuando hay una advertencia, **Cancelar** tiene el foco. El tamaño es una estimación máxima para la primera copia; las siguientes guardan solo lo que cambió.

Un destino local que es una de las carpetas a copiar, o que contiene una, se rechaza al guardar el perfil, al crear el repositorio y al ejecutar una copia. Un repositorio que ya esté en un lugar así todavía se puede leer y restaurar.

## Contraseña del repositorio

Al crear un repositorio se pide la contraseña dos veces y después aparece una advertencia: la contraseña cifra cada copia, y si la pierdes, nadie puede recuperar las copias, ni ARGVUS ni restic. Anótala en un lugar seguro.

- La contraseña se guarda solo en el **Secret Service** (tu llavero, por ejemplo GNOME Keyring o KWallet), y se pasa a restic a través de su entorno.
- Nunca aparece en un archivo de perfil, en `config.toml`, en el historial, en un registro ni en una línea de comandos.
- Los perfiles que usan el mismo repositorio comparten su contraseña.
- Si no se puede acceder al Secret Service, ARGVUS Backup no puede leer la contraseña y el repositorio aparece como no configurado.

Al conectar con un repositorio existente, la contraseña se pide de la misma forma.

## Hacer copias

Inicia una copia con **Ctrl+R** en la ventana, con `r` en la página Resumen de la interfaz de terminal, con Intro en la superposición rápida, o desde la línea de comandos:

```bash
argvus-backup run home                # hacer la copia ahora
argvus-backup run home --dry-run      # leer todo e informar, sin guardar nada
```

Una ejecución de prueba no se registra en el historial. Mientras una copia se ejecuta, la ventana y la interfaz de terminal muestran su progreso, y `s` en la interfaz de terminal pregunta si debe detenerse. En la línea de comandos, Ctrl+C la detiene.

Cada ejecución termina con uno de estos resultados:

- **Correcta**: se guardaron todos los archivos.
- **Incompleta**: se guardó una instantánea, pero algunos archivos no se pudieron leer. La línea de comandos termina con código 3, y se envía una notificación.
- **Cancelada**: detuviste la ejecución. La línea de comandos termina con código 130.
- **Fallida**: la ejecución no terminó. Se envía una notificación.

Dos operaciones sobre el mismo repositorio no pueden ejecutarse a la vez. Una copia, una restauración o una ejecución de retención desde otra ventana, la interfaz de terminal, la superposición rápida o el temporizador se rechaza mientras otra la tenga bloqueada.

## Restaurar

Restaurar explora las instantáneas de un perfil: eliges una, entras en sus carpetas, marcas los archivos que quieras y restauras los elementos marcados o todo. El destino de la restauración puede ser:

- **En una carpeta nueva** (predeterminado): los archivos van a una carpeta nueva en tu carpeta personal, llamada `Restored` seguido de la fecha y la hora. Puedes cambiar la carpeta. Tus archivos actuales no se tocan.
- **Sobre los archivos originales**: la versión de la copia sustituye a los archivos en su sitio. Los archivos cambiados desde la instantánea se reemplazan, y esto no se puede deshacer. ARGVUS Backup pregunta antes, y **Cancelar** tiene el foco.

Restaurar desde la línea de comandos:

```bash
argvus-backup restore latest --target ~/Restored --include /home/me/Documents/report.odt
argvus-backup restore 4f2a9c1b --target /          # sobre los archivos originales, pregunta antes
```

La instantánea puede ser un id, un id corto o `latest`. `--preset` limita la búsqueda a un perfil; sin él, se buscan todos. `--include` restaura solo esa ruta, y puedes repetirlo. `--target /` restaura sobre los archivos originales y pregunta antes. Usa `--yes` para omitir la pregunta. Como indica la ayuda de la línea de comandos, lo recomendable es una carpeta nueva o vacía.

## Retención

La retención decide cuántas instantáneas antiguas se conservan. Está **desactivada de forma predeterminada**, así que nada se elimina mientras no la actives. Cuando está activa, los valores predeterminados conservan 7 instantáneas diarias, 4 semanales y 6 mensuales, y puedes cambiar cada número. Al menos un número debe ser mayor que cero.

Cuando ejecutas la retención tú mismo, ARGVUS Backup primero muestra una **vista previa** de las instantáneas que eliminaría y las que conservaría, y pregunta antes de eliminar nada. Una copia programada aplica la retención tras una ejecución correcta, sin vista previa, y solo si está activa para ese perfil.

## Programación

Un perfil puede ejecutarse según un horario: a diario a las 03:00, semanalmente los domingos a las 03:00, cada hora, o con una expresión de calendario personalizada de systemd, como `Mon..Fri 18:00`.

Las programaciones usan **temporizadores de usuario de systemd**; no hace falta acceso de root:

- Cada perfil programado tiene un temporizador, `argvus-backup@<perfil>.timer`, con `Persistent=true`. Una ejecución que se perdió mientras el equipo estaba apagado se hace al siguiente arranque. Cada ejecución tiene un retardo aleatorio de hasta cinco minutos.
- La programación en sí es un archivo drop-in, `$XDG_CONFIG_HOME/systemd/user/argvus-backup@<perfil>.timer.d/schedule.conf`, que se escribe al guardar la programación. El paquete no escribe nada en tu carpeta personal.
- Las copias programadas se ejecutan con prioridad de CPU baja y prioridad de disco de inactividad, para no ralentizar la sesión.
- El temporizador de comprobación, `argvus-backup-check.timer`, ejecuta `argvus-backup status --notify` diez minutos después de que arranque el gestor de usuario y luego cada seis horas. Está activo mientras haya al menos un perfil programado. Avisa de las copias atrasadas: un perfil programado cuya última copia correcta es más antigua que un intervalo de su programación más un margen de dos horas.

ARGVUS Backup envía una notificación de escritorio cuando una ejecución programada o manual **falla**, termina **incompleta**, o una copia programada está **atrasada**. Las ejecuciones correctas son silenciosas; su resultado queda en el historial. Desactiva las notificaciones en **Ajustes** si no las quieres.

Un perfil importado nunca inicia una programación por sí mismo: su programación permanece desactivada hasta que la actives.

## Importar y exportar perfiles

Para **exportar** un perfil, usa `e` en la interfaz de terminal (el nombre de archivo sugerido es `~/<id>.toml`) o **Exportar** en la ventana. La exportación es un archivo TOML sencillo con los orígenes, las exclusiones, el destino y la programación del perfil.

Para **importar** un perfil, usa `i` en la interfaz de terminal o **Importar** en la ventana. ARGVUS Backup lee y comprueba el archivo, y luego muestra una vista previa con el nombre, los orígenes y el destino. No se guarda nada hasta que confirmes. Si ya existe un perfil con el mismo id, el importado recibe un id nuevo. La importación nunca incluye una contraseña: un archivo con una clave de tipo contraseña se rechaza.

## Historial

Cada copia y cada restauración se registra, sea cual sea su resultado. El historial se guarda en `$XDG_STATE_HOME/argvus/backup/history/`, con un archivo por perfil (`<perfil>.jsonl`). Las ejecuciones de prueba no se registran. En la página **Historial**, elige una ejecución para ver su hora de inicio, su duración, su resultado, el número de archivos y su tamaño, la instantánea y los errores.

## Ventana

La ventana tiene cinco páginas: **Resumen**, **Perfiles**, **Restaurar**, **Historial** y **Ajustes**. El resumen muestra el perfil elegido con su destino, el estado de su repositorio, su última copia, su próxima copia y el almacenamiento usado. La línea **Tamaño estimado** del resumen se mide en segundo plano y muestra el espacio libre en el destino; antes de la primera copia correcta avisa si el tamaño no cabe. Mientras se mide muestra **Midiendo…** o el tamaño de la última copia correcta. Un perfil sin destino también la muestra, para ayudarte a elegir un disco.

| Tecla | Acción |
|---|---|
| Alt + 1 a 5 | Ir a la página con ese número |
| Ctrl+R | Iniciar una copia del perfil elegido |
| Ctrl+S | Guardar el perfil que se edita |
| Esc | Volver; en el Resumen, cerrar la ventana |
| Ctrl+Q | Cerrar la ventana |

Si cierras la ventana mientras se ejecuta una operación larga, pregunta primero y detiene la operación antes de cerrarse.

## Interfaz de terminal

Inícala con `argvus-backup --tui`. Tiene las mismas cinco páginas; cambia entre ellas con Tab, Mayús+Tab o las teclas 1 a 5.

| Tecla | Acción |
|---|---|
| ↑ ↓, j k | Mover la selección |
| Inicio, Fin, RePág, AvPág | Ir a la primera o última fila, o avanzar diez filas |
| Intro | Activar la fila seleccionada |
| Esc | Volver |
| ? | Mostrar todas las teclas |
| q, Ctrl+C | Salir |
| r | Resumen: iniciar una copia |
| s | Detener la copia en curso (pregunta antes) |
| u | Perfiles: usar el perfil seleccionado en el Resumen |
| n | Perfiles: nuevo perfil |
| c | Perfiles: duplicar el perfil seleccionado |
| r | Perfiles: renombrar el perfil seleccionado |
| d | Perfiles: eliminar un perfil guardado (pregunta antes); en el editor, quitar el elemento seleccionado |
| e | Perfiles: exportar el perfil seleccionado |
| i | Perfiles: importar un archivo de perfil |
| Espacio | Restaurar: marcar o desmarcar un elemento |
| r | Restaurar: restaurar los elementos marcados, o el seleccionado |
| a | Restaurar: restaurar todo el contenido de la instantánea |
| l | Restaurar: volver a cargar las instantáneas |
| Retroceso, Izquierda | Restaurar: subir una carpeta |
| Ctrl+S | Editor: guardar el perfil |

Intro sobre una fila del Historial muestra los detalles de esa ejecución.

## Superposición rápida

`argvus-backup quick` abre una superposición pequeña, que también está disponible como la acción del escritorio **Copia rápida**. Lista los perfiles que tienen un destino, con el estado de cada repositorio. Elige uno con las flechas y pulsa Intro: la copia empieza y se muestra su progreso. Esc cierra la superposición; si hay una copia en curso, el primer Esc pregunta si debe detenerse, y un segundo Esc la detiene. Cerrar la superposición detiene una copia que ella haya iniciado. Con un compositor Wayland que admita layer-shell, la superposición flota sobre el escritorio; si no, es una ventana normal pequeña.

## Elegir la interfaz

Sin opciones, `argvus-backup` elige la interfaz en este orden:

1. La opción `--gui` o `--tui`.
2. Con ARGVUS instalado, la elección del Centro de control de ARGVUS: Apariencia → Estilo de aplicaciones → Interfaces de aplicaciones → ARGVUS Backup (o `argvus control-center appearance backup`).
3. Sin ARGVUS, el ajuste `interface` de `config.toml` (`gui` o `tui`).
4. La ventana, si hay pantalla disponible (`WAYLAND_DISPLAY` o `DISPLAY`); si no, la interfaz de terminal.

Con ARGVUS instalado, la elección se comparte con el Centro de control, y la página **Ajustes** lo indica. Con ARGVUS en modo de ventanas flotantes, se abre la ventana en lugar de la interfaz de terminal. Cuando la interfaz de terminal se inicia fuera de un terminal, por ejemplo desde el menú de aplicaciones, ARGVUS Backup abre para ella una ventana de terminal mediante `argvus tui-terminal`; eso requiere el paquete `argvus`.

### Una ventana

Cada interfaz se abre una sola vez. Si la ventana ya está abierta, volver a iniciarla (`argvus-backup` o `argvus-backup --gui`) enfoca esa ventana y Hyprland cambia al espacio de trabajo donde está. La interfaz de terminal funciona igual cuando su ventana de terminal ya está abierta. Un bloqueo de inicio en `$XDG_RUNTIME_DIR` además evita que dos inicios rápidos abran dos ventanas de terminal. Fuera de Hyprland, ARGVUS no puede encontrar ni enfocar una ventana abierta: la ventana depende entonces de GApplication, que trae al frente la abierta, y el bloqueo solo cubre el momento en que se inicia la ventana de terminal. Una interfaz de terminal iniciada dentro de un terminal que ya tienes siempre se ejecuta allí. La superposición rápida tiene su propia identidad y no se ve afectada.

## Ajustes

Abre **Ajustes** desde su página en la ventana o en la interfaz de terminal. Los ajustes se guardan en `config.toml` solo cuando los guardas:

- **Interfaz**: la ventana o la interfaz de terminal, que se usa cuando no se indica ninguna opción. Se muestra como compartida con ARGVUS cuando ARGVUS la controla.
- **Notificaciones**: si las copias fallidas, incompletas y atrasadas envían una notificación de escritorio.

La página también muestra las carpetas de los perfiles y del historial.

## Dónde están tus datos

```text
~/.config/argvus/backup/                 (o $XDG_CONFIG_HOME/argvus/backup/)
├── config.toml                          ajustes, solo se escriben al guardar
└── presets/<id>.toml                    perfiles guardados

~/.local/state/argvus/backup/            (o $XDG_STATE_HOME/argvus/backup/)
└── history/<id>.jsonl                   historial de ejecuciones, un archivo por perfil

~/.config/systemd/user/argvus-backup@<id>.timer.d/schedule.conf
                                         programación de un perfil, si está programado
$XDG_RUNTIME_DIR/argvus-backup/          bloqueos de los repositorios (sin XDG_RUNTIME_DIR, en la carpeta de estado)
$XDG_RUNTIME_DIR/argvus-backup-tui.lock  bloqueo de inicio de la ventana de terminal (sin XDG_RUNTIME_DIR, en /tmp)
```

El propio repositorio está donde lo elegiste: una carpeta, un disco externo o un servidor. Tus copias se guardan ahí, no en estas carpetas.

## Referencia de la línea de comandos

| Comando | Finalidad |
|---|---|
| `argvus-backup` | Abre la interfaz que elige la opción o el ajuste |
| `argvus-backup --gui`, `--tui` | Abre la ventana o la interfaz de terminal |
| `argvus-backup quick` | Abre la superposición rápida |
| `argvus-backup presets [--json]` | Lista los perfiles: id, nombre, destino y programación |
| `argvus-backup run PERFIL [--dry-run]` | Hace la copia del perfil ahora; `--dry-run` no guarda nada |
| `argvus-backup snapshots PERFIL [--json]` | Lista las instantáneas de un perfil, de la más reciente a la más antigua |
| `argvus-backup restore INSTANTÁNEA --target CARPETA [--preset PERFIL] [--include RUTA]... [--yes]` | Restaura una instantánea, o una parte, en una carpeta |
| `argvus-backup status [--json] [--notify]` | Muestra la última copia de cada perfil; `--notify` envía una notificación por cada copia atrasada; `--json` añade a cada perfil el campo `estimated_bytes`, el tamaño leído por su última copia correcta, o `null` |

`PERFIL` es el id del perfil o su nombre. `INSTANTÁNEA` es un id, un id corto o `latest`. `--json` imprime la misma información en JSON, para scripts.

`argvus backup` ejecuta el mismo comando con los mismos argumentos cuando el paquete `argvus` está instalado. Sin el paquete `argvus-backup`, se detiene y muestra `sudo pacman -S argvus-backup`.

## Paquetes

El paquete `argvus-backup` instala:

- el programa como `/usr/lib/argvus/commands/backup`, con el enlace `/usr/bin/argvus-backup`;
- la entrada de escritorio `org.argvus.Backup.desktop`, con las acciones **Abrir en la terminal** y **Copia rápida**, y sus iconos;
- las unidades de usuario de systemd `argvus-backup@.service`, `argvus-backup@.timer`, `argvus-backup-check.service` y `argvus-backup-check.timer`;
- los catálogos de idioma bajo `/usr/share/argvus/i18n/`, en 18 idiomas.

Depende de `restic`, `dbus`, `gtk4`, `gtk4-layer-shell`, `glib2` y `hicolor-icon-theme`. Opcionales: `argvus` (el comando `argvus backup`, el tema y el idioma de ARGVUS, y la ventana de terminal de la interfaz de terminal), `openssh` (destinos SFTP), y `gnome-keyring` o `kwallet` (un proveedor de Secret Service que guarda las contraseñas de los repositorios). Instalar el paquete nunca escribe en tu carpeta personal.

## Solución de problemas

- **«Disk not connected»**: conecta el disco externo que contiene el repositorio y vuelve a intentarlo. ARGVUS Backup nunca escribe en otro disco en su lugar.
- **«Not set up»**: la contraseña del repositorio no está en el llavero. Conéctate al repositorio existente o crea uno nuevo.
- **Una ejecución se rechaza porque el repositorio está ocupado**: otra copia, restauración o ejecución de retención está usando el repositorio. Espera a que termine.
- **SFTP falla al instante**: comprueba que la clave SSH esté cargada en `ssh-agent`, y conéctate una vez con `ssh usuario@servidor` para aceptar la clave de host del servidor.
- **No hay notificaciones**: revisa el ajuste **Notificaciones** y que un servicio de notificaciones esté en marcha en tu sesión.
- **"El destino es una de las carpetas que se copian, o contiene una de ellas"**: elige una carpeta fuera de ellas. El perfil no se puede guardar, ni se crea un repositorio ni se hace una copia, hasta que lo hagas.
