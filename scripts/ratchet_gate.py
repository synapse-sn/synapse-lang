#!/usr/bin/env python3
"""Synapse Lang Monotonic Quality Ratchet Gate.

Enforces hard non-regression invariants across compiler size, O3 translation
validation fallbacks, SSE2 0-VEX purity, CI VM test count, and unused stdlib
zero-bloat guarantees.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path


def load_baseline(path: Path) -> dict:
    with path.open("r", encoding="utf-8") as fh:
        return json.load(fh)


def run_cmd(cmd: list[str], cwd: Path) -> subprocess.CompletedProcess:
    return subprocess.run(
        cmd,
        cwd=str(cwd),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=120,
    )


def count_vex_prefixes_pe(pe_path: Path) -> int:
    """Scan .text section of a PE32+ executable for 2-byte/3-byte VEX prefixes (0xC4/0xC5)
    using simple conservative check on known AVX2 vmovdqu/vpadd/vpmull/vfmadd encodings."""
    data = pe_path.read_bytes()
    if len(data) < 0x200 or data[:2] != b"MZ":
        return 0
    pe_off = int.from_bytes(data[0x3C:0x40], "little")
    if data[pe_off : pe_off + 4] != b"PE\x00\x00":
        return 0
    nsec = int.from_bytes(data[pe_off + 6 : pe_off + 8], "little")
    opt_sz = int.from_bytes(data[pe_off + 20 : pe_off + 22], "little")
    sec_off = pe_off + 24 + opt_sz
    text_bytes = b""
    for i in range(nsec):
        s = sec_off + i * 40
        name = data[s : s + 8].rstrip(b"\x00")
        if name == b".text":
            vsize = int.from_bytes(data[s + 8 : s + 12], "little")
            raw_ptr = int.from_bytes(data[s + 20 : s + 24], "little")
            raw_sz = int.from_bytes(data[s + 16 : s + 20], "little")
            text_bytes = data[raw_ptr : raw_ptr + min(vsize, raw_sz)]
            break
    # Count exact AVX2/FMA VEX instruction patterns emitted by snc_autovec/snc_simd:
    # C5 FE 6F (vmovdqu), C5 FD D4 (vpaddq), C4 E2 7D (vpmullq/vfmadd), C5 F5 (ymm f64)
    patterns = (
        b"\xc5\xfe\x6f",
        b"\xc5\xfd\xd4",
        b"\xc4\xe2\x7d",
        b"\xc4\xe2\xfd",
        b"\xc5\xfd\x58",
        b"\xc5\xfd\x59",
        b"\xc5\xfc\x28",
        b"\xc5\xfd\x28",
    )
    return sum(text_bytes.count(p) for p in patterns)


def main() -> int:
    parser = argparse.ArgumentParser(description="Synapse Lang Ratchet Gate")
    parser.add_argument("--snc", default="bin/snc.exe", help="Path to snc binary")
    parser.add_argument("--baseline", default="scripts/ratchet_baseline.json")
    args = parser.parse_args()

    repo = Path(__file__).resolve().parent.parent
    snc = (repo / args.snc).resolve()
    baseline = load_baseline((repo / args.baseline).resolve())
    failures: list[str] = []

    if not snc.exists():
        print(f"[ratchet] FAIL: compiler binary missing: {snc}")
        return 2

    # 1. Binary size gate
    snc_size = snc.stat().st_size
    max_size = int(baseline["max_snc_bytes"])
    print(f"[ratchet] snc_size={snc_size} B (limit <= {max_size} B)")
    if snc_size > max_size:
        failures.append(f"snc size {snc_size} > {max_size}")

    # 2. CI VM test count gate
    ci_yml = repo / ".github" / "workflows" / "ci.yml"
    if ci_yml.exists():
        ci_text = ci_yml.read_text(encoding="utf-8", errors="replace")
        vm_tests = len(set(re.findall(r"[a-zA-Z0-9_]+_test\.sn", ci_text)))
        min_tests = int(baseline["min_ci_vm_tests"])
        print(f"[ratchet] ci_tests={vm_tests} (min >= {min_tests})")
        if vm_tests < min_tests:
            failures.append(f"CI test count {vm_tests} < {min_tests}")

    with tempfile.TemporaryDirectory(prefix="snc_ratchet_") as td:
        td_path = Path(td)

        # 3. O3 Translation Validation fallback gate
        out_o3 = td_path / "rattle_o3.exe"
        probe_sn = repo / "tests" / "rattle_o3_passes_test.sn"
        if probe_sn.exists():
            res = run_cmd([str(snc), "build", str(probe_sn), "--release", "--notes", "-o", str(out_o3)], repo)
            out_all = res.stdout + res.stderr
            m = re.search(r"fallbacks=(\d+)", out_all)
            fb = int(m.group(1)) if m else -1
            print(f"[ratchet] o3_fallbacks={fb} (limit <= {baseline['max_o3_fallbacks']})")
            if res.returncode != 0 or fb < 0 or fb > int(baseline["max_o3_fallbacks"]):
                failures.append(f"O3 translation-validation check failed (rc={res.returncode}, fallbacks={fb})")

        # 4. --cpu sse2 0-VEX purity gate (Windows PE32+)
        if os.name == "nt" and probe_sn.exists():
            out_sse2 = td_path / "rattle_sse2.exe"
            res_s = run_cmd([str(snc), "build", str(probe_sn), "--release", "--cpu", "sse2", "-o", str(out_sse2)], repo)
            vex_hits = count_vex_prefixes_pe(out_sse2) if res_s.returncode == 0 and out_sse2.exists() else -1
            print(f"[ratchet] sse2_vex_hits={vex_hits} (limit <= {baseline['max_sse2_vex_bytes']})")
            if res_s.returncode != 0 or vex_hits != 0:
                failures.append(f"SSE2 0-VEX check failed (rc={res_s.returncode}, vex_hits={vex_hits})")

        # 5. Unused stdlib zero-bloat gate
        minimal_sn = td_path / "minimal.sn"
        minimal_sn.write_text(
            "pub fn main() -> i32 effects { pure } { return 0; }\n",
            encoding="utf-8",
        )
        out_min = td_path / "minimal.exe"
        res_m = run_cmd([str(snc), "build", str(minimal_sn), "--release", "-o", str(out_min)], repo)
        min_sz = out_min.stat().st_size if out_min.exists() else -1
        print(f"[ratchet] minimal_user_binary={min_sz} B")
        if res_m.returncode != 0 or min_sz <= 0 or min_sz > 16384:
            failures.append(f"minimal user binary check failed (rc={res_m.returncode}, size={min_sz})")

    if failures:
        for f in failures:
            print(f"[ratchet] FAIL: {f}")
        return 1
    print("[ratchet] ALL GATES PASSED")
    return 0


if __name__ == "__main__":
    sys.exit(main())
