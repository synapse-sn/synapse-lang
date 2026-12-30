#!/usr/bin/env python3
"""Synapse Lang v7.0 Dual-Implementation Formal Verification Gate (Fail-Closed).

Cross-checks the Pure `.sn` self-hosted verifier (`snc verify --strict --forbid-unsafe --emit-snmir`)
against TWO independent Rust Reference Micro-TCB paths:
  - Path A: Self-hosted `snc verify <file.sn> --strict --forbid-unsafe --emit-snmir <out.snmir>`
  - Path B1: Zero-dep Rust Micro-TCB kernel `sn-core <out.snmir> --strict --forbid-unsafe`
  - Path B2: Zero-dep Rust reference compiler `sn-cli verify <file.sn> --strict --forbid-unsafe`

Any verdict divergence (PASS vs FAIL) or `.snmir` v2 SHA-256 / parse failure exits non-zero.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class VerifyCase:
    name: str
    code: str
    expect_pass: bool
    check_sn_core: bool = True
    check_sn_cli: bool = True


CORPUS: list[VerifyCase] = [
    # ---------- Positive Cases (16) ----------
    VerifyCase(
        "pos_01_linear_contract",
        """pub fn double_score(x: i64) -> i64
  requires { x >= 0 && x <= 100 }
  ensures { result >= 0 && result <= 200 }
  effects { pure }
{
  return x * 2;
}
pub fn main() -> i64 effects { pure } { return double_score(42); }
""",
        True,
    ),
    VerifyCase(
        "pos_02_div_safe_requires",
        """pub fn safe_div(a: i64, d: i64) -> i64
  requires { d > 0 }
  effects { pure }
{
  return a / d;
}
pub fn main() -> i64 effects { pure } { return safe_div(100, 4); }
""",
        True,
    ),
    VerifyCase(
        "pos_03_div_safe_branch",
        """pub fn guarded_div(a: i64, d: i64) -> i64 effects { pure } {
  if d > 0 {
    return a / d;
  }
  return 0;
}
pub fn main() -> i64 effects { pure } { return guarded_div(10, 2); }
""",
        True,
    ),
    VerifyCase(
        "pos_04_clamp_relational",
        """pub fn bound_quota(used: i64, limit: i64) -> i64
  requires { limit >= 0 }
  ensures { result >= 0 && result <= limit }
  effects { pure }
{
  return clamp(used, 0, limit);
}
pub fn main() -> i64 effects { pure } { return bound_quota(50, 20); }
""",
        True,
    ),
    VerifyCase(
        "pos_05_abs_nonneg",
        """pub fn mag(x: i64) -> i64
  requires { x >= -1000 && x <= 1000 }
  ensures { result >= 0 }
  effects { pure }
{
  return abs(x);
}
pub fn main() -> i64 effects { pure } { return mag(-7); }
""",
        True,
    ),
    VerifyCase(
        "pos_06_min_max_bounds",
        """pub fn clip10(x: i64) -> i64
  requires { x >= 0 }
  ensures { result >= 0 && result <= 10 }
  effects { pure }
{
  return min(x, 10);
}
pub fn main() -> i64 effects { pure } { return clip10(42); }
""",
        True,
    ),
    VerifyCase(
        "pos_07_prove_valid",
        """pub fn with_lemma(x: i64) -> i64
  requires { x >= 10 }
  ensures { result >= 10 }
  effects { pure }
{
  prove { x >= 5 };
  return x;
}
pub fn main() -> i64 effects { pure } { return with_lemma(15); }
""",
        True,
    ),
    VerifyCase(
        "pos_08_total_decreases_sub",
        """#[total]
pub fn count_up(n: i64) -> i64
  requires { n >= 0 }
  ensures { result >= 0 }
  effects { pure }
{
  let mut i: i64 = 0;
  while i < n decreases { n - i } {
    prove { i >= 0 };
    i = i + 1;
  }
  return i;
}
pub fn main() -> i64 effects { pure } { return count_up(5); }
""",
        True,
    ),
    VerifyCase(
        "pos_09_total_decreases_var",
        """#[total]
