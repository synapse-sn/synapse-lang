#!/usr/bin/env bash
set -euo pipefail

# 공급망 무결성(SLSA): 원격 셸 파이프(curl | sh) 및 플로팅 latest 태그 금지
# -> 명시적 릴리즈 버전 태그 고정 + SHA256SUMS 정확 매칭 검증 (+ 기본 버전 핀닝 해시 이중 검증)
DEFAULT_SNC_VERSION="v5.3.1"
DEFAULT_SNC_LINUX_SHA256="813772139dce6823d2581255add3d0d4f7eaf592cdf5c9a9cef23bd24355943e"

SNC_VERSION="${SNC_VERSION:-${DEFAULT_SNC_VERSION}}"
if [[ ! "${SNC_VERSION}" =~ ^v[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]]; then
  echo "[devcontainer] 오류: 유효하지 않은 SNC_VERSION 태그 형식입니다: ${SNC_VERSION}" >&2
  exit 1
fi

RELEASE_BASE="https://github.com/synapse-sn/synapse-lang/releases/download/${SNC_VERSION}"
BIN_DIR="${HOME}/.synapse/bin"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

mkdir -p "${BIN_DIR}"

echo "[devcontainer] Synapse Lang (snc ${SNC_VERSION}) Linux 정적 바이너리 다운로드 및 SHA-256 검증 중..."
curl -fsSL --proto '=https' --tlsv1.2 "${RELEASE_BASE}/snc-linux-x86_64" -o "${TMP_DIR}/snc-linux-x86_64"
curl -fsSL --proto '=https' --tlsv1.2 "${RELEASE_BASE}/SHA256SUMS.txt" -o "${TMP_DIR}/SHA256SUMS.txt"

(
  cd "${TMP_DIR}"
  tr -d '\r' < SHA256SUMS.txt > SHA256SUMS.norm.txt
  if ! grep -E '^[0-9a-fA-F]{64}  snc-linux-x86_64$' SHA256SUMS.norm.txt > expected.sha256; then
    echo "[devcontainer] 오류: SHA256SUMS.txt에서 '  snc-linux-x86_64' 정확 항목을 찾지 못했습니다." >&2
    exit 1
  fi
  if [ "$(wc -l < expected.sha256)" -ne 1 ]; then
    echo "[devcontainer] 오류: SHA256SUMS.txt에 snc-linux-x86_64 항목이 중복되었거나 비정상입니다." >&2
    exit 1
  fi
  sha256sum -c expected.sha256

  # 기본 핀닝 버전 사용 시 동일 출처 SHA256SUMS.txt 변조를 방어하는 고정 해시 이중 검증
  if [ "${SNC_VERSION}" = "${DEFAULT_SNC_VERSION}" ]; then
    echo "${DEFAULT_SNC_LINUX_SHA256}  snc-linux-x86_64" | sha256sum -c -
  fi
)

install -m 0755 "${TMP_DIR}/snc-linux-x86_64" "${BIN_DIR}/snc"
export PATH="${BIN_DIR}:${PATH}"

if ! grep -q '\.synapse/bin' "${HOME}/.bashrc" 2>/dev/null; then
  echo 'export PATH="$HOME/.synapse/bin:$PATH"' >> "${HOME}/.bashrc"
fi

echo "[devcontainer] 설치 확인:"
snc --version
echo "[devcontainer] 준비 완료! 예: snc eval '21 * 2' 또는 snc run tests/vm_prod_interpreter_test.sn --vm"
