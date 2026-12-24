#!/bin/sh
# Abre um jogo de verdade no mGBA pela Aurora e salva uma foto em linux/game.png.
# A "ROM" é um programa de GBA de 7 instruções, escrito para este teste: só pinta a tela de verde.
set -e
data=$(mktemp -d); roms=$(mktemp -d); mkdir -p "$roms/GBA"
rom="$roms/GBA/Teste Verde.gba"
head -c 512 /dev/zero > "$rom"
put() { printf "$2" | dd of="$rom" bs=1 seek=$1 conv=notrunc status=none; }
put 0 '\056\000\000\352'
put 178 '\226'
put 189 '\363'
put 192 '\005\004\240\343\076\036\240\343\260\020\300\341\004\004\240\343\000\020\240\343\260\020\300\341\376\377\377\352'
printf 'first_run_done = true\naccount_asked = true\nfull_tour_done = true\nrom_dirs = ["%s"]\n' "$roms" > "$data/config.toml"
xvfb-run -a -s "-screen 0 1600x900x24" sh -c "
  openbox & sleep 2
  AURORA_DATA=$data AURORA_LOG=1 AURORA_MUTE=1 AURORA_SCRIPT=wait,wait,accept /target/release/aurora & pid=\$!
  sleep 25
  import -window root /src/linux/game.png
  echo 'processos:'; ps -eo args | grep -i [m]gba
  kill \$pid; pkill -i mgba || true
"
grep -E "launch|exited|screen" "$data/debug.log"; cat "$data/crash.log" 2>/dev/null | head
