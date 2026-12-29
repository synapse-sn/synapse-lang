#!/usr/bin/env python3
"""Synapse Lang Monotonic Quality Ratchet Gate (Fail-Closed).

Enforces hard non-regression invariants across:
1. Compiler binary size (`bin/snc.exe` <= `max_snc_bytes`)
2. Active CI VM test count (`$vmRun` + `$vmUnit`, excluding `$skip`)
3. O3 Translation Validation fallbacks on both probe test & `selfhost/snc_self.sn`
4. `--cpu sse2` 0-VEX purity on PE32+ (Windows) and ELF64 (Linux), fail-closed
5. True unused-stdlib 0-byte bloat (`with_std - minimal <= max_std_unused_bloat_bytes`)
6. WASM playground binary size cap (`max_wasm_playground_bytes`, when built)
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


def extract_text_section_pe(data: bytes) -> bytes | None:
    if len(data) < 0x200 or data[:2] != b"MZ":
        return None
    pe_off = int.from_bytes(data[0x3C:0x40], "little")
    if pe_off + 24 > len(data) or data[pe_off : pe_off + 4] != b"PE\x00\x00":
        return None
    nsec = int.from_bytes(data[pe_off + 6 : pe_off + 8], "little")
    opt_sz = int.from_bytes(data[pe_off + 20 : pe_off + 22], "little")
    sec_off = pe_off + 24 + opt_sz
    for i in range(nsec):
        s = sec_off + i * 40
        if s + 40 > len(data):
            return None
        name = data[s : s + 8].rstrip(b"\x00")
        if name == b".text":
            vsize = int.from_bytes(data[s + 8 : s + 12], "little")
            raw_ptr = int.from_bytes(data[s + 20 : s + 24], "little")
            raw_sz = int.from_bytes(data[s + 16 : s + 20], "little")
            end = raw_ptr + min(vsize, raw_sz)
            if raw_ptr == 0 or end > len(data):
                return None
            return data[raw_ptr:end]
    return None


def extract_text_section_elf64(data: bytes) -> bytes | None:
    if len(data) < 64 or data[:4] != b"\x7fELF" or data[4] != 2:
        return None
    # Prefer PF_X PT_LOAD program header (works even on stripped static ELF64 without section headers)
    e_phoff = int.from_bytes(data[32:40], "little")
    e_phentsize = int.from_bytes(data[54:56], "little")
    e_phnum = int.from_bytes(data[56:58], "little")
    chunks: list[bytes] = []
    for i in range(e_phnum):
        off = e_phoff + i * e_phentsize
        if off + 56 > len(data):
            return None
        p_type = int.from_bytes(data[off : off + 4], "little")
        p_flags = int.from_bytes(data[off + 4 : off + 8], "little")
        p_offset = int.from_bytes(data[off + 8 : off + 16], "little")
        p_filesz = int.from_bytes(data[off + 32 : off + 40], "little")
        if p_type == 1 and (p_flags & 1) != 0 and p_filesz > 0:
            if p_offset + p_filesz > len(data):
                return None
            chunks.append(data[p_offset : p_offset + p_filesz])
    return b"".join(chunks) if chunks else None


def count_vex_instructions(bin_path: Path) -> int:
    """Fail-closed VEX2 (0xC5) / VEX3 (0xC4) AVX/AVX2/FMA detector for PE32+ and ELF64.

    Returns -1 if the binary cannot be parsed or has no executable section.
    Matches exact 3-byte and 4-byte VEX instruction encodings emitted for AVX/AVX2/FMA,
    including vzeroupper, vmovdqu/vmovups/vmovapd, vpadd*/vpsub*/vpmull*/vpxor/vadd*/vsub*/vmul*/vdiv*,
    vbroadcast*, and vfmadd*/vfnmadd*.
    """
    if not bin_path.exists():
        return -1
    data = bin_path.read_bytes()
    text = extract_text_section_pe(data) if data[:2] == b"MZ" else extract_text_section_elf64(data)
    if not text:
        return -1

    # Comprehensive VEX2 (C5 <RvvvvLpp> <opcode>) and VEX3 (C4 <RXBmmmmm> <WvvvvLpp> <opcode>) signatures:
    vex2_opcodes = {
        0x10, 0x11, 0x28, 0x29, 0x54, 0x55, 0x56, 0x57,
        0x58, 0x59, 0x5C, 0x5D, 0x5E, 0x5F,
        0x6F, 0x77, 0x7F, 0xD4, 0xDB, 0xEB, 0xEF, 0xFB, 0xFE,
    }
    vex3_map2_opcodes = {
        0x18, 0x19, 0x40, 0x58, 0x59, 0x78,
        0x98, 0x99, 0xA8, 0xA9, 0xB8, 0xB9,
        0x9C, 0x9D, 0xAC, 0xAD, 0xBC, 0xBD,
    }
    # Specific exact known multi-byte patterns (0 false positives on x86-64 SSE2 code)
    hits = 0
    n = len(text)
    i = 0
    while i + 2 < n:
        b0 = text[i]
        b1 = text[i + 1]
        b2 = text[i + 2]
        # 1) Exact vzeroupper / vzeroall: C5 F8 77 / C5 FC 77
        if b0 == 0xC5 and b1 in (0xF8, 0xFC) and b2 == 0x77:
            hits += 1
            i += 3
            continue
        # 2) VEX2 YMM (L=1 -> bit2 set: 0xFC..0xFF, 0xF4..0xF7, 0x7C..0x7F, 0x74..0x77) + AVX opcode
        if b0 == 0xC5 and (b1 & 0x04) != 0 and (b1 & 0x78) in (0x78, 0x70, 0x68, 0x60) and b2 in vex2_opcodes:
            if i + 3 < n and (text[i + 3] & 0xC0) in (0x00, 0x40, 0x80, 0xC0):
                hits += 1
                i += 3
                continue
        # 3) VEX3 (C4 <RXB=E/C/6/4, mmmmm=1..3> <WvvvvLpp> <opcode>) for AVX2/FMA3
        if b0 == 0xC4 and (b1 & 0x1F) in (1, 2, 3) and (b1 & 0xE0) in (0xE0, 0xC0, 0x60, 0x40) and i + 3 < n:
            b3 = text[i + 3]
            mm = b1 & 0x1F
            if mm == 2 and b3 in vex3_map2_opcodes:
                hits += 1
                i += 4
                continue
            if mm == 1 and (b2 & 0x04) != 0 and b3 in vex2_opcodes:
                hits += 1
                i += 4
                continue
        i += 1
    return hits


def count_ci_vm_tests(ci_text: str) -> int:
    """Count unique *_test.sn entries actively listed in $vmRun and $vmUnit blocks (excluding $skip)."""
    found: set[str] = set()
    for block_name in ("vmRun", "vmUnit"):
        m = re.search(rf"\${block_name}\s*=\s*@\((.*?)\)", ci_text, re.DOTALL)
        if m:
            found.update(re.findall(r"[a-zA-Z0-9_]+_test\.sn", m.group(1)))
    return len(found)


def main() -> int:
    parser = argparse.ArgumentParser(description="Synapse Lang Ratchet Gate")
    parser.add_argument("--snc", default="bin/snc.exe", help="Path to snc binary")
    parser.add_argument("--baseline", default="scripts/ratchet_baseline.json")
    parser.add_argument(
        "--wasm",
        default="",
        help="Optional path to compiled WASM playground binary (fail-closed when provided)",
    )
    parser.add_argument(
        "--with-security",
        action="store_true",
        help="Also run sn-sec (pure .sn scanner + binary W^X audit) and 4-track security fuzzer",
    )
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

    # 2. CI VM test count gate (excludes $skip)
    ci_yml = repo / ".github" / "workflows" / "ci.yml"
    if not ci_yml.exists():
        failures.append("ci.yml missing")
    else:
        ci_text = ci_yml.read_text(encoding="utf-8", errors="replace")
        vm_tests = count_ci_vm_tests(ci_text)
        min_tests = int(baseline["min_ci_vm_tests"])
        print(f"[ratchet] ci_vm_tests={vm_tests} (min >= {min_tests})")
        if vm_tests < min_tests:
            failures.append(f"CI VM test count {vm_tests} < {min_tests}")

    with tempfile.TemporaryDirectory(prefix="snc_ratchet_") as td:
        td_path = Path(td)
        ext = ".exe" if os.name == "nt" else ""

        # 3. O3 Translation Validation fallback gate (probe test + selfhost compiler)
        max_fb = int(baseline["max_o3_fallbacks"])
        for label, src_rel in (
            ("probe", "tests/rattle_o3_passes_test.sn"),
            ("selfhost", "selfhost/snc_self.sn"),
        ):
            src_p = repo / src_rel
            if not src_p.exists():
                failures.append(f"O3 target missing: {src_rel}")
                continue
            out_o3 = td_path / f"o3_{label}{ext}"
            res = run_cmd([str(snc), "build", str(src_p), "--release", "--notes", "-o", str(out_o3)], repo)
            out_all = res.stdout + res.stderr
            m = re.search(r"fallbacks=(\d+)", out_all)
            fb = int(m.group(1)) if m else -1
            print(f"[ratchet] o3_fallbacks[{label}]={fb} (limit <= {max_fb})")
            if res.returncode != 0 or fb < 0 or fb > max_fb:
                failures.append(f"O3 TV gate failed for {label} (rc={res.returncode}, fallbacks={fb})")

        # 4. --cpu sse2 0-VEX purity gate (PE32+ on Windows AND ELF64 on Linux, fail-closed)
        autovec_sn = repo / "tests" / "v3_1_0_frontend_autovec_test.sn"
        probe_sn = autovec_sn if autovec_sn.exists() else (repo / "tests" / "rattle_o3_passes_test.sn")
        if not probe_sn.exists():
            failures.append("SSE2 probe source missing")
        else:
            out_sse2 = td_path / f"probe_sse2{ext}"
            res_s = run_cmd([str(snc), "build", str(probe_sn), "--release", "--cpu", "sse2", "-o", str(out_sse2)], repo)
            vex_hits = count_vex_instructions(out_sse2) if res_s.returncode == 0 else -1
            max_vex = int(baseline["max_sse2_vex_bytes"])
            print(f"[ratchet] sse2_vex_hits={vex_hits} (limit <= {max_vex})")
            if res_s.returncode != 0 or vex_hits < 0 or vex_hits > max_vex:
                failures.append(f"SSE2 0-VEX check failed (rc={res_s.returncode}, vex_hits={vex_hits})")

        # 5. Unused stdlib zero-bloat gate (actual delta: with_unused_std - minimal <= max_std_unused_bloat_bytes)
        minimal_sn = td_path / "minimal.sn"
        minimal_sn.write_text(
            "pub fn main() -> i32 effects { pure } { return 0; }\n",
            encoding="utf-8",
        )
        with_std_sn = td_path / "minimal_with_std.sn"
        with_std_sn.write_text(
            "use std.algebra;\nuse std.verify;\nuse std.provide;\npub fn main() -> i32 effects { pure } { return 0; }\n",
            encoding="utf-8",
        )
        out_min = td_path / f"minimal{ext}"
        out_std = td_path / f"minimal_with_std{ext}"
        res_m = run_cmd([str(snc), "build", str(minimal_sn), "--release", "-o", str(out_min)], repo)
        res_u = run_cmd([str(snc), "build", str(with_std_sn), "--release", "-o", str(out_std)], repo)
        min_sz = out_min.stat().st_size if res_m.returncode == 0 and out_min.exists() else -1
        std_sz = out_std.stat().st_size if res_u.returncode == 0 and out_std.exists() else -1
        bloat = (std_sz - min_sz) if (min_sz > 0 and std_sz > 0) else -1
        max_bloat = int(baseline["max_std_unused_bloat_bytes"])
        print(f"[ratchet] minimal_user_binary={min_sz} B, unused_std_bloat={bloat} B (limit <= {max_bloat} B)")
        if res_m.returncode != 0 or res_u.returncode != 0 or min_sz <= 0 or min_sz > 16384:
            failures.append(f"minimal user binary check failed (rc_m={res_m.returncode}, rc_u={res_u.returncode}, size={min_sz})")
        elif bloat < 0 or bloat > max_bloat:
            failures.append(f"unused stdlib bloat {bloat} B > {max_bloat} B (min={min_sz}, with_std={std_sz})")

    # 6. Optional WASM playground binary size cap (fail-closed when --wasm is explicitly provided)
    if args.wasm and "max_wasm_playground_bytes" in baseline:
        wasm_path = (repo / args.wasm).resolve()
        if not wasm_path.exists():
            failures.append(f"WASM playground binary missing: {wasm_path}")
        else:
            w_sz = wasm_path.stat().st_size
            w_max = int(baseline["max_wasm_playground_bytes"])
            print(f"[ratchet] wasm_playground_size={w_sz} B (limit <= {w_max} B)")
            if w_sz > w_max:
                failures.append(f"WASM playground size {w_sz} > {w_max}")

    # 7. Optional Security Gate (--with-security): sn-sec self-verify + scan + W^X + 4-track sec_fuzz
    if args.with_security:
        with tempfile.TemporaryDirectory(prefix="snc_ratchet_sec_") as std:
            std_p = Path(std)
            ext = ".exe" if os.name == "nt" else ""
            sn_sec_src = repo / "tools" / "sn_sec" / "main.sn"
            sn_sec_bin = std_p / f"sn-sec{ext}"
            rv = run_cmd([str(snc), "verify", str(sn_sec_src), "--strict", "--forbid-unsafe"], repo)
            rb = run_cmd([str(snc), "build", str(sn_sec_src), "--release", "-o", str(sn_sec_bin)], repo)
            if rv.returncode != 0 or rb.returncode != 0 or not sn_sec_bin.exists():
                failures.append(f"sn-sec verify/build failed (rv={rv.returncode}, rb={rb.returncode})")
            else:
                manifest = std_p / "manifest.txt"
                scan_files: list[str] = []
                for pat in ("selfhost/*.sn", "std/*.sn", "tools/sn_sec/*.sn", "scripts/*.py", "scripts/*.ps1", ".github/workflows/*.yml"):
                    scan_files.extend(str(p) for p in sorted(repo.glob(pat)))
                manifest.write_text("\n".join(scan_files) + "\n", encoding="utf-8")
                rs = run_cmd([str(sn_sec_bin), "--list", str(manifest), "--bin", str(snc), "--bin", str(sn_sec_bin)], repo)
                print(f"[ratchet] sn_sec_scan rc={rs.returncode} ({len(scan_files)} files + 2 bins)")
                if rs.returncode != 0:
                    failures.append(f"sn-sec scan reported errors:\n{rs.stdout}")
            rf = run_cmd([sys.executable, str(repo / "scripts" / "sec_fuzz.py"), "--snc", str(snc), "--cases", "25", "--seed", "2026"], repo)
            print(f"[ratchet] sec_fuzz rc={rf.returncode}")
            if rf.returncode != 0:
                failures.append(f"sec_fuzz failed:\n{rf.stdout}\n{rf.stderr}")

    if failures:
        for f in failures:
            print(f"[ratchet] FAIL: {f}")
        return 1
    print("[ratchet] ALL GATES PASSED")
    return 0


if __name__ == "__main__":
    sys.exit(main())
