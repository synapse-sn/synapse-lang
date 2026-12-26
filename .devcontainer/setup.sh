#!/usr/bin/env bash
set -euo pipefail

echo "[devcontainer] Synapse Lang (snc) Linux 정적 바이너리 설치 및 SHA-256 검증 중..."
curl -fsSL https://synapse.minseok.online/install.sh | sh

BIN_DIR="${HOME}/.synapse/bin"
export PATH="${BIN_DIR}:${PATH}"

if ! grep -q '\.synapse/bin' "${HOME}/.bashrc" 2>/dev/null; then
  echo 'export PATH="$HOME/.synapse/bin:$PATH"' >> "${HOME}/.bashrc"
fi

echo "[devcontainer] 설치 확인:"
snc --version
echo "[devcontainer] 준비 완료! 예: snc eval '21 * 2' 또는 snc run tests/vm_prod_interpreter_test.sn --vm"
