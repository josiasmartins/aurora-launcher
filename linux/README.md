# Aurora no Linux (em desenvolvimento, branch feature/linux)

    docker build -t aurora-linux-dev linux
    docker run --rm -v "${PWD}:/src" -v aurora-linux-target:/target aurora-linux-dev cargo build --release
    docker run --rm -v "${PWD}:/src" -v aurora-linux-target:/target aurora-linux-dev sh linux/test.sh

Scripts: `screenshot.sh` (abre a Aurora), `game.sh` (abre um jogo no mGBA), `store-test.sh` e `wine-test.sh`
(instalam os emuladores de verdade pela loja; baixam centenas de MB).

## Pronto
- Biblioteca, capas, navegação.
- Menu no jogo por cima do emulador e tela cheia (X11/XWayland).
- Som, abertura e música dos jogos (ALSA).
- Loja: versão Linux oficial de 15 emuladores; Dolphin, bsnes e Project64 pelo Wine, que a Aurora baixa sozinha.

## Falta
- Configuração automática de cada emulador (sem janelas de boas-vindas, controle, teclado, saves, nuvem).
- Ícones das Configurações, medidor de FPS, nuvem.
- Pacote de instalação e atualização automática.

## Não confirmado
- Controle físico e jogos de verdade num Linux real.
- KytyPS5, shadPS4 e Azahar exigem GLIBC 2.38 (Ubuntu 24.04 ou mais novo); o container de teste é mais antigo.
- Requisitos do sistema: `bsdtar` e um gerenciador de janelas X11/XWayland.

## Estado dos testes

A suíte do Linux tem falhas: todo arquivo terminado em `.exe`, inclusive o emulador de mentira dos testes, é
aberto pelo Wine. No Windows os 348 testes passam.
