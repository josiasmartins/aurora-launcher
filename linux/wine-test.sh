#!/bin/sh
# Pela loja: baixa o Wine e os emuladores que só existem para Windows, e abre cada um numa tela virtual.
for id in bsnes dolphin project64; do
  out=$(AURORA_TEST_PKG=$id cargo test --release --bin aurora real_linux_install -- --ignored --nocapture 2>&1)
  exe=$(echo "$out" | sed -n "s/^.*$id: .* -> //p")
  if [ -z "$exe" ]; then
    echo "$id FALHOU: $(echo "$out" | grep -A3 panicked | tail -3 | tr '\n' ' ')"
    continue
  fi
  export WINEPREFIX=/tmp/aurora-store-linux/wine/prefix WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml="
  wine=$(ls -d /tmp/aurora-store-linux/wine/wine-*/bin/wine)
  cd "$(dirname "$exe")"
  xvfb-run -a -s "-screen 0 1600x900x24" sh -c "openbox >/dev/null 2>&1 & '$wine' '$exe' >/tmp/run.log 2>&1 & sleep 60
    echo \"$id instalado | processo: \$(ps -eo comm,args | grep -i \"$(basename "$exe")\" | grep -v grep | wc -l)\"
    import -window root /src/linux/wine-$id.png"
  grep -iE "err:|cannot|missing|not found" /tmp/run.log | head -3 | cut -c1-160
  "$(dirname "$wine")/wineserver" -k
  cd /src
done
