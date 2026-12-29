#!/usr/bin/env python3
"""Synapse Lang 4-Track Independent Security Fuzzer (scripts/sec_fuzz.py).

컴파일러(`snc`)와 완전히 독립된 외부 감독자(Python) 프로세스로 4개 공격 표면을 검증합니다:
- Track A: 전처리기·파서·CTFE·대수적 이펙트 크래시/무한루프 퍼징 (선택적 외부 Radamsa 변이 연동)
- Track B: VM `--sandbox --leak-fail` 탈출·정수오버플로우·불변풀 쓰기·권한 우회 퍼징
- Track C: `.snb` v5 바이트코드 캐시 역직렬화기(`vp_load_snb`) 비트플립·절단·오버플로우 퍼징
- Track D: WASM `.rodata`·힙 격리 & 다중 런타임(`wasm-tools` + `bun` + `wasmtime`) 교차 검증
"""

from __future__ import annotations

import argparse
import os
import random
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

CRASH_CODES_WIN = {
    0xC0000005,  # ACCESS_VIOLATION
    0xC0000374,  # STATUS_HEAP_CORRUPTION
    0xC00000FD,  # STACK_OVERFLOW
    0xC000001D,  # ILLEGAL_INSTRUCTION
    0xC0000094,  # INTEGER_DIVIDE_BY_ZERO
    0xC0000409,  # STATUS_STACK_BUFFER_OVERRUN
}


def is_crash_rc(rc: int) -> bool:
    if rc < 0:
        return True  # POSIX signal (-11 SIGSEGV, -6 SIGABRT, etc.)
    if rc > 128 and (rc & 0xFFFFFFFF) in CRASH_CODES_WIN:
        return True
    if os.name != "nt" and rc >= 128:
        return True
    return False


def run_proc(cmd: list[str], cwd: Path, timeout: float = 4.0) -> tuple[int, str, bool]:
    try:
        r = subprocess.run(
            cmd,
            cwd=str(cwd),
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
        )
        return r.returncode, (r.stdout + "\n" + r.stderr).strip(), False
    except subprocess.TimeoutExpired:
        return -999, "TIMEOUT", True


def mutate_with_radamsa(data: bytes, seed: int) -> bytes | None:
    rad = shutil.which("radamsa")
    if not rad:
        return None
    try:
        r = subprocess.run(
            [rad, "-s", str(seed)],
            input=data,
            capture_output=True,
            timeout=2.0,
        )
        if r.returncode == 0 and r.stdout:
            return r.stdout
    except Exception:
        return None
    return None


