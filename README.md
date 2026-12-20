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


## Google Drive (saves na nuvem)

O Aurora entra direto na sua conta Google (Configurações → **Conta Google (Drive)** → A, ou ligue
"Salvar na nuvem" no menu de um jogo). O navegador abre, você escolhe a conta e pronto.
Os saves ficam organizados em `Aurora/Saves/<Console>/<Jogo>/` no seu Drive, com um `aurora.json` por jogo.
O Aurora só enxerga o que ele mesmo criou (escopo `drive.file`).

### Configuração única do desenvolvedor (não é por usuário)

O Google exige um "cliente OAuth" para qualquer app que faça login. Crie um uma vez (grátis, ~5 min):

1. https://console.cloud.google.com → novo projeto → **APIs e serviços** → ativar **Google Drive API**.
2. **Tela de consentimento OAuth** → Externo → preencha nome (Aurora) e e-mail. Em "Usuários de teste" adicione os e-mails que vão usar
   (ou clique em *Publicar app* para liberar a qualquer conta).
3. **Credenciais** → *Criar credenciais* → **ID do cliente OAuth** → tipo **App para computador**.
4. Baixe o JSON e salve como `google_client.json` ao lado do `Aurora.exe`
   (ou em `%LOCALAPPDATA%\aurora\Aurora\data\`).
   Alternativa: compilar com as variáveis `AURORA_GOOGLE_CLIENT_ID` e `AURORA_GOOGLE_CLIENT_SECRET` definidas.

Depois disso, qualquer pessoa só precisa clicar em entrar. Não suba o `google_client.json` para um repositório público
se não quiser que outros usem a sua cota (o segredo de apps de computador não é confidencial, mas é seu).
