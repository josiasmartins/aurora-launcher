# Aurora

Launcher de jogos estilo console, escrito em Rust (egui + gilrs). Você só clica em **JOGAR**.

## Recursos
- Interface em carrossel de capas, navegável 100% por controle (Xbox/PlayStation via XInput) ou teclado.
- Capas baixadas automaticamente (libretro-thumbnails) com casamento aproximado de nomes e cache em disco.
  Jogos de PS3/PS4 em pasta usam o `ICON0.PNG`/`icon0.png` do próprio jogo e o título do `PARAM.SFO`.
- Detecta sozinho: Nintendo Switch (Ryujinx, Eden, Yuzu, Suyu, Citron, Sudachi), PPSSPP, RPCS3, PCSX2,
  Xenia (Xbox 360), shadPS4. Também Dolphin, DuckStation, Azahar, melonDS, mGBA, Flycast e RetroArch.
- Identifica ISOs (PSP/PS2/PS3/Xbox 360/GC/Wii) pelo conteúdo, mesmo na mesma pasta.
- Favoritos, "jogados recentemente" e tempo de jogo.

## Controles
| Controle | Teclado | Ação |
|---|---|---|
| D-pad / analógico | Setas | Navegar |
| A | Enter | Jogar |
| B | Esc | Voltar |
| Y | F2 | Favoritar |
| X | F4 | Opções do jogo (gráficos, sistema, capa, ocultar) |
| Select | F5 | Busca com teclado virtual |
| LB / RB | Shift+Tab / Tab | Trocar de sistema |
| LT / RT | PageUp / PageDown | Pular 8 jogos |
| Start | F1 | Configurações |
| — | F11 | Tela cheia |
| — | digitar | Buscar |

## Compilar
```
cargo build --release
```
Se o caminho do projeto for longo, defina `CARGO_TARGET_DIR` para uma pasta curta (limite de 260 caracteres do linker).

Dados (config, biblioteca, capas) ficam em `%LOCALAPPDATA%\aurora\Aurora\data`.

## Testes

Os testes de ponta a ponta (`tests/` (um arquivo por área, com o apoio em `tests/common/mod.rs`)) abrem o `Aurora.exe` real com dados isolados e apertam os botões por um roteiro (`AURORA_SCRIPT`, ex.: `settings,to:FPS,accept,back`; `to:texto` desce até a linha da Configuração). Conferem o que o programa registra (`AURORA_LOG`), grava (`config.toml`, `library.json`) ou faz. Cobrem: abrir, navegar entre jogos e consoles, favoritos (e depois de reabrir), configurações, busca, opções do jogo, sair, primeira abertura, abrir um jogo (emulador de mentira `fakeemu`), tempo de jogo, e o ciclo do save (sobe para a nuvem sozinho e volta num PC novo). Rodam em ~7 s. A instância de teste nunca toca no OneDrive de verdade.

O Aurora tem uma suíte de testes automáticos para que nada que já funciona quebre sem aviso:

```powershell
cargo test --release
```

O que ela cobre:

- **Controle**: cada botão do controle (gilrs e XInput) faz a ação certa no menu, zona morta do analógico, repetição ao segurar e o ajuste do controle no RPCS3.
- **Som**: abertura e efeitos são WAVs válidos para o Windows, audíveis, sem estourar e com a duração certa.
- **Emuladores**: a tabela de consoles e emuladores é coerente; a linha de comando de cada emulador passa o jogo e não abre janelas (Dolphin, RPCS3, PCSX2, DuckStation).
- **Biblioteca**: a varredura acha jogos de todos os consoles (arquivo e pasta), ignora atualizações, DLC e pastas de sistema, e mantém favoritos e escolhas ao revarrer.
- **Configuração, resoluções, atualizações, saves na nuvem, extração de arquivos, firmware e Vita**.
- **Instalador**: versão igual à do programa, acentos (UTF-8 com BOM) e a mensagem de antivírus.
- **Execução real**: abre o `Aurora.exe` com dados isolados e confere que ele não cai, monta a biblioteca e aguenta arquivos corrompidos.

