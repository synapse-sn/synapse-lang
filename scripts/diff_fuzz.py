#!/usr/bin/env python3
"""Synapse Lang Differential Fuzzer v2: -O0 vs -O1 vs --release(--cpu avx2) vs --release(--cpu sse2) vs --vm.

결정적 시드 기반으로 무작위 산술·분기·루프·배열·f64/FMA·10-인자 함수·assert 프로그램을 생성하고
snc의 5개 실행 경로(-O0, -O1, --release --cpu avx2, --release --cpu sse2, --vm)의 출력과 종료 코드가
100% 비트 일치하는지 검증합니다.
"""
import argparse
import os
import random
import subprocess
import sys
import tempfile


def gen_expr(rng: random.Random, vars_list: list[str], depth: int) -> str:
    if depth <= 0 or rng.random() < 0.35:
        if rng.random() < 0.55 and vars_list:
            return rng.choice(vars_list)
        return str(rng.randint(-50, 50))
    op = rng.choice(["+", "-", "*", "bit_and", "bit_or", "bit_xor", "min", "max"])
    a = gen_expr(rng, vars_list, depth - 1)
    b = gen_expr(rng, vars_list, depth - 1)
    if op in ("+", "-", "*"):
        return f"({a} {op} {b})"
    return f"{op}({a}, {b})"


def gen_program(seed: int) -> str:
    rng = random.Random(seed)
    c1, c2, c3 = rng.randint(2, 17), rng.randint(3, 29), rng.randint(1, 13)
    n_loop = rng.randint(6, 35)
    e1 = gen_expr(rng, ["a", "b", "c"], 2)
    e2 = gen_expr(rng, ["x", "acc", "i"], 2)
    cond_lim = rng.randint(-100, 100)
    # 정확히 표현 가능한 2진 분수(0.25, 0.5, 0.75, 1.25, 1.5)로 FMA3/SSE2/VM 100% 동치 검증
    f_vals = ["0.25", "0.5", "0.75", "1.25", "1.5", "2.0"]
    fa, fb, fc = rng.choice(f_vals), rng.choice(f_vals), rng.choice(f_vals)
    p10_vals = [rng.randint(1, 20) for _ in range(10)]
    return f"""// Auto-generated differential fuzz case v2 seed={seed}
fn helper_{seed}(a: i64, b: i64, c: i64) -> i64 effects {{ pure }} {{
  let t = {e1};
  if t > {cond_lim} {{
    return t + {c1};
  }} else {{
    return t - {c2};
  }}
}}

fn sum10_{seed}(p0: i64, p1: i64, p2: i64, p3: i64, p4: i64, p5: i64, p6: i64, p7: i64, p8: i64, p9: i64) -> i64 effects {{ pure }} {{
  return p0 * 1 + p1 * 2 + p2 * 3 + p3 * 4 + p4 * 5 + p5 * 6 + p6 * 7 + p7 * 8 + p8 * 9 + p9 * 10;
}}

fn fma_loop_{seed}(n: i64) -> i64 effects {{ mem }} {{
  let buf = mem_alloc(32);
  mem_set_f64(buf, 0, {fa});
  mem_set_f64(buf, 1, {fb});
  mem_set_f64(buf, 2, {fc});
  let mut acc = 0.0;
  let a = mem_get_f64(buf, 0);
  let b = mem_get_f64(buf, 1);
  let c = mem_get_f64(buf, 2);
  let mut i = 0;
  while i < n {{
    acc = f64_fma(a, b, acc);
    acc = f64_fnma(c, 0.25, acc);
    i = i + 1;
  }}
  mem_set_f64(buf, 3, acc);
  let out = f64_to_i64(f64_mul(mem_get_f64(buf, 3), 1024.0));
  mem_free(buf);
  return out;
}}

fn main() -> i64 effects {{ io, mem }} {{
  let mut acc = {c3};
  let mut x = {c1};
  let mut i = 0;
  while i < {n_loop} {{
    let v = helper_{seed}(x, acc, i);
    if (i * 3 + 1) > {n_loop} {{
      acc = acc + v - ({e2});
    }} else {{
      acc = bit_xor(acc, v + i * {c2});
    }}
    x = x + {c3};
    if acc > 1000000000 || acc < -1000000000 {{
      acc = acc / -7;
    }}
    let shv = sar(bit_and(acc, 65535) - 32768, 3) + shr(bit_and(acc, 4095), 2);
    let mdv = (acc % -5) + (i % 3);
    let mut mch = 0;
    match bit_and(i, 3) {{
      0 => {{ mch = shv + 1; }}
      1 => {{ mch = mdv - 2; }}
      2 => {{ mch = shl(mdv, 1); }}
      _ => {{ mch = shv - mdv; }}
    }}
    acc = acc + mch;
    i = i + 1;
  }}
  let arr = mem_alloc({n_loop} * 8);
  i = 0;
  while i < {n_loop} {{
    mem_set_i64(arr, i, i * {c1} + {c2});
    i = i + 1;
  }}
  let mut s = 0;
  i = 0;
  while i < {n_loop} {{
    s = s + mem_get_i64(arr, i);
    i = i + 1;
  }}
  mem_free(arr);
  let p10 = sum10_{seed}({", ".join(str(v) for v in p10_vals)});
  let fm = fma_loop_{seed}({n_loop});
  assert(p10 > 0);
  print_i64(acc + s + p10 + fm);
  return 0;
}}
"""


def run_cmd(cmd: list[str], timeout: int = 20) -> tuple[int, str, str]:
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    return p.returncode, p.stdout.strip(), p.stderr.strip()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--snc", default=os.path.join("bin", "snc.exe"))
    ap.add_argument("--cases", type=int, default=50)
    ap.add_argument("--seed", type=int, default=42000)
    args = ap.parse_args()

    snc = os.path.abspath(args.snc)
    if not os.path.exists(snc):
        print(f"ERROR: snc not found: {snc}", file=sys.stderr)
        return 2

    failures = 0
    with tempfile.TemporaryDirectory(prefix="sn_fuzz_") as td:
        for idx in range(args.cases):
            seed = args.seed + idx
            src_path = os.path.join(td, f"fuzz_{seed}.sn")
            with open(src_path, "w", encoding="utf-8") as f:
                f.write(gen_program(seed))

            results = {}
            for mode, flags in [
                ("O0", ["-O0"]),
                ("O1", ["-O1"]),
                ("rel_avx2", ["--release", "--cpu", "avx2"]),
                ("rel_sse2", ["--release", "--cpu", "sse2"]),
            ]:
                exe_path = os.path.join(td, f"fuzz_{seed}_{mode}.exe")
                rc, _, err = run_cmd([snc, "build", src_path, "-o", exe_path] + flags)
                if rc != 0:
                    print(f"[FAIL] seed={seed} build {mode} rc={rc} err={err}")
                    results[mode] = ("BUILD_ERR", rc)
                    continue
                rc2, out2, err2 = run_cmd([exe_path])
                results[mode] = (out2, rc2)

            rc_vm, out_vm, err_vm = run_cmd([snc, "run", src_path, "--vm", "--no-cache"])
            results["vm"] = (out_vm, rc_vm)

            vals = set(results.values())
            if len(vals) != 1 or results["O0"][1] != 0:
                print(f"[MISMATCH] seed={seed}: {results}")
                failures += 1

    print(f"DIFF_FUZZ_DONE cases={args.cases} modes=5 failures={failures}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