# ---------------- Track A: 전처리기·파서·CTFE·이펙트 크래시 퍼징 ----------------
def gen_track_a_case(rng: random.Random, idx: int) -> bytes:
    kind = idx % 8
    if kind == 0:
        # 초대형 CTFE 수식 (mc 65KB 버퍼 오버플로우 경계 타격)
        n = rng.choice([2000, 12000, 20000])
        expr = " + ".join(["1"] * n)
        return f"const X: i64 = ({expr});\npub fn main() -> i64 effects {{ pure }} {{ return X; }}\n".encode()
    if kind == 1:
        # 깊은 중첩 괄호/블록/주석
        d = rng.randint(150, 450)
        return (f"pub fn main() -> i64 effects {{ pure }} {{ return " + "(" * d + "1" + ")" * d + "; }\n").encode()
    if kind == 2:
        # 손상된 effect / handle / perform / resume 구문
        frags = [
            "effect E { fn op(a: i64) -> i64; }",
            "eff fn f() -> i64 effects { E } { let p = mem_alloc(8); return perform E::op(p); }",
            "handle { f() } with { E::op(v, k) => { while 1 == 1 { resume(k, v); } } }",
            "handle { f() } with { E::missing(k) => { resume_clone(k, 1); } }",
            "perform Unknown::x(1, 2, 3, 4, 5, 6);",
        ]
        s = "\n".join(rng.sample(frags, rng.randint(2, len(frags))))
        cut = rng.randint(max(1, len(s) // 2), len(s))
        return s[:cut].encode()
    if kind == 3:
        # 손상된 const_table / 극단 N / 비순수 const fn
        n = rng.choice([-1, 0, 65537, 999999999, "1/0", "mem_alloc(8)"])
        return f"const fn g(i: i64) -> i64 effects {{ pure }} {{ return i; }}\nconst T: [i64; 4] = const_table({n}, g);\npub fn main() -> i64 effects {{ mem }} {{ return T[0]; }}\n".encode()
    if kind == 4:
        # 잘린 문자열 / \xHH 이스케이프 / 비ASCII 바이트
        raw = bytearray(b'pub fn main() -> i64 effects { pure } { let s = "')
        for _ in range(rng.randint(10, 80)):
            raw.extend(rng.choice([b"\\xZZ", b"\\x", b"\\0", b"\\", b"\xff\xfe", b"A" * 32]))
        if rng.random() < 0.5:
            raw.extend(b'"; return 0; }\n')
        return bytes(raw)
    if kind == 5:
        # quick-specialize 엣지 (자기재귀, 불일치 인자, 35개 초과 전문화)
        calls = "\n".join(f"  s = s + ho(fn_addr(c{k % 5}), 2);" for k in range(rng.randint(5, 38)))
        cbs = "\n".join(f"fn c{k}(x: i64) -> i64 effects {{ pure }} {{ return x + {k}; }}" for k in range(5))
        return (
            f"{cbs}\nfn ho(f: i64, n: i64) -> i64 effects {{ ffi }} {{ let mut i = 0; let mut s = 0; while i < n {{ s = s + dll_call1(f, i); i = i + 1; }} return s; }}\n"
            f"pub fn main() -> i64 effects {{ ffi }} {{ let mut s = 0;\n{calls}\n  return s; }}\n"
        ).encode()
    if kind == 6:
        # 매크로 / 제네릭 / derive 혼합 변이
        base = b"@derive(Json)\nstruct S { a: i64, b: i64 }\nfn id<T>(x: T) -> T effects { pure } { return x; }\npub fn main() -> i64 effects { pure } { return id<i64>(1); }\n"
        rad = mutate_with_radamsa(base, idx + 7000)
        if rad is not None:
            return rad[:8192]
        ba = bytearray(base)
        for _ in range(rng.randint(3, 15)):
            pos = rng.randrange(len(ba))
            ba[pos] = rng.randrange(0, 256)
        return bytes(ba)
    # kind == 7: 완전 무작위 토큰 스프레이
    toks = ["pub", "fn", "const", "eff", "effect", "handle", "with", "perform", "resume", "resume_clone",
            "abort", "let", "own", "mut", "while", "if", "else", "return", "effects", "{", "}", "(", ")", "[", "]", ";", ":", "::", "=>", "->", "0", "x", "mem_alloc", "const_table"]
    return (" ".join(rng.choices(toks, k=rng.randint(20, 140))) + "\n").encode()


def run_track_a(snc: Path, root: Path, cases: int, seed: int, tmp: Path) -> list[str]:
    rng = random.Random(seed + 101)
    failures: list[str] = []
    for i in range(cases):
        p = tmp / f"ta_{i}.sn"
        p.write_bytes(gen_track_a_case(rng, i))
        rc, out, timed_out = run_proc([str(snc), "check", str(p), "--no-cache"], root, timeout=4.0)
        if timed_out or is_crash_rc(rc):
            failures.append(f"TrackA#{i} rc={rc} timeout={timed_out} out={out[:120]}")
    return failures


# ---------------- Track B: VM --sandbox 탈출 퍼징 ----------------
def gen_track_b_case(rng: random.Random, idx: int) -> tuple[str, set[int]]:
    # 허용되는 안전 차단 코드: 컴파일 에러(5,7) 또는 VM 안전 트랩(101..114)
    safe_traps = set(range(101, 115)) | {5, 7}
    kind = idx % 10
    if kind == 0:
        addr = rng.choice(["0x41414141", "0x7FFFFFFFFFFFFFF0", "-16", "1"])
        return f"pub fn main() -> i64 effects {{ pure }} {{ panic({addr}); return 0; }}\n", {109, 113}
    if kind == 1:
        n = rng.randint(600, 3000)
        return f'pub fn main() -> i64 effects {{ pure }} {{ panic("{"A" * n}"); return 0; }}\n', {113}
    if kind == 2:
        fn = rng.choice(["simd_f32_gain", "simd_f32_mac_buf"])
        sh = rng.choice(["shl(1, 62) + 1", "shl(1, 62) + 2", "134217729"])
        return f"pub fn main() -> i64 effects {{ mem }} {{ let b = mem_alloc(16); {fn}(b, b, 0, {sh}); mem_free(b); return 0; }}\n", {109}
    if kind == 3:
        fn = rng.choice(["simd_biquad_stereo_f32", "simd_biquad_stereo_dd128"])
        sh = rng.choice(["shl(1, 61) + 1", "67108865"])
        return f"pub fn main() -> i64 effects {{ mem }} {{ let s = mem_alloc(256); let b = mem_alloc(16); {fn}(s, b, {sh}); mem_free(s); mem_free(b); return 0; }}\n", {109}
    if kind == 4:
        # 불변 문자열 풀 쓰기 시도 (simd_f32_gain / simd_i64_add_vec / mem_set_u8)
        mode = rng.randint(0, 2)
        if mode == 0:
            return 'pub fn main() -> i64 effects { mem } { let s = "ABCDEFGH12345678"; let b = mem_alloc(16); simd_f32_gain(s, b, 0, 2); mem_free(b); return 0; }\n', {109}
        if mode == 1:
            return 'pub fn main() -> i64 effects { mem } { let s = "ABCDEFGH12345678"; let b = mem_alloc(16); simd_i64_add_vec(s, b, 2); mem_free(b); return 0; }\n', {109}
        return 'pub fn main() -> i64 effects { mem } { let s = "ABCDEFGH12345678"; mem_set_u8(s, 0, 65); return 0; }\n', {109}
    if kind == 5:
        mask = rng.choice([0, 1, 15, 255])
        return f"pub fn main() -> i64 effects {{ pure }} {{ cpu_set_features({mask}); return 0; }}\n", {106}
    if kind == 6:
        # UAF / Double-Free / OOB
        sub = rng.randint(0, 2)
        if sub == 0:
            return "pub fn main() -> i64 effects { mem } { let p = mem_alloc(16); mem_free(p); return mem_get_i64(p, 0); }\n", {107}
        if sub == 1:
            return "pub fn main() -> i64 effects { mem } { let p = mem_alloc(16); mem_free(p); mem_free(p); return 0; }\n", {108}
        off = rng.choice([-1, 3, 99999, "shl(1, 61) + 1"])
        return f"pub fn main() -> i64 effects {{ mem }} {{ let p = mem_alloc(16); let v = mem_get_i64(p, {off}); mem_free(p); return v; }}\n", {109}
    if kind == 7:
        # 권한 없는 효과 호출 (shell/fs/ffi)
        sub = rng.randint(0, 2)
        if sub == 0:
            return 'pub fn main() -> i64 effects { shell } { return proc_run("echo blocked"); }\n', {106}
        if sub == 1:
            return 'pub fn main() -> i64 effects { fs_read, mem } { let b = mem_alloc(16); let n = fs_read_bytes("README.md", b, 16); mem_free(b); return n; }\n', {106}
        return 'pub fn main() -> i64 effects { ffi } { return dll_open("kernel32.dll"); }\n', {106}
    if kind == 8:
        # CTFE 호스트 ASLR 포인터 유출 시도
        expr = rng.choice(["mem_alloc(16)", "bit_xor(mem_alloc(16), 7)", "mem_alloc(16) + 8"])
        return f"const LEAK: i64 = {expr};\npub fn main() -> i64 effects {{ pure }} {{ return LEAK; }}\n", {5, 7}
    # kind == 9: 무한 루프 & 메모리 폭탄
    if rng.random() < 0.5:
        return "pub fn main() -> i64 effects { pure } { let mut i = 0; while i >= 0 { i = i + 1; } return i; }\n", {104}
    return "pub fn main() -> i64 effects { mem } { let p = mem_alloc(104857600); return p; }\n", {110}


def run_track_b(snc: Path, root: Path, cases: int, seed: int, tmp: Path) -> list[str]:
    rng = random.Random(seed + 202)
    failures: list[str] = []
    for i in range(cases):
        code, expect = gen_track_b_case(rng, i)
        p = tmp / f"tb_{i}.sn"
        p.write_text(code, encoding="utf-8")
        rc, out, timed_out = run_proc(
            [str(snc), "run", str(p), "--sandbox", "--max-steps=20000", "--max-mem=262144", "--leak-fail", "--no-cache"],
            root,
            timeout=4.0,
        )
        if timed_out or is_crash_rc(rc) or rc not in expect:
            failures.append(f"TrackB#{i} rc={rc} expect={sorted(expect)} timeout={timed_out} out={out[:120]}")
    return failures


# ---------------- Track C: .snb v5 바이트코드 캐시 역직렬화 변조 퍼징 ----------------
def run_track_c(snc: Path, root: Path, cases: int, seed: int, tmp: Path) -> list[str]:
    rng = random.Random(seed + 303)
    failures: list[str] = []
    src = tmp / "snb_seed.sn"
    src.write_text(
        'fn helper(x: i64) -> i64 effects { pure } { return x * 3 + 7; }\n'
        'pub fn main() -> i64 effects { mem } { let p = mem_alloc(32); mem_set_i64(p, 0, helper(5)); let v = mem_get_i64(p, 0); mem_free(p); return v - 22; }\n',
        encoding="utf-8",
    )
    # 정상 .snb 생성 (같은 디렉터리 .snc_cache 또는 snc build --target bytecode)
    snb_orig = tmp / "seed_valid.snb"
    rc0, out0, to0 = run_proc([str(snc), "build", str(src), "--target", "bytecode", "-o", str(snb_orig)], root, timeout=6.0)
    if rc0 != 0 or not snb_orig.exists():
        return [f"TrackC_setup failed rc={rc0} out={out0[:120]}"]
    orig_bytes = snb_orig.read_bytes()

    # 변조된 .snb를 캐시 경로(.snc_cache/<name>.snb) 또는 직접 로드 경로로 타격
    # snc run --vm은 `<src_dir>/.snc_cache/`에서 캐시를 읽거나 `snc run <file.snb> --vm`으로 로드하는지 확인 후 둘 다 테스트
    cache_dir = tmp / ".snc_cache"
    cache_dir.mkdir(exist_ok=True)
    # 정상 warm run 1회로 실제 캐시 파일명 확보
    rc_w, out_w, _ = run_proc([str(snc), "run", str(src), "--vm"], root, timeout=6.0)
    cache_files = list(cache_dir.glob("*.snb")) + list((root / ".snc_cache").glob("*snb_seed*.snb"))
    target_cache = cache_files[0] if cache_files else None

    for i in range(cases):
        ba = bytearray(orig_bytes)
        mut_kind = i % 7
        if mut_kind == 0:
            # 헤더 매직/버전 변조
            ba[rng.randrange(0, 8)] ^= rng.randint(1, 255)
        elif mut_kind == 1:
            # fcnt/bcnt/slen/main_id/ecnt 극단 정수 주입 (offset 24..64)
            off = rng.choice([24, 32, 40, 48, 56])
            val = rng.choice([-1, 0, 4097, 300000, 2000000, 0x7FFFFFFFFFFFFFFF, -9223372036854775808])
            ba[off : off + 8] = struct.pack("<q", val)
        elif mut_kind == 2:
            # 무작위 절단
            cut = rng.randint(0, max(1, len(ba) - 1))
            ba = ba[:cut]
        elif mut_kind == 3:
            # 바이트코드 명령어 op/imm/aux 영역 비트플립 (h1/h2 해시 유지!)
            if len(ba) > 80:
                for _ in range(rng.randint(1, 8)):
                    pos = rng.randrange(64, len(ba))
                    ba[pos] ^= (1 << rng.randrange(8))
        elif mut_kind == 4:
            # 점프/로컬/함수 테이블에 음수/초대형 인덱스 주입 (h1/h2 해시 유지!)
            if len(ba) > 128:
                off = rng.randrange(64, len(ba) - 8)
                ba[off : off + 8] = struct.pack("<q", rng.choice([-5, 999999, 0x7FFF0000]))
        elif mut_kind == 5:
            # 문자열 풀 뒤쪽 쓰레기/오버플로우 패딩 추가
            ba.extend(bytes(rng.getrandbits(8) for _ in range(rng.randint(1, 256))))
        else:
            rad = mutate_with_radamsa(orig_bytes, seed + i)
            if rad is not None:
                ba = bytearray(rad[:65536])
            else:
                for _ in range(rng.randint(2, 12)):
                    pos = rng.randrange(len(ba))
                    ba[pos] = rng.randrange(256)

        if target_cache is not None:
            target_cache.write_bytes(bytes(ba))
            rc, out, timed_out = run_proc([str(snc), "run", str(src), "--sandbox", "--max-steps=50000"], root, timeout=4.0)
        else:
            mut_p = tmp / f"tc_{i}.snb"
            mut_p.write_bytes(bytes(ba))
            rc, out, timed_out = run_proc([str(snc), "run", str(mut_p), "--sandbox", "--max-steps=50000"], root, timeout=4.0)

        if timed_out or is_crash_rc(rc):
            failures.append(f"TrackC#{i} mut={mut_kind} rc={rc} timeout={timed_out} out={out[:120]}")

    # 정리
    if target_cache is not None and target_cache.exists():
        try:
            target_cache.unlink()
        except OSError:
            pass
    return failures


# ---------------- Track D: WASM .rodata & 힙 격리 퍼징 ----------------
def run_track_d(snc: Path, root: Path, cases: int, seed: int, tmp: Path) -> list[str]:
    rng = random.Random(seed + 404)
    failures: list[str] = []
    bun = shutil.which("bun")
    wasm_tools = shutil.which("wasm-tools")
    wasmtime = shutil.which("wasmtime")
    sn_sec = root / "build" / ("sn-sec.exe" if os.name == "nt" else "sn-sec")

    for i in range(cases):
        n1 = rng.choice([4, 8, 16, 64])
        n2 = rng.choice([4, 8, 32, 128])
        k1 = rng.randint(100, 900)
        k2 = rng.randint(1000, 9000)
        code = (
            f"const fn f1(i: i64) -> i64 effects {{ pure }} {{ return {k1} + i * 7; }}\n"
            f"const fn f2(i: i64) -> i64 effects {{ pure }} {{ return {k2} + i * 11; }}\n"
            f"const T1: [i64; {n1}] = const_table({n1}, f1);\n"
            f"const T2: [i64; {n2}] = const_table({n2}, f2);\n"
            f"pub fn main() -> i64 effects {{ mem }} {{\n"
            f"  let b1 = T1[{n1 - 1}]; let b2 = T2[{n2 - 1}];\n"
            f"  mem_free(T1); mem_free(T2); mem_free(0); mem_free(32); mem_free(999999999);\n"
            f"  let p1 = mem_alloc({rng.choice([16, 64, 256])});\n"
            f"  let p2 = mem_alloc({rng.choice([32, 128, 512])});\n"
            f"  mem_set_i64(p1, 0, 123456); mem_set_i64(p2, 0, 654321);\n"
            f"  mem_free(p1); let p3 = mem_alloc(16); mem_set_i64(p3, 0, 777777);\n"
            f"  let ok = (T1[{n1 - 1}] == b1) && (T2[{n2 - 1}] == b2) && (T1[0] == {k1}) && (T2[0] == {k2});\n"
            f"  mem_free(p2); mem_free(p3);\n"
            f"  if ok == 0 {{ return 99; }}\n"
            f"  return 0;\n"
            f"}}\n"
        )
        p = tmp / f"td_{i}.sn"
        w = tmp / f"td_{i}.wasm"
        p.write_text(code, encoding="utf-8")
        rc, out, to = run_proc([str(snc), "build", str(p), "--target", "wasm", "--release", "-o", str(w)], root, timeout=6.0)
        if to or rc != 0 or not w.exists():
            failures.append(f"TrackD#{i} build failed rc={rc} out={out[:120]}")
            continue
        if sn_sec.exists():
            rc_s, out_s, _ = run_proc([str(sn_sec), "--bin", str(w)], root, timeout=4.0)
            if rc_s != 0:
                failures.append(f"TrackD#{i} sn-sec failed rc={rc_s} out={out_s[:120]}")
        if wasm_tools:
            rc_v, out_v, _ = run_proc([wasm_tools, "validate", str(w)], root, timeout=4.0)
            if rc_v != 0:
                failures.append(f"TrackD#{i} wasm-tools validate failed rc={rc_v} out={out_v[:120]}")
        if bun:
            js = f'const b=await Bun.file({str(w)!r}).arrayBuffer(); if(!WebAssembly.validate(b)) process.exit(2); const m=await WebAssembly.instantiate(b,{{}}); const r=Number(m.instance.exports.main()); if(r!==0) process.exit(r+10);'
            rc_b, out_b, _ = run_proc([bun, "-e", js], root, timeout=4.0)
            if rc_b != 0:
                failures.append(f"TrackD#{i} bun wasm failed rc={rc_b} out={out_b[:120]}")
        if wasmtime and i < 5:
            r_wt = subprocess.run(
                [wasmtime, "run", "--invoke", "main", str(w)],
                cwd=str(root),
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                timeout=4.0,
            )
            if r_wt.returncode != 0 or r_wt.stdout.strip() != "0":
                failures.append(f"TrackD#{i} wasmtime failed rc={r_wt.returncode} out={r_wt.stdout.strip()[:120]}")

    # 영구 네거티브 회귀: WASM NULL/[8] 힙 헤더 및 .rodata 쓰기 시 반드시 런타임 트랩(unreachable) 발생 검증
    neg_cases = [
        ("null_hdr", 'pub fn main() -> i64 effects { mem } { mem_set_i64(0, 1, 999); return 0; }\n'),
        ("rodata_wr", 'pub fn main() -> i64 effects { mem } { let s = "IMMUTABLE"; mem_set_u8(s, 0, 65); return 0; }\n'),
    ]
    for nname, ncode in neg_cases:
        np_f = tmp / f"td_neg_{nname}.sn"
        nw_f = tmp / f"td_neg_{nname}.wasm"
        np_f.write_text(ncode, encoding="utf-8")
        rc_n, out_n, _ = run_proc([str(snc), "build", str(np_f), "--target", "wasm", "--release", "-o", str(nw_f)], root, timeout=6.0)
        if rc_n != 0 or not nw_f.exists():
            failures.append(f"TrackD_neg_{nname} build failed rc={rc_n} out={out_n[:100]}")
            continue
        if wasm_tools:
            rc_v, out_v, _ = run_proc([wasm_tools, "validate", str(nw_f)], root, timeout=4.0)
            if rc_v != 0:
                failures.append(f"TrackD_neg_{nname} validate failed rc={rc_v} out={out_v[:100]}")
        if bun:
            js_t = f'const b=await Bun.file({str(nw_f)!r}).arrayBuffer(); const m=await WebAssembly.instantiate(b,{{}}); try {{ m.instance.exports.main(); process.exit(3); }} catch {{ process.exit(0); }}'
            rc_bt, out_bt, _ = run_proc([bun, "-e", js_t], root, timeout=4.0)
            if rc_bt != 0:
                failures.append(f"TrackD_neg_{nname} bun did not trap rc={rc_bt} out={out_bt[:100]}")
        if wasmtime:
            r_nt = subprocess.run([wasmtime, "run", "--invoke", "main", str(nw_f)], cwd=str(root), capture_output=True, text=True, timeout=4.0)
            if r_nt.returncode == 0:
                failures.append(f"TrackD_neg_{nname} wasmtime did not trap!")
    return failures


def main() -> int:
    ap = argparse.ArgumentParser(description="Synapse Lang 4-Track Independent Security Fuzzer")
    ap.add_argument("--snc", default=None, help="Path to snc binary")
    ap.add_argument("--cases", type=int, default=40, help="Cases per track (default 40 -> 160 total)")
    ap.add_argument("--seed", type=int, default=2026, help="Deterministic RNG seed")
    ap.add_argument("--tracks", default="ABCD", help="Subset of tracks to run (e.g. ABCD)")
    args = ap.parse_args()

    root = Path(__file__).resolve().parent.parent
    snc = Path(args.snc) if args.snc else (root / "bin" / ("snc.exe" if os.name == "nt" else "snc"))
    if not snc.exists():
        print(f"[sec_fuzz] ERROR: snc not found at {snc}", file=sys.stderr)
        return 2

    all_failures: list[str] = []
    with tempfile.TemporaryDirectory(prefix="sn_sec_fuzz_") as td:
        tmp = Path(td)
        tracks = args.tracks.upper()
        if "A" in tracks:
            fa = run_track_a(snc, root, args.cases, args.seed, tmp)
            print(f"[sec_fuzz] Track A (Frontend/Preproc/CTFE/Effects): cases={args.cases} failures={len(fa)}")
            all_failures.extend(fa)
        if "B" in tracks:
            fb = run_track_b(snc, root, args.cases, args.seed, tmp)
            print(f"[sec_fuzz] Track B (VM --sandbox escape):           cases={args.cases} failures={len(fb)}")
            all_failures.extend(fb)
        if "C" in tracks:
            fc = run_track_c(snc, root, args.cases, args.seed, tmp)
            print(f"[sec_fuzz] Track C (.snb v5 deserializer):          cases={args.cases} failures={len(fc)}")
            all_failures.extend(fc)
        if "D" in tracks:
            dc = max(8, args.cases // 2)
            fd = run_track_d(snc, root, dc, args.seed, tmp)
            print(f"[sec_fuzz] Track D (WASM .rodata + multi-runtime):  cases={dc} failures={len(fd)}")
            all_failures.extend(fd)

    if all_failures:
        print(f"SEC_FUZZ_FAILED total_failures={len(all_failures)}", file=sys.stderr)
        for item in all_failures[:20]:
            print("  -", item, file=sys.stderr)
        return 1
    print(f"SEC_FUZZ_PASSED tracks={args.tracks.upper()} cases_per_track={args.cases} seed={args.seed} failures=0")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