pub fn count_down(n: i64) -> i64
  requires { n >= 0 }
  ensures { result <= 0 }
  effects { pure }
{
  let mut k: i64 = n;
  while k > 0 decreases { k } {
    k = k - 1;
  }
  return k;
}
pub fn main() -> i64 effects { pure } { return count_down(5); }
""",
        True,
    ),
    VerifyCase(
        "pos_10_pure_effect_chain",
        """fn inc(x: i64) -> i64 effects { pure } { return x + 1; }
pub fn main() -> i64 effects { pure } { return inc(41); }
""",
        True,
    ),
    VerifyCase(
        "pos_11_io_effect_declared",
        """pub fn main() -> i64 effects { io } {
  print_i64(42);
  return 0;
}
""",
        True,
    ),
    VerifyCase(
        "pos_12_mem_effect_declared",
        """pub fn main() -> i64 effects { mem } {
  let p: i64 = mem_alloc(16);
  mem_set_i64(p, 0, 99);
  let v: i64 = mem_get_i64(p, 0);
  mem_free(p);
  return v;
}
""",
        True,
    ),
    VerifyCase(
        "pos_13_secret_preserved",
        """fn pass_secret(s: Secret<i64>) -> Secret<i64> effects { pure } {
  return s;
}
pub fn main() -> i64 effects { pure } { return 0; }
""",
        True,
    ),
    VerifyCase(
        "pos_14_else_if_paths",
        """pub fn bucket(x: i64) -> i64
  ensures { result >= 0 && result <= 2 }
  effects { pure }
{
  let mut r: i64 = 2;
  if x < 0 {
    r = 0;
  } else if x < 10 {
    r = 1;
  }
  return r;
}
pub fn main() -> i64 effects { pure } { return bucket(5); }
""",
        True,
    ),
    VerifyCase(
        "pos_15_break_continue_loop",
        """pub fn scan(n: i64) -> i64
  requires { n >= 0 }
  ensures { result >= 0 }
  effects { pure }
{
  let mut i: i64 = 0;
  while i < n {
    i = i + 1;
    if i == 3 { break; }
  }
  return i;
}
pub fn main() -> i64 effects { pure } { return scan(10); }
""",
        True,
    ),
    VerifyCase(
        "pos_16_nested_if_contract",
        """pub fn sat_add(a: i64, b: i64) -> i64
  requires { a >= 0 && a <= 50 && b >= 0 && b <= 50 }
  ensures { result >= 0 && result <= 100 }
  effects { pure }
{
  let s: i64 = a + b;
  if s > 100 { return 100; }
  return s;
}
pub fn main() -> i64 effects { pure } { return sat_add(20, 30); }
""",
        True,
    ),

    # ---------- Negative Contract / SMT / Termination / Unsafe Cases (11, ALL 3 engines must REFUSE) ----------
    VerifyCase(
        "neg_01_false_ensures",
        """pub fn bad_post(x: i64) -> i64
  requires { x >= 60 }
  ensures { result <= 50 }
  effects { pure }
{
  return x;
}
pub fn main() -> i64 effects { pure } { return bad_post(70); }
""",
        False,
    ),
    VerifyCase(
        "neg_02_unproved_ensures_strict",
        """pub fn weak_post(x: i64) -> i64
  ensures { result >= 0 }
  effects { pure }
{
  return x;
}
pub fn main() -> i64 effects { pure } { return weak_post(1); }
""",
        False,
    ),
    VerifyCase(
        "neg_03_div_by_zero_literal",
        """pub fn div0(x: i64) -> i64 effects { pure } {
  return x / 0;
}
pub fn main() -> i64 effects { pure } { return div0(10); }
""",
        False,
    ),
    VerifyCase(
        "neg_04_div_by_zero_unguarded",
        """pub fn div_risky(x: i64, d: i64) -> i64 effects { pure } {
  return x / d;
}
pub fn main() -> i64 effects { pure } { return div_risky(10, 2); }
""",
        False,
    ),
    VerifyCase(
        "neg_05_rem_by_zero_unguarded",
        """pub fn rem_risky(x: i64, d: i64) -> i64 effects { pure } {
  return x % d;
}
pub fn main() -> i64 effects { pure } { return rem_risky(10, 2); }
""",
        False,
    ),
    VerifyCase(
        "neg_06_prove_refuted",
        """pub fn bad_prove(x: i64) -> i64
  requires { x >= 10 }
  effects { pure }
{
  prove { x < 0 };
  return x;
}
pub fn main() -> i64 effects { pure } { return bad_prove(10); }
""",
        False,
    ),
    VerifyCase(
        "neg_07_prove_unproved_strict",
        """pub fn unproved_lemma(x: i64) -> i64 effects { pure } {
  prove { x > 0 };
  return x;
}
pub fn main() -> i64 effects { pure } { return unproved_lemma(1); }
""",
        False,
    ),
    VerifyCase(
        "neg_08_total_nonterminating_loop",
        """#[total]
