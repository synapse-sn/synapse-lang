#!/usr/bin/env sh
# Synapse Lang (snc) POSIX 1줄 설치 스크립트 (Linux / macOS)
# 사용법: curl -fsSL https://raw.githubusercontent.com/synapse-sn/synapse-lang/main/scripts/install.sh | sh

set -eu

REPO="${SYNAPSE_REPO:-synapse-sn/synapse-lang}"
VERSION="${SYNAPSE_VERSION:-latest}"
INSTALL_DIR="${SYNAPSE_INSTALL_DIR:-$HOME/.synapse}"
BIN_DIR="$INSTALL_DIR/bin"

OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"

case "$ARCH" in
  x86_64|amd64) ARCH="x86_64" ;;
  arm64|aarch64) ARCH="aarch64" ;;
  *)
    echo "[synapse] 지원하지 않는 CPU 아키텍처입니다: $ARCH" >&2
    exit 1
    ;;
esac

case "$OS" in
  linux)  ASSET="snc-linux-${ARCH}" ;;
  darwin) ASSET="snc-darwin-${ARCH}" ;;
  *)
    echo "[synapse] Windows에서는 PowerShell 1줄 설치를 사용하세요:" >&2
    echo "  irm https://raw.githubusercontent.com/${REPO}/main/scripts/install.ps1 | iex" >&2
    exit 1
    ;;
esac

if [ "$VERSION" = "latest" ]; then
  URL="https://github.com/${REPO}/releases/latest/download/${ASSET}"
else
  case "$VERSION" in
    v*) TAG="$VERSION" ;;
    *)  TAG="v$VERSION" ;;
  esac
  URL="https://github.com/${REPO}/releases/download/${TAG}/${ASSET}"
fi

mkdir -p "$BIN_DIR"
TMP_BIN="${BIN_DIR}/snc.tmp"

echo "[synapse] 다운로드 시도: ${URL}"
if ! curl -fsSL "$URL" -o "$TMP_BIN" 2>/dev/null; then
  rm -f "$TMP_BIN"
  echo "[synapse] 현재 릴리즈에 ${ASSET} 프리빌드 바이너리가 아직 첨부되어 있지 않습니다." >&2
  echo "[synapse] Windows 호스트의 snc.exe로 직접 크로스 컴파일할 수 있습니다:" >&2
  echo "  snc build selfhost/snc_self.sn --target elf64 -o snc-linux-x86_64" >&2
  echo "  snc build selfhost/snc_self.sn --target arm64-linux -o snc-linux-aarch64" >&2
  echo "  snc build selfhost/snc_self.sn --target arm64-macos -o snc-darwin-aarch64" >&2
  exit 1
fi

chmod +x "$TMP_BIN"
mv -f "$TMP_BIN" "${BIN_DIR}/snc"

echo "[synapse] 설치 완료: ${BIN_DIR}/snc"
echo "[synapse] 셸 프로파일(~/.bashrc, ~/.zshrc)에 아래 줄을 추가하세요:"
echo "  export PATH=\"${BIN_DIR}:\$PATH\""
