# Synapse Lang VS Code Extension (`synapse-lang`)

Synapse Lang (`.sn`) 공식 VS Code 확장입니다. 외부 npm 런타임 의존성 없이 `snc lsp` 및 `snc dap`에 직접 연결됩니다.

## 주요 기능
- **구문 강조 & 스니펫**: `requires`/`ensures`/`invariant`/`effects`, `let own`, `region`, `macro_rules!`, Q16.16 SNN 내장 함수
- **0-Dep LSP 3.0**: 실시간 진단, 호버, 정의 이동, 워크스페이스 크로스-파일 참조/리네임, 자동완성, 추론 타입 인레이 힌트, 진단 연동 Quick Fix
- **라이브 브레이크포인트 DAP 디버거**: `snc dap` 기반 줄 단위 중단·스텝 실행·실시간 지역변수 값 검사
- **원클릭 명령어**: `--strict --forbid-unsafe` 검증, `--release` 빌드, `--vm --sandbox --leak-fail` 실행

## 설치
```powershell
code --install-extension editors/vscode-synapse/synapse-lang-4.6.0.vsix
```