pub fn non_total(n: i64) -> i64
  requires { n >= 0 }
  effects { pure }
{
  let mut i: i64 = 0;
  while i < n {
    i = i;
  }
  return i;
}
pub fn main() -> i64 effects { pure } { return non_total(3); }
""",
        False,
    ),
    VerifyCase(
        "neg_09_total_const_decreases",
        """#[total]
pub fn const_dec(n: i64) -> i64
  requires { n >= 0 }
  effects { pure }
{
  let mut i: i64 = 0;
  while i < n decreases { 5 } {
    i = i + 1;
  }
  return i;
}
pub fn main() -> i64 effects { pure } { return const_dec(3); }
""",
        False,
    ),
    VerifyCase(
        "neg_10_total_wrong_direction",
        """#[total]
pub fn wrong_dir(n: i64) -> i64
  requires { n >= 0 }
  effects { pure }
{
  let mut i: i64 = 0;
  while i < n decreases { i } {
    i = i + 1;
  }
  return i;
}
pub fn main() -> i64 effects { pure } { return wrong_dir(3); }
""",
        False,
    ),
    VerifyCase(
        "neg_11_unsafe_forbid",
        """pub fn uses_unsafe(x: i64) -> i64 effects { pure } {
  unsafe {
    return x + 1;
  }
}
pub fn main() -> i64 effects { pure } { return uses_unsafe(1); }
""",
        False,
    ),

    # ---------- Negative Security / Type / Effect Cases (8, snc + sn-cli must BOTH REFUSE) ----------
    VerifyCase(
        "neg_12_pure_calls_io",
        """pub fn bad_io() -> i64 effects { pure } {
  print_i64(1);
  return 0;
}
pub fn main() -> i64 effects { pure } { return bad_io(); }
""",
        False,
        check_sn_core=False,
    ),
    VerifyCase(
        "neg_13_pure_calls_mem",
        """pub fn bad_mem() -> i64 effects { pure } {
  let p: i64 = mem_alloc(8);
  mem_free(p);
  return 0;
}
pub fn main() -> i64 effects { pure } { return bad_mem(); }
""",
        False,
        check_sn_core=False,
    ),
    VerifyCase(
        "neg_14_secret_print_leak",
        """pub fn leak_sec(s: Secret<i64>) -> i64 effects { io } {
  print_i64(s);
  return 0;
}
pub fn main() -> i64 effects { pure } { return 0; }
""",
        False,
        check_sn_core=False,
    ),
    VerifyCase(
        "neg_15_secret_arith_bypass",
        """pub fn leak_arith(s: Secret<i64>) -> i64 effects { io } {
  let x: i64 = s + 0;
  print_i64(x);
  return 0;
}
pub fn main() -> i64 effects { pure } { return 0; }
""",
        False,
        check_sn_core=False,
    ),
    VerifyCase(
        "neg_16_secret_branch_if",
        """pub fn timing_if(s: Secret<i64>) -> i64 effects { pure } {
  if s == 42 {
    return 1;
  }
  return 0;
}
pub fn main() -> i64 effects { pure } { return 0; }
""",
        False,
        check_sn_core=False,
    ),
    VerifyCase(
        "neg_17_secret_branch_while",
        """pub fn timing_while(s: Secret<i64>) -> i64 effects { pure } {
  while s > 0 {
    break;
  }
  return 0;
}
pub fn main() -> i64 effects { pure } { return 0; }
""",
        False,
        check_sn_core=False,
    ),
    VerifyCase(
        "neg_18_tainted_sink_direct",
        """pub fn taint_shell(cmd: Tainted<i64>) -> i64 effects { shell } {
  return proc_run(cmd);
}
pub fn main() -> i64 effects { pure } { return 0; }
""",
        False,
        check_sn_core=False,
    ),
    VerifyCase(
        "neg_19_immutable_assign",
        """pub fn bad_mut() -> i64 effects { pure } {
  let x: i64 = 1;
  x = 2;
  return x;
}
pub fn main() -> i64 effects { pure } { return bad_mut(); }
""",
        False,
        check_sn_core=False,
    ),
]


def run_cmd(cmd: list[str], cwd: Path) -> subprocess.CompletedProcess:
    return subprocess.run(
        cmd,
        cwd=str(cwd),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=60,
    )


def default_exe(base: Path) -> Path:
    if os.name == "nt" and base.suffix != ".exe":
        return base.with_suffix(".exe")
    return base


def main() -> int:
    ap = argparse.ArgumentParser(description="Synapse Lang Dual-Implementation Verifier Gate")
    ap.add_argument("--snc", default="bin/snc.exe" if os.name == "nt" else "bin/snc")
    ap.add_argument("--sn-core", default="target/release/sn-core.exe" if os.name == "nt" else "target/release/sn-core")
    ap.add_argument("--sn-cli", default="target/release/snc.exe" if os.name == "nt" else "target/release/snc")
    args = ap.parse_args()

    repo = Path(__file__).resolve().parent.parent
    snc_bin = (repo / args.snc).resolve() if not Path(args.snc).is_absolute() else Path(args.snc)
    sn_core_bin = (repo / args.sn_core).resolve() if not Path(args.sn_core).is_absolute() else Path(args.sn_core)
    sn_cli_bin = (repo / args.sn_cli).resolve() if not Path(args.sn_cli).is_absolute() else Path(args.sn_cli)

    for label, p in [("snc", snc_bin), ("sn-core", sn_core_bin), ("sn-cli", sn_cli_bin)]:
        if not p.is_file():
            print(f"[dual_verify] ERROR: {label} binary not found: {p}", file=sys.stderr)
            return 2

    failures: list[str] = []
    snmir_roundtrips = 0

    with tempfile.TemporaryDirectory(prefix="sn_dual_verify_") as td:
        tdir = Path(td)

        for case in CORPUS:
            sn_path = tdir / f"{case.name}.sn"
            mir_path = tdir / f"{case.name}.snmir"
            sn_path.write_text(case.code, encoding="utf-8")

            # Path A: Self-hosted snc verify --strict --forbid-unsafe --emit-snmir
            r_snc = run_cmd(
                [str(snc_bin), "verify", str(sn_path), "--strict", "--forbid-unsafe", "--emit-snmir", str(mir_path)],
                repo,
            )
            snc_ok = r_snc.returncode == 0
            if snc_ok != case.expect_pass:
                failures.append(
                    f"{case.name}: snc expected={'PASS' if case.expect_pass else 'FAIL'} "
                    f"got={'PASS' if snc_ok else 'FAIL'} (rc={r_snc.returncode}) | {(r_snc.stdout + r_snc.stderr).strip()[:160]}"
                )

            # Path B1: Rust Micro-TCB sn-core independently re-verifying snc's .snmir v2
            if case.check_sn_core:
                if not mir_path.is_file():
                    failures.append(f"{case.name}: snc did not emit .snmir v2 at {mir_path}")
                else:
                    r_core = run_cmd([str(sn_core_bin), str(mir_path), "--strict", "--forbid-unsafe"], repo)
                    if r_core.returncode == 2:
                        failures.append(
                            f"{case.name}: sn-core INVALID_MIR (rc=2) | {(r_core.stdout + r_core.stderr).strip()[:200]}"
                        )
                    else:
                        snmir_roundtrips += 1
                        core_ok = r_core.returncode == 0
                        if core_ok != case.expect_pass:
                            failures.append(
                                f"{case.name}: sn-core expected={'PASS' if case.expect_pass else 'FAIL'} "
                                f"got={'PASS' if core_ok else 'FAIL'} (rc={r_core.returncode}) | {(r_core.stdout + r_core.stderr).strip()[:160]}"
                            )
                        if core_ok != snc_ok:
                            failures.append(
                                f"{case.name}: VERDICT DIVERGENCE snc={snc_ok} vs sn-core={core_ok}"
                            )

            # Path B2: Rust reference sn-cli verify --strict --forbid-unsafe
            if case.check_sn_cli:
                r_cli = run_cmd([str(sn_cli_bin), "verify", str(sn_path), "--strict", "--forbid-unsafe"], repo)
                cli_ok = r_cli.returncode == 0
                if cli_ok != case.expect_pass:
                    failures.append(
                        f"{case.name}: sn-cli expected={'PASS' if case.expect_pass else 'FAIL'} "
                        f"got={'PASS' if cli_ok else 'FAIL'} (rc={r_cli.returncode}) | {(r_cli.stdout + r_cli.stderr).strip()[:160]}"
                    )
                if cli_ok != snc_ok:
                    failures.append(f"{case.name}: VERDICT DIVERGENCE snc={snc_ok} vs sn-cli={cli_ok}")

        # Integrity Seal Tamper Test: flip 1 byte of a valid snc-emitted .snmir -> sn-core MUST reject (rc=2)
        valid_mir = tdir / "pos_01_linear_contract.snmir"
        if valid_mir.is_file():
            orig = valid_mir.read_text(encoding="utf-8")
            tampered = tdir / "tampered.snmir"
            tampered.write_text(orig.replace("double_score", "tamper_score", 1), encoding="utf-8")
            r_tamp = run_cmd([str(sn_core_bin), str(tampered), "--strict"], repo)
            if r_tamp.returncode != 2:
                failures.append(f"tamper_check: expected sn-core INVALID_MIR (rc=2), got rc={r_tamp.returncode}")
        else:
            failures.append("tamper_check: missing pos_01_linear_contract.snmir")

        # Pure stdlib dual-verification via snc -> .snmir v2 -> sn-core
        stdlib_ok = 0
        for std_rel in ["std/island.sn", "std/option.sn", "std/ring.sn", "std/regex.sn"]:
            std_path = repo / std_rel
            if not std_path.is_file():
                continue
            mir_out = tdir / f"{std_path.stem}.snmir"
            r_a = run_cmd(
                [str(snc_bin), "verify", str(std_path), "--strict", "--forbid-unsafe", "--emit-snmir", str(mir_out)],
                repo,
            )
            if r_a.returncode != 0:
                failures.append(f"stdlib:{std_rel}: snc verify failed (rc={r_a.returncode})")
                continue
            r_b = run_cmd([str(sn_core_bin), str(mir_out), "--strict", "--forbid-unsafe"], repo)
            if r_b.returncode != 0:
                failures.append(
                    f"stdlib:{std_rel}: sn-core failed (rc={r_b.returncode}) | {(r_b.stdout + r_b.stderr).strip()[:200]}"
                )
            else:
                snmir_roundtrips += 1
                stdlib_ok += 1

    if failures:
        print(f"[dual_verify] FAILED ({len(failures)} mismatches across {len(CORPUS)} cases):", file=sys.stderr)
        for f in failures:
            print(f"  - {f}", file=sys.stderr)
        return 1

    print(
        f"[dual_verify] PASSED | cases={len(CORPUS)} (16 pos + 19 neg) | "
        f"snmir_v2_roundtrips={snmir_roundtrips} | tamper_seal=OK | stdlib={stdlib_ok} | divergences=0"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
