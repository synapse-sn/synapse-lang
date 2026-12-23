# Synapse Lang 중앙 패키지 레지스트리 (`registry/`)

`snc pkg search | publish | install`과 연동되는 0-Dep Bun 중앙 패키지 레지스트리입니다.

## 서버 실행
```powershell
bun run registry/server.ts
# 환경 변수: SYNAPSE_REGISTRY_PORT=8787, SYNAPSE_REGISTRY_DIR=./registry
```

## CLI 사용법
```powershell
# 1) Ed25519 키쌍 생성
.\bin\snc.exe pkg keygen mykey

# 2) 패키지 서명 및 레지스트리 게시 (SHA-256 + RFC 8032 Ed25519)
.\bin\snc.exe pkg publish my-lib 1.2.0 src/lib.sn mykey.sk

# 3) 패키지 검색
.\bin\snc.exe pkg search my-lib

# 4) SemVer 해결 + SHA-256/Ed25519 무결성 검증 후 .synapse_deps/ 설치
.\bin\snc.exe pkg install my-lib "^1.0.0"
```
