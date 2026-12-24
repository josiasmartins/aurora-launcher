#!/bin/sh
# Instala de verdade, pela loja, cada emulador que tem versão Linux e confere se o programa carrega.
for id in kytyps5 eden rpcs3 pcsx2 duckstation ppsspp vita3k shadps4 xenia azahar melonds mgba mesen blastem flycast; do
  out=$(AURORA_TEST_PKG=$id cargo test --release --bin aurora real_linux_install -- --ignored --nocapture 2>&1)
  exe=$(echo "$out" | sed -n "s/^.*$id: .* -> //p")
  if [ -z "$exe" ]; then
    echo "$id FALHOU: $(echo "$out" | grep -A3 panicked | tail -2 | tr '\n' ' ')"
    continue
  fi
  # abre numa tela virtual: continuar vivo depois de 8 s é sinal de que carregou
  dir=$(dirname "$exe")
  log=$(cd "$dir" && APPIMAGE_EXTRACT_AND_RUN=1 xvfb-run -a sh -c "timeout -k 2 8 '$exe' >/tmp/run.log 2>&1; echo \$?"; )
  echo "$id instalado | saida=$log | $(grep -iE "error|not found|cannot|GLIBC" /tmp/run.log | head -1 | cut -c1-150)"
  rm -rf /tmp/aurora-store-linux
done
