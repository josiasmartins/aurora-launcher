# Ambiente para compilar e testar a Aurora no Linux (inclui uma tela virtual para abrir o programa).
#   docker build -t aurora-linux-dev linux
#   docker run --rm -v "${PWD}:/src" -v aurora-linux-target:/target aurora-linux-dev cargo test --release
FROM rust:1-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends \
        pkg-config libasound2-dev libudev-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev \
        libgl1-mesa-dev libxkbcommon-dev libxkbcommon-x11-0 libwayland-dev libegl1 libgl1-mesa-dri \
        xvfb xauth xdotool x11-utils imagemagick p7zip-full libarchive-tools mgba-qt mgba-sdl openbox \
    && rustup component add rustfmt clippy \
    && rm -rf /var/lib/apt/lists/*
ENV CARGO_TARGET_DIR=/target
WORKDIR /src
