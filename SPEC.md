# Synapse Lang (`.sn` v1.3.0) 정식 언어 명세 (`SPEC.md`)

> **버전**: 1.3.0 (셀프호스팅 컴파일러 `selfhost/` + 0-Dep Rust 레퍼런스 TCB `crates/` 통합 명세)  
> **원칙**: 외부 의존성 0개, 셀프호스팅 x86-64/WASM/VM 듀얼 엔진, 소유권 v2 · CaMeL 보안 타입(`Tainted`/`Secret`/`Trusted`) · 효과(`effects`) · 계약(`requires`/`ensures`) 1급 시민화.  
> **구조**:
> - `selfhost/` (주력 배포 컴파일러 `snc` v1.3.0): 100% 순수 `.sn` 셀프호스팅 컴파일러 (PE32+ EXE/DLL, Linux ELF64 정적/동적 PIE + 커널 syscall 런타임 + `PT_GNU_STACK` NX, WebAssembly 1.0 MVP, 세대-태그 안전 바이트코드 VM, LSP, 패키지 락파일).
> - `crates/` (레퍼런스 TCB 커널 `snc-ref` v1.3.0): `SN-MIR` TSV 직렬화, `sn-core` 독립 검증 커널, `verdict.assumptions.json` 생성용 순수 Rust `std` 레퍼런스 구현.

---

## 0. v1.3.0 셀프호스팅 코어 확장 요약
- **정적 타입·보안·완전성 진단 (줄·열·소스 스니펫 포함)**:
  - `E49` (`SN-TYPE-001`): `f64`/`f32`/`struct`/`enum` 인자·변수·대입 정적 타입 불일치 차단.
  - `E81` (`SN-TAINT-001`): `Tainted<T>` 값이 `sanitize_*`/`Trusted<T>` 승격 없이 출력(`print_*`/`sys_write_buf`)·파일쓰기(`fs_write_bytes`)·셸(`proc_run`)·FFI 싱크 또는 일반 파라미터로 흐를 때 컴파일 차단.
  - `E82` (`SN-SECRET-001`): `Secret<T>` 값이 출력/로그 싱크로 유출될 때 컴파일 차단.
  - `E83` (`SN-MATCH-001`): 열거형(`enum`) `match`에서 `_` 와일드카드 없이 배리언트가 누락되면 컴파일 차단.
- **소유권 검사기 v2 하드닝 (`selfhost/snc_own.sn`)**:
  - `while`/`for` 루프 2-Pass 반복 이동·이중해제 탐지, `else if` 재귀 분기 합류(`MAYBE_MOVED`), 암묵적 `own` 소유권 이전, 구조체 필드 대입(`s.f = ptr`) 및 `mem_set_i64` 기반 `region` 탈출 차단, 함수당 변수 슬롯 512 확장.
- **기호 구간·관계형 계약 검증기 (`selfhost/snc_verify_smt.sn`)**:
  - `requires` 파라미터 구간 주입 + 모든 호출 지점 사전조건 위반 차단(`ERR V=73`), 지역변수·산술(`+`/`-`)·`clamp`/`min`/`max`/`abs` 구간 전파, `--strict` 미증명 사후조건 차단(`ERR V=72`), 변수 구간 0 나눗셈 탐지(`ERR V=71`).
- **Linux x86-64 커널 syscall 풀 런타임 & WASM 단락 평가**:
  - `elf64`/`elf64-dyn`: `SYS_mmap`/`SYS_munmap` 힙 할당기, `open`/`read`/`write`/`mkdir`/`unlink`/`rename`/`clock_gettime`/`/proc/self/cmdline` 인자 복사, 문자열 헬퍼, `PT_GNU_STACK` NX 헤더 적용.
  - `wasm`: `&&`/`||` 단락 평가, `break`/`continue`, `clamp`, 선형 메모리 `mem_alloc`/`mem_get_*`/`mem_set_*`, 로컬 256개 확장.

---

## 1. 어휘 규칙 (Lexical Grammar)

- **주석**: `// ...` (한 줄), `/* ... */` (블록)
- **식별자**: `[A-Za-z_][A-Za-z0-9_]*`
- **리터럴**:
  - 정수: `[0-9]+` (부호는 단항 `-`로 파싱)
  - 문자열: `"..."` (`\n`, `\t`, `\"`, `\\` 이스케이프 지원)
  - 불리언: `true`, `false`
- **연산자**:
  - 산술: `+`, `-`, `*`, `/`, `%`
  - 비교: `==`, `!=`, `<`, `<=`, `>`, `>=`
  - 논리: `&&`, `||`, `!`
  - 화살표/기타: `->`, `=>`, `=`, `?`
