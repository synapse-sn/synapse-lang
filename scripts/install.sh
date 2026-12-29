#!/usr/bin/env sh
# Synapse Lang (snc) POSIX 1줄 설치 스크립트 (Linux / macOS)
# 사용법: curl -fsSL https://synapse.minseok.online/install.sh | sh

set -eu

REPO="${SYNAPSE_REPO:-synapse-sn/synapse-lang}"
VERSION="${SYNAPSE_VERSION:-latest}"
INSTALL_DIR="${SYNAPSE_INSTALL_DIR:-$HOME/.synapse}"
SKIP_CHECKSUM="${SYNAPSE_SKIP_CHECKSUM:-0}"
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
    echo "  irm https://synapse.minseok.online/install.ps1 | iex" >&2
    exit 1
    ;;
esac

if [ "$VERSION" = "latest" ]; then
  # latest 태그를 먼저 단일 버전 태그로 고정해 바이너리·SHA256SUMS.txt 간 릴리즈 교체 경합(TOCTOU) 방지
  RESOLVED_URL="$(curl -fsSLI --proto '=https' --tlsv1.2 -o /dev/null -w '%{url_effective}' "https://github.com/${REPO}/releases/latest" 2>/dev/null || true)"
  TAG="${RESOLVED_URL##*/}"
  case "$TAG" in
    v[0-9]*) BASE_URL="https://github.com/${REPO}/releases/download/${TAG}" ;;
    *) BASE_URL="https://github.com/${REPO}/releases/latest/download" ;;
  esac
else
  case "$VERSION" in
    v*) TAG="$VERSION" ;;
    *)  TAG="v$VERSION" ;;
  esac
  BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
fi

URL="${BASE_URL}/${ASSET}"
SUMS_URL="${BASE_URL}/SHA256SUMS.txt"

mkdir -p "$BIN_DIR"
TMP_BIN="${BIN_DIR}/snc.tmp"
TMP_SUMS="${BIN_DIR}/SHA256SUMS.tmp"

cleanup() {
  rm -f "$TMP_BIN" "$TMP_SUMS"
}
trap cleanup EXIT

echo "[synapse] 다운로드 중: ${URL}"
if ! curl -fsSL --proto '=https' --tlsv1.2 "$URL" -o "$TMP_BIN" 2>/dev/null; then
  echo "[synapse] 현재 릴리즈에 ${ASSET} 프리빌드 바이너리가 첨부되어 있지 않습니다." >&2
  echo "[synapse] 공식 설치 가이드: https://sn.minseok.online/install" >&2
  exit 1
fi

if [ "$SKIP_CHECKSUM" != "1" ]; then
  if ! curl -fsSL --proto '=https' --tlsv1.2 "$SUMS_URL" -o "$TMP_SUMS" 2>/dev/null; then
    echo "[synapse] 오류: SHA256SUMS.txt 다운로드에 실패해 설치를 중단합니다 (Fail-Closed)." >&2
    echo "[synapse] 검증을 건너뛰려면 SYNAPSE_SKIP_CHECKSUM=1을 명시적으로 지정하세요." >&2
    exit 1
  fi
  EXPECTED_LINES="$(tr -d '\r' < "$TMP_SUMS" | awk -v f="$ASSET" '$2 == f || $2 == "*"f { print tolower($1) }')"
  EXPECTED_CNT="$(printf '%s\n' "$EXPECTED_LINES" | awk 'NF { c++ } END { print c + 0 }')"
  EXPECTED="$(printf '%s\n' "$EXPECTED_LINES" | awk 'NF { print; exit }')"
  if [ "$EXPECTED_CNT" -ne 1 ] || ! printf '%s' "$EXPECTED" | grep -Eq '^[0-9a-f]{64}$'; then
    echo "[synapse] 오류: SHA256SUMS.txt에서 ${ASSET}의 유효한 단일 SHA-256 항목을 찾지 못했습니다 (Fail-Closed)." >&2
    exit 1
  fi
  if command -v sha256sum >/dev/null 2>&1; then
    ACTUAL="$(sha256sum "$TMP_BIN" | awk '{ print tolower($1) }')"
  elif command -v shasum >/dev/null 2>&1; then
    ACTUAL="$(shasum -a 256 "$TMP_BIN" | awk '{ print tolower($1) }')"
  elif command -v openssl >/dev/null 2>&1; then
    ACTUAL="$(openssl dgst -sha256 "$TMP_BIN" | awk '{ print tolower($NF) }')"
  else
    echo "[synapse] 오류: sha256sum/shasum/openssl 도구가 없어 무결성 검증을 수행할 수 없습니다 (Fail-Closed)." >&2
    echo "[synapse] 검증을 건너뛰려면 SYNAPSE_SKIP_CHECKSUM=1을 명시적으로 지정하세요." >&2
    exit 1
  fi
  if [ "$ACTUAL" != "$EXPECTED" ]; then
    echo "[synapse] 오류: SHA-256 체크섬이 일치하지 않습니다!" >&2
    echo "  기대값: ${EXPECTED}" >&2
    echo "  실제값: ${ACTUAL}" >&2
    exit 1
  fi
  echo "[synapse] SHA-256 무결성 검증 통과: ${ACTUAL}"
else
  echo "[synapse] 경고: SYNAPSE_SKIP_CHECKSUM=1 설정으로 SHA-256 검증을 건너뜁니다."
fi

chmod +x "$TMP_BIN"
mv -f "$TMP_BIN" "${BIN_DIR}/snc"

echo "[synapse] 설치 완료: ${BIN_DIR}/snc"
"${BIN_DIR}/snc" --version || true
echo "[synapse] 셸 프로파일(~/.bashrc, ~/.zshrc)에 아래 줄을 추가하세요:"
echo "  export PATH=\"${BIN_DIR}:\$PATH\""
