---
title: ARGVUS Backup
description: Faça backup dos seus arquivos com o restic e restaure-os, em uma janela ou no terminal.
---

# ARGVUS Backup

O ARGVUS Backup faz backup dos arquivos que você escolhe e os restaura quando precisa. Ele usa o [restic](https://restic.net/) como motor: o restic cuida da criptografia e da deduplicação, então o ARGVUS Backup não tem um formato de backup próprio. Tem uma janela (GTK 4), uma interface de terminal (Ratatui) e uma sobreposição rápida, e todas mostram os mesmos perfis e os mesmos backups.

O ARGVUS Backup é um projeto independente. Ele funciona sem o desktop ARGVUS. Quando o pacote `argvus` está instalado, `argvus backup` também o executa, e a escolha entre janela e terminal segue a Central de Controle ARGVUS.

```bash
argvus-backup                  # janela, ou a interface de terminal sem tela
argvus-backup --gui            # janela
argvus-backup --tui            # interface de terminal
argvus-backup quick            # pequena sobreposição para iniciar um backup
argvus-backup presets          # lista os perfis
argvus-backup run home         # faz agora o backup do perfil "home"
argvus-backup status           # último backup e próxima execução de cada perfil
```

## Perfis

Um **perfil** define o que copiar, onde guardar, quando executar e por quanto tempo manter as cópias antigas. O ARGVUS Backup traz cinco perfis prontos:

| Perfil | O que inclui |
|---|---|
| Full HOME | Toda a sua pasta pessoal |
| Essentials | Documentos, Imagens, Vídeos e Música |
| Settings | `~/.config`, `~/.local/share` e os seus dotfiles |
| Development | `~/Projects`, sem as pastas `target` e `node_modules` |
| Keys and access | `~/.ssh` e `~/.gnupg` |

Um perfil pronto continua listado até você salvá-lo. Salvar ou duplicar cria um arquivo na sua configuração; um perfil salvo com o mesmo id substitui o pronto. Um perfil pronto não pode ser excluído: duplique-o para criar o seu. **Excluir um perfil nunca apaga os seus backups**; eles continuam no repositório.

No editor de perfis você define:

- **Incluído**: pastas e origens como `~/pasta`, `/caminho`, `home`, `dotfiles` ou `xdg:documents`.
- **Excluído**: padrões como `*.tmp`, `~/Videos/raw` ou `node_modules`.
- **Exclusões padrão**: chaves para as exclusões descritas abaixo.
- **Destino**, **Agendamento** e **Retenção**.

As exclusões padrão são: `~/.cache`, a lixeira do desktop, as pastas `node_modules`, as pastas `target` do Rust, as bibliotecas de jogos da Steam (`steamapps`), os pontos de montagem FUSE como a unidade do ARGVUS Connect, e o próprio destino do backup quando ele fica dentro de uma pasta copiada. Cada uma, exceto o próprio destino do backup, pode ser desligada para um único perfil; o destino fica sempre excluído, para que um repositório nunca faça backup de si mesmo. O editor mede o tamanho de um perfil quando você pede (Enter na interface de terminal), para você ver o que uma execução vai ler.

## Destinos

O destino de um perfil guarda um repositório restic. Há dois tipos:

- **Pasta ou disco externo**: uma pasta local. Para uma pasta em um disco externo, o ARGVUS Backup registra o sistema de arquivos desse disco quando você escolhe o destino, e cada execução verifica se esse mesmo disco está montado. Se o disco não estiver conectado, o perfil mostra "Disk not connected" e a execução para. Um repositório nunca é criado no disco errado.
- **Servidor (SFTP)**: `usuario@servidor:/pasta`, ou `usuario@servidor:2222:/pasta` com porta. O ARGVUS Backup executa o `ssh` em modo batch, que nunca faz perguntas. A chave SSH precisa estar carregada antes no `ssh-agent`, e a chave do host do servidor precisa já ser conhecida. Caso contrário, a execução falha imediatamente.

Quando as origens e o destino estão no mesmo disco, o ARGVUS Backup avisa, porque uma cópia nesse disco se perde junto com o original se o disco falhar.

Antes de usar um destino, o ARGVUS Backup mede o perfil (a medição pode ser cancelada) e mostra o tamanho estimado e o número de arquivos do primeiro backup, o espaço livre no destino e os avisos. Ele avisa quando o primeiro backup não cabe e quando o destino está no mesmo disco que os arquivos. O aviso do mesmo disco é repetido ao criar um repositório, e o `run` na linha de comando apenas o exibe, para que os backups agendados continuem funcionando. O espaço livre de um servidor SFTP ou de um disco desconectado não é conhecido. O destino só é usado depois que você escolhe **Usar este destino**; quando há um aviso, o foco fica em **Cancelar**. O tamanho é uma estimativa máxima para o primeiro backup; os seguintes guardam apenas o que mudou.

Um destino local que é uma das pastas a copiar, ou que contém uma delas, é recusado ao salvar o perfil, ao criar o repositório e ao executar um backup. Um repositório que já esteja em um lugar assim ainda pode ser lido e restaurado.

## Senha do repositório

Ao criar um repositório, a senha é pedida duas vezes e depois aparece um aviso: a senha criptografa cada backup, e se você a perder, ninguém consegue recuperar os backups, nem o ARGVUS nem o restic. Anote-a em um lugar seguro.

- A senha fica guardada somente no **Secret Service** (o seu chaveiro, por exemplo GNOME Keyring ou KWallet), e é passada ao restic pelo ambiente.
- Ela nunca aparece em um arquivo de perfil, no `config.toml`, no histórico, em um log ou em uma linha de comando.
- Perfis que usam o mesmo repositório compartilham a senha.
- Se o Secret Service não puder ser acessado, o ARGVUS Backup não consegue ler a senha, e o repositório aparece como não configurado.

Ao conectar a um repositório existente, a senha é pedida do mesmo jeito.

## Fazer um backup

Inicie um backup com **Ctrl+R** na janela, com `r` na página Visão geral da interface de terminal, com Enter na sobreposição rápida, ou pela linha de comando:

```bash
argvus-backup run home                # fazer o backup agora
argvus-backup run home --dry-run      # ler tudo e relatar, sem guardar nada
```

Uma execução de teste não é registrada no histórico. Enquanto um backup roda, a janela e a interface de terminal mostram o progresso, e `s` na interface de terminal pergunta se ele deve ser interrompido. Na linha de comando, Ctrl+C o interrompe.

Cada execução termina com um destes resultados:

- **Sucesso**: todos os arquivos foram salvos.
- **Incompleto**: um snapshot foi salvo, mas alguns arquivos não puderam ser lidos. A linha de comando termina com o código 3, e uma notificação é enviada.
- **Cancelado**: você interrompeu a execução. A linha de comando termina com o código 130.
- **Falhou**: a execução não terminou. Uma notificação é enviada.

Duas operações no mesmo repositório não podem rodar ao mesmo tempo. Um backup, uma restauração ou uma execução de retenção iniciada em outra janela, na interface de terminal, na sobreposição rápida ou pelo temporizador é recusada enquanto outra operação mantém o repositório.

## Restaurar

A restauração percorre os snapshots de um perfil: você escolhe um snapshot, entra nas pastas dele, marca os arquivos que quer e restaura os itens marcados ou tudo. O destino da restauração é um destes:

- **Em uma pasta nova** (padrão): os arquivos vão para uma pasta nova na sua pasta pessoal, chamada `Restored` seguido de data e hora. Você pode mudar a pasta. Os seus arquivos atuais não são alterados.
- **Sobre os arquivos originais**: a versão do backup substitui os arquivos no lugar deles. Arquivos alterados desde o snapshot são substituídos, e isso não pode ser desfeito. O ARGVUS Backup pede confirmação antes, e **Cancelar** tem o foco.

Restauração pela linha de comando:

```bash
argvus-backup restore latest --target ~/Restored --include /home/me/Documents/report.odt
argvus-backup restore 4f2a9c1b --target /          # sobre os arquivos originais, pede confirmação
```

O snapshot pode ser um id, um id curto ou `latest`. `--preset` limita a busca a um perfil; sem ele, todos são pesquisados. `--include` restaura somente esse caminho, e a opção pode ser repetida. `--target /` restaura sobre os arquivos originais e pede confirmação antes. Use `--yes` para pular a pergunta. Como diz a ajuda da linha de comando, o recomendado é uma pasta nova ou vazia como destino.

## Retenção

A retenção define quantos snapshots antigos manter. Ela vem **desligada por padrão**, então nada é removido enquanto você não a ligar. Quando ligada, os valores padrão mantêm 7 snapshots diários, 4 semanais e 6 mensais, e você pode alterar cada número. Pelo menos um número precisa ser maior que zero.

Quando você executa a retenção manualmente, o ARGVUS Backup mostra antes uma **prévia** dos snapshots que removeria e dos que manteria, e pede confirmação antes de remover qualquer coisa. Um backup agendado aplica a retenção depois de uma execução bem-sucedida, sem prévia, e somente se ela estiver ligada para aquele perfil.

## Agendamento

Um perfil pode rodar em um horário: todo dia às 03:00, toda semana aos domingos às 03:00, de hora em hora, ou com uma expressão de calendário personalizada do systemd, como `Mon..Fri 18:00`.

Os agendamentos usam **temporizadores de usuário do systemd**; não é preciso acesso root:

- Cada perfil agendado tem um temporizador, `argvus-backup@<perfil>.timer`, com `Persistent=true`. Uma execução perdida enquanto o computador estava desligado acontece na próxima inicialização. Cada execução tem um atraso aleatório de até cinco minutos.
- O agendamento em si é um arquivo drop-in, `$XDG_CONFIG_HOME/systemd/user/argvus-backup@<perfil>.timer.d/schedule.conf`, escrito quando você salva o agendamento. O pacote não grava nada na sua pasta pessoal.
- Os backups agendados rodam com prioridade de CPU baixa e prioridade de disco "idle", para não deixar a sessão lenta.
- O temporizador de verificação, `argvus-backup-check.timer`, executa `argvus-backup status --notify` dez minutos depois que o gerenciador de usuário inicia, e depois a cada seis horas. Ele fica ativo enquanto pelo menos um perfil estiver agendado. Ele avisa sobre backups atrasados: um perfil agendado cujo último backup bem-sucedido é mais antigo que um intervalo do seu agendamento, mais uma margem de duas horas.

O ARGVUS Backup envia uma notificação do desktop quando uma execução agendada ou manual **falha**, termina **incompleta**, ou quando um backup agendado está **atrasado**. Execuções bem-sucedidas são silenciosas; o resultado fica no histórico. Desligue as notificações em **Configurações** se não quiser recebê-las.

Um perfil importado nunca inicia um agendamento sozinho: o agendamento dele fica desligado até você ligá-lo.

## Importar e exportar perfis

Para **exportar** um perfil, use `e` na interface de terminal (o nome de arquivo sugerido é `~/<id>.toml`) ou **Exportar** na janela. A exportação é um arquivo TOML simples com as origens, as exclusões, o destino e o agendamento do perfil.

Para **importar** um perfil, use `i` na interface de terminal ou **Importar** na janela. O ARGVUS Backup lê e verifica o arquivo, e depois mostra uma prévia com o nome, as origens e o destino. Nada é salvo até você confirmar. Se já existir um perfil com o mesmo id, o importado recebe um id novo. A importação nunca traz uma senha: um arquivo com uma chave do tipo senha é recusado.

## Histórico

Cada backup e cada restauração é registrado, qualquer que seja o resultado. O histórico fica em `$XDG_STATE_HOME/argvus/backup/history/`, com um arquivo por perfil (`<perfil>.jsonl`). Execuções de teste não são registradas. Na página **Histórico**, escolha uma execução para ver o horário de início, a duração, o resultado, o número e o tamanho dos arquivos, o snapshot e os erros, se houver.

## Janela

A janela tem cinco páginas: **Visão geral**, **Perfis**, **Restaurar**, **Histórico** e **Configurações**. A visão geral mostra o perfil selecionado com o seu destino, o estado do repositório, o último backup, o próximo backup e o armazenamento usado. A linha **Tamanho estimado** da visão geral é medida em segundo plano e mostra o espaço livre no destino; antes do primeiro backup bem-sucedido, avisa se o tamanho não cabe. Durante a medição, mostra **Medindo…** ou o tamanho do último backup bem-sucedido. Um perfil sem destino também a mostra, para ajudar você a escolher um disco.

| Tecla | Ação |
|---|---|
| Alt + 1 a 5 | Ir para a página com esse número |
| Ctrl+R | Iniciar um backup do perfil selecionado |
| Ctrl+S | Salvar o perfil em edição |
| Esc | Voltar; na visão geral, fechar a janela |
| Ctrl+Q | Fechar a janela |

Fechar a janela enquanto uma operação longa roda pede confirmação antes e interrompe a operação antes de fechar.

## Interface de terminal

Inicie com `argvus-backup --tui`. Ela tem as mesmas cinco páginas; troque entre elas com Tab, Shift+Tab ou as teclas 1 a 5.

| Tecla | Ação |
|---|---|
| ↑ ↓, j k | Mover a seleção |
| Home, End, PgUp, PgDn | Ir para a primeira ou última linha, ou avançar dez linhas |
| Enter | Ativar a linha selecionada |
| Esc | Voltar |
| ? | Mostrar todas as teclas |
| q, Ctrl+C | Sair |
| r | Visão geral: iniciar um backup |
| s | Parar o backup em andamento (pede confirmação) |
| u | Perfis: usar o perfil selecionado na visão geral |
| n | Perfis: novo perfil |
| c | Perfis: duplicar o perfil selecionado |
| r | Perfis: renomear o perfil selecionado |
| d | Perfis: excluir um perfil salvo (pede confirmação); no editor, remover o item selecionado |
| e | Perfis: exportar o perfil selecionado |
| i | Perfis: importar um arquivo de perfil |
| Espaço | Restaurar: marcar ou desmarcar um item |
| r | Restaurar: restaurar os itens marcados, ou o selecionado |
| a | Restaurar: restaurar tudo o que está no snapshot |
| l | Restaurar: recarregar os snapshots |
| Backspace, Esquerda | Restaurar: subir uma pasta |
| Ctrl+S | Editor: salvar o perfil |

Enter em uma linha do Histórico mostra os detalhes daquela execução.

## Sobreposição rápida

`argvus-backup quick` abre uma pequena sobreposição, também disponível como a ação do desktop **Backup rápido**. Ela lista os perfis que têm um destino, com o estado de cada repositório. Escolha um com as setas e pressione Enter: o backup começa e o progresso aparece. Esc fecha a sobreposição; enquanto um backup roda, o primeiro Esc pergunta se ele deve ser interrompido, e um segundo Esc o interrompe. Fechar a sobreposição interrompe um backup que ela tenha iniciado. Com um compositor Wayland que suporte layer-shell, a sobreposição flutua sobre o desktop; caso contrário, é uma pequena janela comum.

## Escolher a interface

Sem opções, o `argvus-backup` escolhe a interface nesta ordem:

1. A opção `--gui` ou `--tui`.
2. Com o ARGVUS instalado, a escolha feita na Central de Controle ARGVUS: Aparência → Estilo de aplicativos → Interfaces de aplicativos → ARGVUS Backup (ou `argvus control-center appearance backup`).
3. Sem o ARGVUS, a configuração `interface` do `config.toml` (`gui` ou `tui`).
4. A janela, se houver tela disponível (`WAYLAND_DISPLAY` ou `DISPLAY`); caso contrário, a interface de terminal.

Com o ARGVUS instalado, a escolha é compartilhada com a Central de Controle, e a página **Configurações** informa isso. Com o ARGVUS no modo de janelas flutuantes, a janela abre no lugar da interface de terminal. Quando a interface de terminal é iniciada fora de um terminal, por exemplo pelo menu de aplicativos, o ARGVUS Backup abre uma janela de terminal para ela por meio de `argvus tui-terminal`; isso exige o pacote `argvus`.

### Uma janela

Cada interface abre apenas uma vez. Se a janela já estiver aberta, iniciá-la de novo (`argvus-backup` ou `argvus-backup --gui`) foca essa janela, e o Hyprland muda para a área de trabalho onde ela está. A interface de terminal funciona da mesma forma quando a janela de terminal dela já está aberta. Uma trava de início em `$XDG_RUNTIME_DIR` também impede que dois inícios rápidos abram duas janelas de terminal. Fora do Hyprland, o ARGVUS não consegue encontrar nem focar uma janela aberta: a janela então depende do GApplication, que traz a aberta para frente, e a trava só cobre o momento em que a janela de terminal inicia. Uma interface de terminal iniciada dentro de um terminal que você já tem sempre roda nele. A sobreposição rápida tem identidade própria e não é afetada.

## Configurações

Abra **Configurações** pela página dela na janela ou na interface de terminal. As configurações só são salvas no `config.toml` quando você as salva:

- **Interface**: a janela ou a interface de terminal, usada quando nenhuma opção é dada. Aparece como compartilhada com o ARGVUS quando é o ARGVUS que a controla.
- **Notificações**: se backups com falha, incompletos e atrasados enviam uma notificação do desktop.

A página também mostra as pastas dos perfis e do histórico.

## Onde estão os seus dados

```text
~/.config/argvus/backup/                 (ou $XDG_CONFIG_HOME/argvus/backup/)
├── config.toml                          configurações, gravadas somente quando você salva
└── presets/<id>.toml                    perfis salvos

~/.local/state/argvus/backup/            (ou $XDG_STATE_HOME/argvus/backup/)
└── history/<id>.jsonl                   histórico de execuções, um arquivo por perfil

~/.config/systemd/user/argvus-backup@<id>.timer.d/schedule.conf
                                         agendamento de um perfil, se ele estiver agendado
$XDG_RUNTIME_DIR/argvus-backup/          travas dos repositórios (sem XDG_RUNTIME_DIR, na pasta de estado)
$XDG_RUNTIME_DIR/argvus-backup-tui.lock  trava de início da janela de terminal (sem XDG_RUNTIME_DIR, em /tmp)
```

O repositório em si fica onde você o escolheu: uma pasta, um disco externo ou um servidor. Os seus backups são guardados ali, e não nessas pastas.

## Referência da linha de comando

| Comando | Finalidade |
|---|---|
| `argvus-backup` | Abre a interface escolhida por opção ou configuração |
| `argvus-backup --gui`, `--tui` | Abre a janela ou a interface de terminal |
| `argvus-backup quick` | Abre a sobreposição rápida |
| `argvus-backup presets [--json]` | Lista os perfis: id, nome, destino e agendamento |
| `argvus-backup run PERFIL [--dry-run]` | Faz o backup de um perfil agora; `--dry-run` não guarda nada |
| `argvus-backup snapshots PERFIL [--json]` | Lista os snapshots de um perfil, do mais recente para o mais antigo |
| `argvus-backup restore SNAPSHOT --target PASTA [--preset PERFIL] [--include CAMINHO]... [--yes]` | Restaura um snapshot, ou parte dele, em uma pasta |
| `argvus-backup status [--json] [--notify]` | Mostra o último backup de cada perfil; `--notify` envia uma notificação para cada backup atrasado; `--json` acrescenta a cada perfil o campo `estimated_bytes`, o tamanho lido pelo último backup bem-sucedido, ou `null` |

`PERFIL` é o id do perfil ou o nome dele. `SNAPSHOT` é um id, um id curto ou `latest`. `--json` imprime as mesmas informações em JSON, para scripts.

O `argvus backup` executa o mesmo comando com os mesmos argumentos quando o pacote `argvus` está instalado. Sem o pacote `argvus-backup`, ele para e mostra `sudo pacman -S argvus-backup`.

## Pacotes

O pacote `argvus-backup` instala:

- o programa como `/usr/lib/argvus/commands/backup`, com o link `/usr/bin/argvus-backup`;
- a entrada do desktop `org.argvus.Backup.desktop`, com as ações **Abrir no terminal** e **Backup rápido**, e os seus ícones;
- as unidades de usuário do systemd `argvus-backup@.service`, `argvus-backup@.timer`, `argvus-backup-check.service` e `argvus-backup-check.timer`;
- os catálogos de idioma em `/usr/share/argvus/i18n/`, em 18 idiomas.

Ele depende de `restic`, `dbus`, `gtk4`, `gtk4-layer-shell`, `glib2` e `hicolor-icon-theme`. Opcionais: `argvus` (o comando `argvus backup`, o tema e o idioma do ARGVUS, e a janela de terminal da interface de terminal), `openssh` (destinos SFTP) e `gnome-keyring` ou `kwallet` (um provedor do Secret Service que guarda as senhas dos repositórios). Instalar o pacote nunca escreve na sua pasta pessoal.

## Solução de problemas

- **"Disk not connected"**: conecte o disco externo que contém o repositório e tente de novo. O ARGVUS Backup nunca grava em outro disco no lugar dele.
- **"Not set up"**: a senha do repositório não está no chaveiro. Conecte-se ao repositório existente, ou crie um novo.
- **Uma execução é recusada porque o repositório está ocupado**: outro backup, restauração ou execução de retenção está usando o repositório. Aguarde o término.
- **SFTP falha imediatamente**: verifique se a chave SSH está carregada no `ssh-agent`, e conecte-se uma vez com `ssh usuario@servidor` para aceitar a chave do host do servidor.
- **Sem notificações**: confira a configuração **Notificações**, e se um serviço de notificações está rodando na sua sessão.
- **"O destino é uma das pastas a copiar, ou contém uma delas"**: escolha uma pasta fora delas. O perfil não pode ser salvo, e nenhum repositório é criado ou copiado, até que você faça isso.