- **키워드**:
  `use`, `pub`, `struct`, `fn`, `native`, `via`, `wasm`, `ffi`, `policy`, `taint`, `allow`, `deny`, `quota`,
  `invariant`, `cause`, `require`, `effect`, `severity`, `wire`, `from`, `as`, `guard`, `sanitize`, `map`,
  `check`, `to`, `on_error`, `requires`, `ensures`, `effects`, `pure`, `let`, `mut`, `if`, `else`, `while`,
  `return`, `true`, `false`, `ok`, `Ok`, `Err`, `untrusted`, `trusted`, `sanitized`, `critical`, `warn`

---

## 2. EBNF 문법

```ebnf
Program      ::= Item* EOF

Item         ::= UseDecl
               | PolicyDecl
               | StructDecl
               | NativeFnDecl
               | FnDecl
               | InvariantDecl
               | WireDecl

UseDecl      ::= "use" ModulePath ";"
ModulePath   ::= Ident ( "." Ident )*

Type         ::= "i32" | "i64" | "u64" | "bool" | "Str" | "void"
               | "Tainted" "<" Type ">"
               | "Trusted" "<" Type ">"
               | "Secret" "<" Type ">"
               | "Result" "<" Type "," Type ">"
               | Ident

PolicyDecl   ::= "policy" Ident "{" PolicyItem* "}"
PolicyItem   ::= "taint" TaintLevel "->" "deny" IdentList ";"
               | "allow" IdentList ";"
               | "deny" IdentList ";"
               | "quota" Ident "=" Int ";"

StructDecl   ::= ["pub"] "struct" Ident "{" StructField* [StructInv] "}"
StructField  ::= Ident ":" Type ("," | ";")?
StructInv    ::= "invariant" "{" Expr "}"

NativeFnDecl ::= "native" "fn" Ident "(" ParamList? ")" ["->" Type]
                 "via" ( "wasm" Block | "ffi" String ";" | "bus" String ";" )

FnDecl       ::= ["pub"] "fn" Ident "(" ParamList? ")" ["->" Type]
                 FnClause* Block
FnClause     ::= "requires" "{" Expr "}"
               | "ensures" "{" EnsuresBody "}"
               | "effects" "{" IdentList? "}"
EnsuresBody  ::= "ok" "(" Ident ")" "=>" Expr | Expr

InvariantDecl ::= "invariant" Ident "{" InvItem* "}"
InvItem       ::= "cause" String ";"
                | "require" Expr ";"
                | "effect" String ";"
                | "severity" ("critical" | "warn") ";"

WireDecl     ::= "wire" Ident "{" WireItem* "}"
WireItem     ::= "from" String ["as" TaintLevel] ";"
               | "guard" Ident ";"
               | "sanitize" Ident ";"
               | "map" Ident ";"
               | "check" Ident ";"
               | "to" String ";"
               | "on_error" String ";"

Block        ::= "{" Stmt* Expr? "}"
Stmt         ::= "let" ["mut"] Ident [":" Type] "=" Expr ";"
               | Ident "=" Expr ";"
               | "if" Expr Block ["else" Block]
               | "while" Expr ["invariant" "{" Expr "}"] Block
               | "return" Expr? ";"
               | Expr ";"
```

---

## 3. 타입 · Taint · Effect 규칙

1. **기본 타입**: `i32`, `i64`, `u64`, `bool`, `Str`, `void`, 사용자 정의 `struct`.
2. **CaMeL Taint 보안 타입**:
   - `Tainted<T>`: 외부 미신뢰 입력. `sanitize_*` 계열 함수를 통과해 `Trusted<T>` 또는 `T`로 승격하지 않으면 민감 싱크(`shell`, `fs_write`, `raw_sql`, `native_ffi`) 및 일반 `T` 인자 전달 시 `SN-TAINT-001` 오류로 컴파일 거부.
   - `Secret<T>`: 민감 비밀값. `log`, `print`, `format` 출력 싱크로 전달 시 `SN-SECRET-001` 오류로 컴파일 거부.
   - v1 `wire`에서 `from ... as untrusted`가 `guard` 정책이 차단하는 싱크(`to "shell:..."`, `"raw_sql:..."`, `"fs_write:..."`, `"ffi:..."`)로 `sanitize` 또는 `map` 없이 흐르면 `TAINT_VIOLATION` 오류로 컴파일 거부.
3. **Capability Effect 시스템**:
   - 지원 효과: `pure`, `fs_read`, `fs_write`, `net`, `sql`, `shell`, `ffi`, `bus`.
   - `effects { pure }` 선언 함수가 부수효과를 가진 함수를 호출하면 `SN-EFF-001` 오류로 컴파일 거부.
   - 선언이 없는 일반 `fn`은 기본 `pure`로 취급하고, `native fn ... via ffi`는 기본 `ffi` 효과를 가진다.

