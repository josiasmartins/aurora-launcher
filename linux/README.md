# Aurora no Linux (primeira versão, em desenvolvimento)

    docker build -t aurora-linux-dev linux
    docker run --rm -v "${PWD}:/src" -v aurora-linux-target:/target aurora-linux-dev cargo build --release
    docker run --rm -v "${PWD}:/src" -v aurora-linux-target:/target aurora-linux-dev xvfb-run -a cargo test --release

`linux/screenshot.sh` abre a Aurora numa tela virtual; `linux/game.sh` abre um jogo no mGBA por ela.

Funciona: biblioteca, capas, navegação, achar o emulador instalado (mGBA testado) e abrir o jogo.
Precisa do `bsdtar` para jogos em .zip.

Ainda não existe no Linux: menu por cima do jogo, esconder janelas do emulador, som, loja de emuladores,
atualização automática, medidor de FPS e ícones das Configurações. Nintendo 64 (Project64) e Xbox 360 (Xenia)
são só do Windows. O controle físico ainda não foi testado.