A cada `git push` o GitHub roda tudo de novo (aba *Actions*) e avisa por e-mail se algo falhar. Na CI, os testes que abrem a janela são pulados (`AURORA_SKIP_GUI_TESTS=1`); no seu computador eles rodam.

## O Windows disse que é vírus?

O Windows Defender pode marcar o `Aurora.exe` com um nome como `Trojan:Win32/Bearfoos.A!ml` e removê-lo. O sufixo `!ml` indica uma suspeita **automática** (aprendizado de máquina) sobre programas novos e sem assinatura digital, e esse tipo de alerta erra com frequência. O Aurora é um projeto de código aberto, e o que ele faz está todo neste repositório: abrir emuladores, baixar emuladores e firmware dos sites oficiais, copiar saves para a pasta do OneDrive e mostrar o painel de desempenho. Nenhuma parte envia dados seus para servidores do projeto.

Você não precisa acreditar em mim. Confira:

1. **Código:** leia o código em `src/` ou compile você mesmo (seção "Compilar"). O programa que você compilar é equivalente ao do release.
2. **Arquivo:** na página do release, o GitHub mostra o SHA-256 de cada arquivo. Compare com o do arquivo baixado:
   ```powershell
   Get-FileHash .\Aurora-Setup.exe -Algorithm SHA256
   ```
3. **Outros antivírus:** envie o arquivo em https://www.virustotal.com e veja o que cada um diz.

**Se o Defender apagou o programa e você decidiu confiar nele:**
1. Abra **Segurança do Windows → Proteção contra vírus e ameaças → Histórico de proteção**, ache o item do Aurora e escolha **Restaurar** (ou **Permitir**).
2. Para não acontecer de novo, em **Gerenciar configurações → Exclusões → Adicionar uma exclusão → Pasta**, escolha `%LOCALAPPDATA%\Programs\Aurora`.

Isso muda uma proteção do seu Windows, então a decisão é sua.

**Ajude a corrigir o alerta:** envie o arquivo como falso positivo em https://www.microsoft.com/wdsi/filesubmission (escolha "Software developer"). Quando a Microsoft liberar, o aviso some para todos. O Aurora ainda não tem assinatura digital, porque o certificado é pago.

## Menu em jogo
Durante o jogo, segure **Select + Start** (ou o botão Guide) no controle, ou **Ctrl+Alt+Q** no teclado.
O Aurora vem para a frente com: voltar ao jogo, fechar o jogo e voltar, backup dos saves.

## Gráficos
Em Configurações define-se o perfil global (resolução, renderizador, VSync). Em cada jogo (X) dá para usar um perfil próprio.
O Aurora grava o perfil na configuração do emulador antes de abrir o jogo (com cópia `.aurora.bak`) e restaura os valores originais
quando o perfil volta a "Padrão". Suportados: PCSX2, RPCS3, PPSSPP, Xenia, Ryujinx e Eden/Yuzu (renderizador e VSync).

## Saves na nuvem (OneDrive, automático)

O Aurora usa a pasta do **OneDrive** que já vem no Windows: sem login, sem conta extra e sem configuração.
Tudo é automático: ao abrir, ele baixa da nuvem o que estiver mais novo e envia o que só existe no PC;
antes de cada jogo traz os saves mais novos e, ao fechar, envia os novos.

