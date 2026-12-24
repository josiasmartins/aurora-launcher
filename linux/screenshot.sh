#!/bin/sh
# Abre a Aurora numa tela virtual, com uma biblioteca de exemplo, e salva uma foto em linux/shot.png.
set -e
data=$(mktemp -d); roms=$(mktemp -d)
mkdir -p "$roms/GBA" "$roms/SNES"
: > "$roms/GBA/Metroid Fusion (USA).gba"
: > "$roms/GBA/Golden Sun (USA).gba"
: > "$roms/SNES/Super Metroid (USA).sfc"
printf 'first_run_done = true\naccount_asked = true\nfull_tour_done = true\nrom_dirs = ["%s"]\n' "$roms" > "$data/config.toml"
xvfb-run -a -s "-screen 0 1600x900x24" sh -c "
  AURORA_DATA=$data AURORA_LOG=1 AURORA_MUTE=1 /target/release/aurora & pid=\$!
  sleep ${1:-12}
  import -window root /src/linux/shot.png
  kill \$pid
"
cat "$data/debug.log" 2>/dev/null | head -20; cat "$data/crash.log" 2>/dev/null | head -20