---

## 4. 선언 단위 `opaque` 기본값 & 이중 해시 증분 규칙

각 모듈(파일)은 두 개의 FIPS 180-4 SHA-256 해시를 갖는다.

- **`body_sha256`**: 소스 파일 전체 바이트의 해시.
- **`interface_sha256`**: 외부에 공개되는 정규화 인터페이스(구조체 필드·불변식, `pub fn` 및 `native fn` 시그니처 + `requires`/`ensures`/`effects`, `policy` 규칙, `invariant` 시그니처)만의 해시.

증분 판정 규칙:
1. `body_sha256` 동일 → **캐시 적중(스킵)**.
2. `body_sha256` 변경 ∧ `interface_sha256` 동일 → **자기 모듈만 재검사**, 이 모듈을 `use`하는 상위 모듈 캐시 무효화 **0건**.
3. `interface_sha256` 변경 → 자기 모듈 + 역의존 상위 모듈 전체 재검사.

---

## 5. `SN-MIR` 텍스트 직렬화 규격 & `sn-core` TCB 규약

- `SN-MIR` v1은 외부 `serde` 없이 결정론적 라인 기반 탭 구분(`TSV`) 포맷을 사용한다.
- 첫 줄: `SNMIR\t1\t<module_name>`
- 본문 레코드: `MOD`, `USE`, `POL`, `STR`, `FN`, `PAR`, `REQ`, `ENS`, `EFF`, `STM`, `EXP`, `INV`, `WIR`, `ASM` (각 문자열 필드는 `\\`, `\t`, `\n` 이스케이프 처리).
- 마지막 줄: `HASH\t<module_sha256>` (직전 모든 줄의 바이트열에 대한 FIPS 180-4 SHA-256).
- **`sn-core` (신뢰 경계 독립 검증 커널)**:
  - 의존성: 오직 `sn-mir`, `sn-verify`만 링크 (`sn-syntax`, `sn-typeck`, `sn-wasm` 및 캐시 코드 0% 포함).
  - 검증 절차: `.snmir` 역직렬화 → `module_sha256` 재계산 대조 → `sn_verify::verify_module` 전수 재실행 → 모든 가정(`FfiAxiom`, `UnprovedClause`, `RuntimeGuard`, `UnsafeBlock`)을 `verdict.assumptions.json`으로 강제 출력 → 최종 `verdict_sha256` 산출.

---

## 6. `verdict.assumptions.json` 스키마

```json
{
  "formatVersion": 1,
  "module": "secure_score_v2",
  "strict": true,
  "status": "PASSED",
  "moduleSha256": "...",
  "verdictSha256": "...",
  "assumptionCount": 1,
  "assumptions": [
    {
      "kind": "FfiAxiom",
      "subject": "rust_blake3",
      "detail": "외부 FFI 라이브러리 'synapse_native_core'의 계약을 공리로 신뢰합니다."
    }
  ]
}
```

---

## 7. Phase 4 확장: `io` 효과 · `std/` 표준 라이브러리 · 0-Dep 네이티브 x86-64 백엔드 (`sn-native`)

### 7.1 `io` Capability Effect 및 내장 함수
- `EffectKind::Io` (`effects { io }`)를 도입해 콘솔 출력을 타입·효과 시스템으로 강제한다.
- 내장 함수:
  - `print_i64(v: i64) -> i32` (`effects { io }`, `Secret<T>` 출력 차단 `SN-SECRET-001`, `Tainted<T>` 직결 차단 `SN-TAINT-001`)
  - `print_i32(v: i32) -> i32` (`effects { io }`, 동일 보안 규칙)
  - `abs(v: i32) -> i32` (`effects { pure }`, 구간 모델링 지원)
  - `min(a: i32, b: i32) -> i32` (`effects { pure }`, 구간 모델링 지원)
  - `max(a: i32, b: i32) -> i32` (`effects { pure }`, 구간 모델링 지원)

### 7.2 `std/` 표준 라이브러리 및 `use` 로더
- `std/math.sn`: `abs_i32`, `min_i32`, `max_i32`, `clamp_i32`, `sum_range`
- `std/sanitize.sn`: `bounded_score`, `positive_id`
- `std/policy.sn`: `strict_edge`
- `snc` 멀티모듈 로더(`loader.rs`)는 `use std.<mod>;`(및 로컬 상대 모듈)를 재귀 로드·중복 제거·순환 참조 차단 후 단일 컴파일 단위로 병합한다.

