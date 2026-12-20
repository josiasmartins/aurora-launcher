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

## Menu em jogo
Durante o jogo, segure **Select + Start** (ou o botão Guide) no controle, ou **Ctrl+Alt+Q** no teclado.
O Aurora vem para a frente com: voltar ao jogo, fechar o jogo e voltar, backup dos saves.

## Gráficos
Em Configurações define-se o perfil global (resolução, renderizador, VSync). Em cada jogo (X) dá para usar um perfil próprio.
O Aurora grava o perfil na configuração do emulador antes de abrir o jogo (com cópia `.aurora.bak`) e restaura os valores originais
quando o perfil volta a "Padrão". Suportados: PCSX2, RPCS3, PPSSPP, Xenia, Ryujinx e Eden/Yuzu (renderizador e VSync).

## Saves na nuvem
Aponte para a pasta do **Google Drive para computador** (detectada sozinha). O Aurora copia os saves dos emuladores para
`Aurora\Saves` ali dentro (só arquivos mais novos, nunca apaga) antes e depois de cada jogo.


## Saves na nuvem

No menu de um jogo (X), ligue **Salvar na nuvem**. O Aurora usa a pasta sincronizada que já existe no seu PC:
**OneDrive** (vem com o Windows, sem login extra) ou **Google Drive para computador**. Não precisa de conta nem de credenciais no Aurora.

Os saves ficam em `<pasta da nuvem>\Aurora\Saves\<Console>\<Jogo>\` com um `aurora.json` por jogo.
Antes de abrir o jogo o Aurora traz os saves mais novos; ao fechar, envia. Em Configurações há "Baixar da nuvem os saves de todos os jogos"
para restaurar tudo num PC novo, e "Pasta da nuvem" para trocar a pasta.