Organização: `OneDrive\Aurora\Saves\<Console>\<Jogo>\` (com um `aurora.json` por jogo). Cartões de memória que não separam por jogo
(PS2) ficam em `_Compartilhado` do console. Save states não vão para a nuvem. Só copia arquivos mais novos e nunca apaga nada.

No menu de um jogo (X) dá para desligar a sincronização daquele jogo ou enviar/baixar na hora. Em Configurações:
"Baixar da nuvem os saves de todos os jogos" (útil num PC novo) e "Pasta da nuvem" para escolher outra pasta.

## Abertura

Ao abrir, o Aurora mostra uma animação com a logo e toca o som de abertura (qualquer botão de ação pula). Para desativar: variável `AURORA_NOSPLASH`; para silenciar todos os sons: `AURORA_MUTE`.

## Loja de emuladores

Em **Configurações → Loja de emuladores** o Aurora lista os emuladores compatíveis (Eden, Dolphin, RPCS3, PCSX2, DuckStation, PPSSPP, shadPS4, Xenia Canary, Azahar, melonDS, mGBA e Flycast), cada um com seu ícone. Com **A** ele baixa a versão mais recente do repositório oficial (o Dolphin, do site oficial dele), confere o hash SHA-256 (quando o projeto publica), extrai em `%LOCALAPPDATA%\aurora\Aurora\data\emulators` e já configura o caminho. Emuladores que você já tem instalados não são tocados. Atualizar sobrescreve só os arquivos do emulador, sem apagar dados.

O Eden (Switch) é baixado do site do próprio projeto (git.eden-emu.dev). Não incluído: RetroArch (precisa de núcleos).

## Desempenho

Parado, o Aurora redesenha só 4 vezes por segundo e acorda sozinho quando o controle se mexe: cerca de 0,2% de CPU e 100 MB de memória.

## Usuário e perfis

Na primeira abertura o Aurora pede o nome do seu usuário e configura sozinho, em segundo plano e sem janelas, os emuladores que precisam de conta (perfil no Xenia; nome no RPCS3 e no PPSSPP). Em **Configurações**, cada controle ligado (jogador 1 a 4) escolhe seu perfil: ◄► troca e **A** cria outro. No Xenia o aviso inicial é marcado como visto. Use apenas jogos que você possui.

## Jogos compactados

Um `.zip` ou `.7z` dentro da pasta de um console (ex.: `D:\PS1`) é descompactado sozinho, numa pasta ao lado; o original é mantido. Arquivos com senha ou que tragam programas são ignorados.

## PS1

O Aurora abre o DuckStation já configurado, sem assistente e com o controle mapeado. Se houver a BIOS do seu console na pasta `PS1` (ex.: `scph5501.bin`), ela é usada; se não houver, o Aurora baixa a [OpenBIOS](https://github.com/grumpycoders/pcsx-redux/tree/main/src/mips/openbios), livre e gratuita, com compatibilidade menor que a original.

## PS3

Se o RPCS3 ainda não tiver firmware, o Aurora baixa o pacote oficial do servidor da Sony e o instala sem mostrar janelas.

## Gráficos e desempenho

Em **Configurações** (ou nas opções de cada jogo) escolha o padrão do emulador, a resolução nativa do console, 720p, 1080p, 2K ou 4K. Cada emulador tem degraus próprios, então o valor aplicado é o mais próximo; no Xbox 360, 2K usa o mesmo de 1080p. shadPS4, mGBA e RetroArch não têm esse ajuste pelo Aurora.

**Mostrar FPS, CPU, GPU e memória no jogo** coloca um painel no canto da tela. O FPS é o de quadros entregues à tela (limitado à taxa do monitor).

## PS Vita

Com o Vita3K (na Loja de emuladores), o Aurora lista os jogos que você extraiu do seu console: `.vpk`, `.zip` (dentro de uma pasta `PSVITA`) ou a pasta do jogo. O firmware oficial é baixado da Sony na primeira vez. Pacotes `.pkg` da loja são criptografados e não são compatíveis.

## Capas

Baixadas sozinhas e mostradas inteiras, no formato da caixa de cada console (o Switch ainda não tem fonte automática). No PS3 é usada a capa da caixa (base pública [GameTDB](https://www.gametdb.com)), achada pelo código gravado no jogo; o ícone interno só aparece enquanto ela não for baixada.

## Como um console

Enquanto você usa o controle em tela cheia, o ponteiro do mouse fica escondido no canto da tela. Se o Xenia abrir em janela com "Jogos em tela cheia" ligado, o Aurora muda para tela cheia. Para sair do jogo: **Select + Start**.

## Avisos de atualização

Ao abrir, o Aurora verifica se saiu versão estável nova do próprio Aurora ou de um emulador instalado. O aviso aparece no topo da tela e em Configurações. Emuladores instalados pela Loja são atualizados com **A**. RPCS3, Xenia e DuckStation publicam compilações contínuas e não geram aviso.