### 7.3 자체 x86-64 네이티브 타깃 (`sn-native`, 외부 링커 0%)
- `--target native`: Windows PE32+ 실행 파일(`.exe`, `KERNEL32.dll` `ExitProcess`/`GetStdHandle`/`WriteFile` 최소 임포트, Win64 16바이트 스택 정렬 보장)
- `--target native-dll`: Windows PE32+ 동적 라이브러리(`.dll`, ASCII 사전순 `.edata` export, I/O 임포트 0개, `i32` 인자 `movsxd` 부호 확장)
- `--target elf64`: Linux x86-64 정적 ELF64 실행 파일(`SYS_write`/`SYS_exit` syscall 직결, libc 의존성 0%)
- `snc run <file.sn> [--strict]`: `sn-core` TCB 재검증 통과 후 임시 네이티브 실행 파일 생성·즉시 실행·즉시 정리 및 자식 종료 코드 반환.

---

## 8. Phase 4.5 확장: 셀프호스팅 부트스트랩 & Cargo 대체 프로젝트 매니저

### 8.1 시스템 내장 함수 & 문법 확장
- 16진수 정수 리터럴(`0x...`), ASCII 문자 리터럴(`'a'`, `'\n'`, `'\0'`), `else if` 연쇄 지원.
- 순수(`pure`): `mem_alloc`, `mem_get_u8`, `mem_set_u8`, `mem_get_i64`, `mem_set_i64`, `bit_and`, `bit_or`, `bit_xor`, `shl`, `shr`.
- 효과 강제: `fs_read_bytes`(`fs_read`), `fs_write_bytes`(`fs_write`), `cli_arg_copy`(`io`), `sys_write_buf`(`io`).

### 8.2 3-Stage 셀프호스팅 부트스트랩 (`selfhost/snc_self.sn`)
- Stage 0 (`snc.exe` 시드) → `snc_stage1.exe`
- Stage 1 (`snc_stage1.exe`, Rust/Cargo 0%) → `snc_stage2.exe`
- Stage 2 (`snc_stage2.exe`, Rust/Cargo 0%) → `snc_stage3.exe`
- 고정점 조건: `SHA256(snc_stage2.exe) == SHA256(snc_stage3.exe)` 통과 시 `bin/snc_selfhost.exe`로 승격.

### 8.3 `synapse.toml` / `sn.lock` 자체 빌드 시스템
- `snc init [dir]`: `synapse.toml`, `src/main.sn`, `tests/basic_test.sn` 생성.
- `snc build [--selfhost]` / `snc run [--selfhost]` / `snc test [--strict]` / `snc bootstrap [--keep-stages]` / `snc clean`.
- `build` 완료 시 `interface_sha256`, `body_sha256`, `module_sha256`, 컴파일러 모드를 `sn.lock`에 기록.

---

## 9. v1.4.0 셀프호스팅 컴파일러 확장 (`selfhost/snc_self.sn`)
- **언어 코어**: `const` 전역 상수, `trait Name { ... }` + `impl Trait for Struct` 필수 메서드 검증(`E84` `SN-TRAIT-001`), 명시적·추론 제네릭 호출(`fn_name<T>(...)` / `E49` 일관성 검사), W^X 안전 렉시컬 캡처 클로저(`[fn_ptr, cap0..cap3]` + `r10` 환경 포인터).
- **Linux 런타임 & 공유 라이브러리**: Linux `proc_run` (`SYS_fork`+`SYS_execve("/bin/sh", ["-c", cmd])`+`SYS_wait4`), `--target elf64-so` (`ET_DYN` 공유 라이브러리 `.so`, SysV→Win64 ABI 썽크, `.dynsym`/`.dynstr`/SysV `DT_HASH`, `PT_GNU_STACK` NX).
- **WASM 1.0 백엔드 확장**: `f64` 리터럴/사칙연산/`sqrt`/`lt`/`eq`, `const`, `struct` 리터럴·필드 읽기/쓰기, `enum` 생성자, `match` 분기.
- **정적 검증 & 컴파일러 스케일링**: SMT `if`/early-return 경로 민감 구간 정밀화 + `*` 곱셈 구간 전파 + `while invariant` 절 지원, 동일 호출 내 차용 충돌(`foo(&mut x, &x)` 차단, 분리 필드 `&mut s.a, &mut s.b` 허용), 버퍼 4MiB / 함수 2048개 / 로컬 256슬롯(3264B 프레임) 확장.
- **표준 라이브러리 & DX**: `std/path.sn`, `std/utf8.sn`, `std/env.sn`, `std/collections.sn`(`StrMap`, `vec_sort_i64`, `vec_bsearch_i64`), `std/net_posix.sn`, `std/net.sn`(TCP 서버 + DNS `getaddrinfo`), 문장 단위 라인 디버그(`.sndbg.json` `"lines"` + `snc trace`), 다중 문서 LSP + `documentSymbol` + `use` 해석, Git `#tag`/`#commit` 핀닝, 제로 의존성 VS Code 확장(`lang/editors/vscode/`).
