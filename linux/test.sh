#!/bin/sh
# Suíte completa numa tela virtual com gerenciador de janelas (o menu em jogo precisa de um).
exec xvfb-run -a -s "-screen 0 1920x1080x24" sh -c 'openbox >/dev/null 2>&1 & sleep 1; exec cargo test --release --no-fail-fast "$@"' sh "$@"
