---
title: ARGVUS Backup
description: Faça cópias de segurança dos seus ficheiros com o restic e restaure-os, numa janela ou no terminal.
---

# ARGVUS Backup

O ARGVUS Backup faz cópias de segurança dos ficheiros que escolhe e restaura-os quando precisa. Usa o [restic](https://restic.net/) como motor: o restic trata da cifragem e da deduplicação, por isso o ARGVUS Backup não tem um formato de cópia próprio. Tem uma janela (GTK 4), uma interface de terminal (Ratatui) e uma sobreposição rápida, e todas mostram os mesmos perfis e as mesmas cópias.

O ARGVUS Backup é um projeto independente. Funciona sem o ambiente de trabalho ARGVUS. Quando o pacote `argvus` está instalado, `argvus backup` também o executa, e a escolha entre janela e terminal segue o Centro de Controlo ARGVUS.

```bash
argvus-backup                  # janela, ou a interface de terminal sem ecrã
argvus-backup --gui            # janela
argvus-backup --tui            # interface de terminal
argvus-backup quick            # pequena sobreposição para iniciar uma cópia
argvus-backup presets          # lista os perfis
argvus-backup run home         # faz agora a cópia do perfil «home»
argvus-backup status           # última cópia e próxima execução de cada perfil
```

## Perfis

Um **perfil** indica o que copiar, onde o guardar, quando o executar e durante quanto tempo manter as cópias antigas. O ARGVUS Backup inclui cinco perfis incorporados:

| Perfil | O que inclui |
|---|---|
| Full HOME | A sua pasta pessoal completa |
| Essentials | Documentos, Imagens, Vídeos e Música |
| Settings | `~/.config`, `~/.local/share` e os seus dotfiles |
| Development | `~/Projects`, sem as pastas `target` e `node_modules` |
| Keys and access | `~/.ssh` e `~/.gnupg` |

Um perfil incorporado fica listado até o guardar. Guardá-lo ou duplicá-lo escreve um ficheiro na sua configuração; um perfil guardado com o mesmo id substitui o incorporado. Um perfil incorporado não pode ser eliminado: duplique-o para criar o seu. **Eliminar um perfil nunca apaga as suas cópias**; continuam no repositório.

No editor de perfis define:

- **Incluído**: pastas e origens como `~/pasta`, `/caminho`, `home`, `dotfiles` ou `xdg:documents`.
- **Excluído**: padrões como `*.tmp`, `~/Videos/raw` ou `node_modules`.
- **Exclusões predefinidas**: interruptores para as exclusões descritas abaixo.
- **Destino**, **Agendamento** e **Retenção**.

As exclusões predefinidas são: `~/.cache`, o lixo do ambiente de trabalho, as pastas `node_modules`, as pastas `target` do Rust, as bibliotecas de jogos do Steam (`steamapps`), os pontos de montagem FUSE como a unidade do ARGVUS Connect, e o próprio destino da cópia quando está dentro de uma pasta copiada. Cada uma, exceto o próprio destino das cópias, pode ser desativada para um único perfil; o destino fica sempre excluído, para que um repositório nunca copie a si próprio. O editor mede o tamanho de um perfil quando o pede (Enter na interface de terminal), para ver o que uma execução vai ler.

## Destinos

O destino de um perfil contém um repositório restic. Há dois tipos:

- **Pasta ou disco externo**: uma pasta local. Para uma pasta num disco externo, o ARGVUS Backup regista o sistema de ficheiros desse disco quando escolhe o destino, e cada execução verifica que esse mesmo disco está montado. Se o disco não estiver ligado, o perfil mostra «Disk not connected» e a execução termina. Nunca se cria um repositório no disco errado.
- **Servidor (SFTP)**: `utilizador@servidor:/pasta`, ou `utilizador@servidor:2222:/pasta` com porta. O ARGVUS Backup executa o `ssh` em modo batch, que nunca faz perguntas. A chave SSH tem de estar carregada antecipadamente no `ssh-agent`, e a chave do anfitrião do servidor já tem de ser conhecida. Caso contrário, a execução falha de imediato.

Quando as origens e o destino estão no mesmo disco, o ARGVUS Backup avisa, porque uma cópia nesse disco perde-se junto com o original se o disco avariar.

Antes de usar um destino, o ARGVUS Backup mede o perfil (a medição pode ser cancelada) e mostra o tamanho estimado e o número de ficheiros da primeira cópia, o espaço livre no destino e os avisos. Avisa quando a primeira cópia não cabe e quando o destino está no mesmo disco que os ficheiros. O aviso do mesmo disco repete-se ao criar um repositório, e o `run` na linha de comandos apenas o mostra, para que as cópias agendadas continuem a funcionar. O espaço livre de um servidor SFTP ou de um disco não ligado é desconhecido. O destino só é usado depois de escolher **Usar este destino**; quando há um aviso, o foco fica em **Cancelar**. O tamanho é uma estimativa máxima para a primeira cópia; as seguintes guardam apenas o que mudou.

Um destino local que é uma das pastas a copiar, ou que contém uma delas, é recusado ao guardar o perfil, ao criar o repositório e ao executar uma cópia. Um repositório que já esteja num lugar assim ainda pode ser lido e restaurado.

## Palavra-passe do repositório

Ao criar um repositório, a palavra-passe é pedida duas vezes e depois aparece um aviso: a palavra-passe cifra cada cópia, e se a perder, ninguém consegue recuperar as cópias, nem o ARGVUS nem o restic. Anote-a num local seguro.

- A palavra-passe fica guardada apenas no **Secret Service** (o seu porta-chaves, por exemplo GNOME Keyring ou KWallet), e é passada ao restic através do ambiente.
- Nunca aparece num ficheiro de perfil, no `config.toml`, no histórico, num registo ou numa linha de comandos.
- Os perfis que usam o mesmo repositório partilham a sua palavra-passe.
- Se não for possível aceder ao Secret Service, o ARGVUS Backup não consegue ler a palavra-passe e o repositório aparece como não configurado.

Ao ligar a um repositório existente, a palavra-passe é pedida da mesma forma.

## Fazer uma cópia

Inicie uma cópia com **Ctrl+R** na janela, com `r` na página Visão geral da interface de terminal, com Enter na sobreposição rápida, ou a partir da linha de comandos:

```bash
argvus-backup run home                # fazer a cópia agora
argvus-backup run home --dry-run      # ler tudo e relatar, sem guardar nada
```

Uma execução de teste não fica registada no histórico. Enquanto uma cópia decorre, a janela e a interface de terminal mostram o progresso, e `s` na interface de terminal pergunta se deve ser parada. Na linha de comandos, Ctrl+C para-a.

Cada execução termina com um destes resultados:

- **Com sucesso**: todos os ficheiros foram guardados.
- **Incompleta**: foi guardado um snapshot, mas alguns ficheiros não puderam ser lidos. A linha de comandos termina com o código 3, e é enviada uma notificação.
- **Cancelada**: parou a execução. A linha de comandos termina com o código 130.
- **Falhada**: a execução não terminou. É enviada uma notificação.

Duas operações sobre o mesmo repositório não podem correr ao mesmo tempo. Uma cópia, uma restauração ou uma execução de retenção iniciada noutra janela, na interface de terminal, na sobreposição rápida ou pelo temporizador é recusada enquanto outra a tiver bloqueada.

## Restaurar

A restauração navega pelos snapshots de um perfil: escolhe um snapshot, entra nas suas pastas, marca os ficheiros que quer e restaura os itens marcados ou tudo. O destino da restauração é um destes:

- **Para uma pasta nova** (predefinido): os ficheiros vão para uma pasta nova na sua pasta pessoal, chamada `Restored` seguido da data e da hora. Pode alterar a pasta. Os seus ficheiros atuais não são alterados.
- **Sobre os ficheiros originais**: a versão da cópia substitui os ficheiros no seu lugar. Os ficheiros alterados desde o snapshot são substituídos, e isto não pode ser desfeito. O ARGVUS Backup pede confirmação primeiro, e **Cancelar** tem o foco.

Restauração a partir da linha de comandos:

```bash
argvus-backup restore latest --target ~/Restored --include /home/me/Documents/report.odt
argvus-backup restore 4f2a9c1b --target /          # sobre os ficheiros originais, pede confirmação
```

O snapshot pode ser um id, um id curto ou `latest`. O `--preset` limita a pesquisa a um perfil; sem ele, pesquisam-se todos. O `--include` restaura apenas esse caminho, e pode repeti-lo. O `--target /` restaura sobre os ficheiros originais e pede confirmação antes. Use `--yes` para saltar a pergunta. Como a ajuda da linha de comandos indica, o recomendado é uma pasta nova ou vazia como destino.

## Retenção

A retenção decide quantos snapshots antigos manter. Está **desativada por predefinição**, por isso nada é removido enquanto não a ativar. Quando está ativa, os valores predefinidos mantêm 7 snapshots diários, 4 semanais e 6 mensais, e pode alterar cada número. Pelo menos um número tem de ser superior a zero.

Quando executa a retenção manualmente, o ARGVUS Backup mostra primeiro uma **pré-visualização** dos snapshots que removeria e dos que manteria, e pede confirmação antes de remover fosse o que fosse. Uma cópia agendada aplica a retenção depois de uma execução bem-sucedida, sem pré-visualização, e apenas se estiver ativa para esse perfil.

## Agendamento

Um perfil pode correr segundo um horário: todos os dias às 03:00, semanalmente aos domingos às 03:00, de hora a hora, ou com uma expressão de calendário personalizada do systemd, como `Mon..Fri 18:00`.

Os agendamentos usam **temporizadores de utilizador do systemd**; não é preciso acesso de root:

- Cada perfil agendado tem um temporizador, `argvus-backup@<perfil>.timer`, com `Persistent=true`. Uma execução falhada enquanto o computador esteve desligado acontece no arranque seguinte. Cada execução tem um atraso aleatório até cinco minutos.
- O próprio agendamento é um ficheiro drop-in, `$XDG_CONFIG_HOME/systemd/user/argvus-backup@<perfil>.timer.d/schedule.conf`, escrito quando guarda o agendamento. O pacote não escreve nada na sua pasta pessoal.
- As cópias agendadas correm com prioridade de CPU baixa e prioridade de disco «idle», para não atrasar a sessão.
- O temporizador de verificação, `argvus-backup-check.timer`, executa `argvus-backup status --notify` dez minutos depois de o gestor de utilizador arrancar, e depois a cada seis horas. Fica ativo enquanto pelo menos um perfil estiver agendado. Avisa das cópias atrasadas: um perfil agendado cuja última cópia bem-sucedida é mais antiga do que um intervalo do seu agendamento, mais uma margem de duas horas.

O ARGVUS Backup envia uma notificação de ambiente de trabalho quando uma execução agendada ou manual **falha**, termina **incompleta**, ou quando uma cópia agendada está **atrasada**. As execuções bem-sucedidas são silenciosas; o resultado fica no histórico. Desative as notificações em **Definições** se não as quiser.

Um perfil importado nunca inicia um agendamento por si: o agendamento fica desligado até o ligar.

## Importar e exportar perfis

Para **exportar** um perfil, use `e` na interface de terminal (o nome de ficheiro sugerido é `~/<id>.toml`) ou **Exportar** na janela. A exportação é um ficheiro TOML simples com as origens, as exclusões, o destino e o agendamento do perfil.

Para **importar** um perfil, use `i` na interface de terminal ou **Importar** na janela. O ARGVUS Backup lê e verifica o ficheiro e depois mostra uma pré-visualização com o nome, as origens e o destino. Nada é guardado até confirmar. Se já existir um perfil com o mesmo id, o importado recebe um novo id. A importação nunca traz uma palavra-passe: um ficheiro com uma chave do tipo palavra-passe é recusado.

## Histórico

Cada cópia e cada restauração fica registada, seja qual for o resultado. O histórico é guardado em `$XDG_STATE_HOME/argvus/backup/history/`, com um ficheiro por perfil (`<perfil>.jsonl`). As execuções de teste não são registadas. Na página **Histórico**, escolha uma execução para ver a hora de início, a duração, o resultado, o número e o tamanho dos ficheiros, o snapshot e os erros, se existirem.

## Janela

A janela tem cinco páginas: **Visão geral**, **Perfis**, **Restaurar**, **Histórico** e **Definições**. A visão geral mostra o perfil selecionado com o seu destino, o estado do repositório, a última cópia, a próxima cópia e o armazenamento utilizado. A linha **Tamanho estimado** do resumo é medida em segundo plano e mostra o espaço livre no destino; antes da primeira cópia bem-sucedida, avisa se o tamanho não cabe. Durante a medição, mostra **A medir…** ou o tamanho da última cópia bem-sucedida. Um perfil sem destino também a mostra, para ajudar a escolher um disco.

| Tecla | Ação |
|---|---|
| Alt + 1 a 5 | Ir para a página com esse número |
| Ctrl+R | Iniciar uma cópia do perfil selecionado |
| Ctrl+S | Guardar o perfil em edição |
| Esc | Voltar; na visão geral, fechar a janela |
| Ctrl+Q | Fechar a janela |

Fechar a janela enquanto decorre uma operação longa pede confirmação primeiro e para a operação antes de fechar.

## Interface de terminal

Inicie-a com `argvus-backup --tui`. Tem as mesmas cinco páginas; mude entre elas com Tab, Shift+Tab ou as teclas 1 a 5.

| Tecla | Ação |
|---|---|
| ↑ ↓, j k | Mover a seleção |
| Home, End, PgUp, PgDn | Ir para a primeira ou última linha, ou avançar dez linhas |
| Enter | Ativar a linha selecionada |
| Esc | Voltar |
| ? | Mostrar todas as teclas |
| q, Ctrl+C | Sair |
| r | Visão geral: iniciar uma cópia |
| s | Parar a cópia em curso (pede confirmação) |
| u | Perfis: usar o perfil selecionado na visão geral |
| n | Perfis: novo perfil |
| c | Perfis: duplicar o perfil selecionado |
| r | Perfis: mudar o nome do perfil selecionado |
| d | Perfis: eliminar um perfil guardado (pede confirmação); no editor, remover o item selecionado |
| e | Perfis: exportar o perfil selecionado |
| i | Perfis: importar um ficheiro de perfil |
| Espaço | Restaurar: marcar ou desmarcar um item |
| r | Restaurar: restaurar os itens marcados, ou o selecionado |
| a | Restaurar: restaurar tudo o que está no snapshot |
| l | Restaurar: recarregar os snapshots |
| Backspace, Esquerda | Restaurar: subir uma pasta |
| Ctrl+S | Editor: guardar o perfil |

Enter numa linha do Histórico mostra os detalhes dessa execução.

## Sobreposição rápida

`argvus-backup quick` abre uma pequena sobreposição, também disponível como a ação do ambiente de trabalho **Cópia rápida**. Lista os perfis que têm um destino, com o estado de cada repositório. Escolha um com as setas e prima Enter: a cópia começa e o progresso é mostrado. Esc fecha a sobreposição; enquanto uma cópia decorre, o primeiro Esc pergunta se deve ser parada, e um segundo Esc para-a. Fechar a sobreposição para uma cópia que tenha iniciado. Com um compositor Wayland que suporte layer-shell, a sobreposição flutua sobre o ambiente de trabalho; caso contrário, é uma pequena janela normal.

## Escolher a interface

Sem opções, o `argvus-backup` escolhe a interface por esta ordem:

1. A opção `--gui` ou `--tui`.
2. Com o ARGVUS instalado, a escolha feita no Centro de Controlo ARGVUS: Aspeto → Estilo das aplicações → Interfaces das aplicações → ARGVUS Backup (ou `argvus control-center appearance backup`).
3. Sem ARGVUS, a definição `interface` do `config.toml` (`gui` ou `tui`).
4. A janela, se houver um ecrã disponível (`WAYLAND_DISPLAY` ou `DISPLAY`); caso contrário, a interface de terminal.

Com o ARGVUS instalado, a escolha é partilhada com o Centro de Controlo, e a página **Definições** indica-o. Com o ARGVUS no modo de janelas flutuantes, abre-se a janela em vez da interface de terminal. Quando a interface de terminal é iniciada fora de um terminal, por exemplo a partir do menu de aplicações, o ARGVUS Backup abre para ela uma janela de terminal através do `argvus tui-terminal`; isso requer o pacote `argvus`.

### Uma janela

Cada interface abre apenas uma vez. Se a janela já estiver aberta, iniciá-la novamente (`argvus-backup` ou `argvus-backup --gui`) dá foco a essa janela, e o Hyprland muda para o espaço de trabalho onde ela está. A interface de terminal funciona da mesma forma quando a janela de terminal já está aberta. Um bloqueio de arranque em `$XDG_RUNTIME_DIR` impede também que dois arranques rápidos abram duas janelas de terminal. Fora do Hyprland, o ARGVUS não consegue encontrar nem focar uma janela aberta: a janela depende então do GApplication, que traz a aberta para a frente, e o bloqueio só cobre o momento em que a janela de terminal arranca. Uma interface de terminal iniciada dentro de um terminal que já tem corre sempre nesse terminal. A sobreposição rápida tem identidade própria e não é afetada.

## Definições

Abra **Definições** a partir da sua página na janela ou na interface de terminal. As definições só são guardadas no `config.toml` quando as guardar:

- **Interface**: a janela ou a interface de terminal, usada quando não é dada nenhuma opção. É mostrada como partilhada com o ARGVUS quando é o ARGVUS que a controla.
- **Notificações**: se as cópias falhadas, incompletas e atrasadas enviam uma notificação de ambiente de trabalho.

A página mostra também as pastas dos perfis e do histórico.

## Onde estão os seus dados

```text
~/.config/argvus/backup/                 (ou $XDG_CONFIG_HOME/argvus/backup/)
├── config.toml                          definições, escritas apenas quando as guarda
└── presets/<id>.toml                    perfis guardados

~/.local/state/argvus/backup/            (ou $XDG_STATE_HOME/argvus/backup/)
└── history/<id>.jsonl                   histórico de execuções, um ficheiro por perfil

~/.config/systemd/user/argvus-backup@<id>.timer.d/schedule.conf
                                         agendamento de um perfil, se estiver agendado
$XDG_RUNTIME_DIR/argvus-backup/          bloqueios dos repositórios (sem XDG_RUNTIME_DIR, na pasta de estado)
$XDG_RUNTIME_DIR/argvus-backup-tui.lock  bloqueio de arranque da janela de terminal (sem XDG_RUNTIME_DIR, em /tmp)
```

O próprio repositório está onde o escolheu: uma pasta, um disco externo ou um servidor. As suas cópias ficam lá, e não nestas pastas.

## Referência da linha de comandos

| Comando | Finalidade |
|---|---|
| `argvus-backup` | Abre a interface escolhida por opção ou definição |
| `argvus-backup --gui`, `--tui` | Abre a janela ou a interface de terminal |
| `argvus-backup quick` | Abre a sobreposição rápida |
| `argvus-backup presets [--json]` | Lista os perfis: id, nome, destino e agendamento |
| `argvus-backup run PERFIL [--dry-run]` | Faz a cópia de um perfil agora; `--dry-run` não guarda nada |
| `argvus-backup snapshots PERFIL [--json]` | Lista os snapshots de um perfil, do mais recente para o mais antigo |
| `argvus-backup restore SNAPSHOT --target PASTA [--preset PERFIL] [--include CAMINHO]... [--yes]` | Restaura um snapshot, ou uma parte, para uma pasta |
| `argvus-backup status [--json] [--notify]` | Mostra a última cópia de cada perfil; `--notify` envia uma notificação por cada cópia atrasada; `--json` acrescenta a cada perfil o campo `estimated_bytes`, o tamanho lido pela última cópia bem-sucedida, ou `null` |

`PERFIL` é o id do perfil ou o seu nome. `SNAPSHOT` é um id, um id curto ou `latest`. `--json` imprime a mesma informação em JSON, para scripts.

O `argvus backup` executa o mesmo comando com os mesmos argumentos quando o pacote `argvus` está instalado. Sem o pacote `argvus-backup`, para e mostra `sudo pacman -S argvus-backup`.

## Pacotes

O pacote `argvus-backup` instala:

- o programa como `/usr/lib/argvus/commands/backup`, com a ligação `/usr/bin/argvus-backup`;
- a entrada do ambiente de trabalho `org.argvus.Backup.desktop`, com as ações **Abrir no terminal** e **Cópia rápida**, e os seus ícones;
- as unidades de utilizador do systemd `argvus-backup@.service`, `argvus-backup@.timer`, `argvus-backup-check.service` e `argvus-backup-check.timer`;
- os catálogos de idioma em `/usr/share/argvus/i18n/`, em 18 idiomas.

Depende de `restic`, `dbus`, `gtk4`, `gtk4-layer-shell`, `glib2` e `hicolor-icon-theme`. Opcionais: `argvus` (o comando `argvus backup`, o tema e o idioma do ARGVUS, e a janela de terminal da interface de terminal), `openssh` (destinos SFTP) e `gnome-keyring` ou `kwallet` (um fornecedor do Secret Service que guarda as palavras-passe dos repositórios). Instalar o pacote nunca escreve na sua pasta pessoal.

## Resolução de problemas

- **«Disk not connected»**: ligue o disco externo que contém o repositório e tente de novo. O ARGVUS Backup nunca escreve noutro disco em seu lugar.
- **«Not set up»**: a palavra-passe do repositório não está no porta-chaves. Ligue-se ao repositório existente, ou crie um novo.
- **Uma execução é recusada porque o repositório está ocupado**: outra cópia, restauração ou execução de retenção está a usar o repositório. Aguarde que termine.
- **O SFTP falha de imediato**: confirme que a chave SSH está carregada no `ssh-agent`, e ligue-se uma vez com `ssh utilizador@servidor` para aceitar a chave do anfitrião do servidor.
- **Sem notificações**: verifique a definição **Notificações**, e se um serviço de notificações está em execução na sua sessão.
- **"O destino é uma das pastas a copiar, ou contém uma delas"**: escolha uma pasta fora delas. O perfil não pode ser guardado, e nenhum repositório é criado ou copiado, até que o faça.
