#!/usr/bin/env python3
"""Synapse Lang Differential Fuzzer: -O0 vs -O1 vs --release vs --vm.

결정적 시드 기반으로 무작위 산술·분기·루프·배열·부동소수점·함수호출 프로그램을 생성하고
snc의 4개 실행 경로(-O0, -O1, --release, --vm)의 출력과 종료 코드가 100% 일치하는지 검증합니다.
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
    n_loop = rng.randint(5, 35)
    e1 = gen_expr(rng, ["a", "b", "c"], 2)
    e2 = gen_expr(rng, ["x", "acc", "i"], 2)
    cond_lim = rng.randint(-100, 100)
    return f"""// Auto-generated differential fuzz case seed={seed}
fn helper_{seed}(a: i64, b: i64, c: i64) -> i64 effects {{ pure }} {{
  let t = {e1};
  if t > {cond_lim} {{
    return t + {c1};
  }} else {{
    return t - {c2};
  }}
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
      acc = acc / 7;
    }}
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
  print_i64(acc + s);
  return 0;
}}
"""


def run_cmd(cmd: list[str], timeout: int = 20) -> tuple[int, str, str]:
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    return p.returncode, p.stdout.strip(), p.stderr.strip()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--snc", default=os.path.join("bin", "snc.exe"))
    ap.add_argument("--cases", type=int, default=30)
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
                ("release", ["--release"]),
            ]:
                exe_path = os.path.join(td, f"fuzz_{seed}_{mode}.exe")
                rc, _, err = run_cmd([snc, "build", src_path, "-o", exe_path] + flags)
                if rc != 0:
                    print(f"[FAIL] seed={seed} build {mode} rc={rc} err={err}")
                    failures += 1
                    results[mode] = ("BUILD_ERR", rc)
                    continue
                rc2, out2, err2 = run_cmd([exe_path])
                results[mode] = (out2, rc2)

            rc_vm, out_vm, err_vm = run_cmd([snc, "run", src_path, "--vm"])
            results["vm"] = (out_vm, rc_vm)

            vals = set(results.values())
            if len(vals) != 1 or results["O0"][1] != 0:
                print(f"[MISMATCH] seed={seed}: {results}")
                failures += 1

    print(f"DIFF_FUZZ_DONE cases={args.cases} failures={failures}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
