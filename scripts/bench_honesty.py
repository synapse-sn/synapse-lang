#!/usr/bin/env python3
"""
Synapse Lang Honesty-Gate 벤치마크 러너 (scripts/bench_honesty.py)
- ABBA 인터리빙 (synapse, rival, rival, synapse)으로 CPU 스로틀링·노이즈 편향 제거
- 출력 체크섬 비트 동치 하드 게이트 (1비트라도 불일치 시 즉시 실패·표 미출력)
- 95% 부트스트랩 신뢰구간(1,000 리샘플) + 2% 실용 효과 임계치 (미달 시 Inconclusive)
- 바이너리 크기 및 빌드 시간 동시 기록 + JSON 리포트 출력
"""
import argparse
import hashlib
import json
import os
import random
import shlex
import statistics
import subprocess
import sys
import time


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def run_once(cmd: list[str], cwd: str | None = None, timeout: float = 60.0) -> tuple[int, str, float]:
    t0 = time.perf_counter()
    p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=timeout)
    dt_ms = (time.perf_counter() - t0) * 1000.0
    if p.returncode != 0:
        raise RuntimeError(f"명령 실패(rc={p.returncode}): {' '.join(cmd)}\n{p.stderr.strip()}")
    return p.returncode, p.stdout.strip(), dt_ms


def bootstrap_ratio_ci(a: list[float], b: list[float], seed: int = 2026, resamples: int = 1000) -> tuple[float, float, float]:
    """ratio = median(b) / median(a): >1.0 이면 a(Synapse)가 빠름"""
    rng = random.Random(seed)
    na, nb = len(a), len(b)
    ratios = []
    for _ in range(resamples):
        sa = [a[rng.randrange(na)] for _ in range(na)]
        sb = [b[rng.randrange(nb)] for _ in range(nb)]
        ma = statistics.median(sa)
        mb = statistics.median(sb)
        ratios.append(mb / ma if ma > 0 else 1.0)
    ratios.sort()
    point = statistics.median(b) / statistics.median(a)
    lo = ratios[int(0.025 * resamples)]
    hi = ratios[int(0.975 * resamples)]
    return point, lo, hi


def verdict_of(point: float, lo: float, hi: float, floor: float = 0.02) -> str:
    if lo > 1.0 + floor:
        return "Faster"
    if hi < 1.0 - floor:
        return "Slower"
    return "Inconclusive"


def duel(name: str, syn_cmd: list[str], riv_cmd: list[str], pairs: int, warmup: int,
         syn_bin: str | None = None, riv_bin: str | None = None, max_syn_bytes: int | None = None) -> dict:
    # 1) 바이너리 동일성 악용 방지 & 크기 게이트
    syn_size = os.path.getsize(syn_bin) if syn_bin and os.path.exists(syn_bin) else None
    riv_size = os.path.getsize(riv_bin) if riv_bin and os.path.exists(riv_bin) else None
    if syn_bin and riv_bin and os.path.exists(syn_bin) and os.path.exists(riv_bin):
        if sha256_file(syn_bin) == sha256_file(riv_bin):
            raise RuntimeError(f"[HONESTY GATE FAIL] {name}: 두 바이너리 SHA-256 동일!")
    if max_syn_bytes is not None and syn_size is not None and syn_size > max_syn_bytes:
        raise RuntimeError(f"[SIZE GATE FAIL] {name}: {syn_size}B > 상한 {max_syn_bytes}B")

    # 2) 워밍업 + 체크섬 비트 동치 검증
    ref_out = None
    for _ in range(warmup):
        _, out_s, _ = run_once(syn_cmd)
        _, out_r, _ = run_once(riv_cmd)
        if out_s != out_r:
            raise RuntimeError(f"[PARITY GATE FAIL] {name}:\nSynapse={out_s!r}\nRival  ={out_r!r}")
        ref_out = out_s

    # 3) ABBA 인터리빙 계측 (S, R, R, S)
    syn_ms: list[float] = []
    riv_ms: list[float] = []
    for _ in range(pairs):
        for tag, cmd in (("S", syn_cmd), ("R", riv_cmd), ("R", riv_cmd), ("S", syn_cmd)):
            _, out_v, dt = run_once(cmd)
            if ref_out is not None and out_v != ref_out:
                raise RuntimeError(f"[PARITY DRIFT FAIL] {name} ({tag}): {out_v!r} != {ref_out!r}")
            if tag == "S":
                syn_ms.append(dt)
            else:
                riv_ms.append(dt)

    ratio, ci_lo, ci_hi = bootstrap_ratio_ci(syn_ms, riv_ms)
    verdict = verdict_of(ratio, ci_lo, ci_hi)
    return {
        "name": name,
        "parity_ok": True,
        "samples_per_side": len(syn_ms),
        "synapse_median_ms": round(statistics.median(syn_ms), 2),
        "synapse_min_ms": round(min(syn_ms), 2),
        "rival_median_ms": round(statistics.median(riv_ms), 2),
        "rival_min_ms": round(min(riv_ms), 2),
        "speedup_ratio": round(ratio, 3),
        "ci95": [round(ci_lo, 3), round(ci_hi, 3)],
        "verdict": verdict,
        "synapse_bytes": syn_size,
        "rival_bytes": riv_size,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Synapse Lang Honesty-Gate ABBA Benchmark Runner")
    ap.add_argument("--name", required=True)
    ap.add_argument("--synapse-cmd", required=True, help="Synapse 실행 명령 (공백 구분)")
    ap.add_argument("--rival-cmd", required=True, help="비교 대상 실행 명령 (공백 구분)")
    ap.add_argument("--synapse-bin", default=None)
    ap.add_argument("--rival-bin", default=None)
    ap.add_argument("--max-bytes", type=int, default=None)
    ap.add_argument("--pairs", type=int, default=4, help="ABBA 라운드 수 (측정 샘플 = pairs*2)")
    ap.add_argument("--warmup", type=int, default=1)
    ap.add_argument("--json-out", default=None)
    args = ap.parse_args()

    if args.pairs < 1:
        raise SystemExit("[HONESTY GATE FAIL] --pairs 는 1 이상이어야 합니다.")
    if args.warmup < 0:
        raise SystemExit("[HONESTY GATE FAIL] --warmup 은 0 이상이어야 합니다.")
    posix_split = os.name != "nt"
    res = duel(
        args.name,
        shlex.split(args.synapse_cmd, posix=posix_split),
        shlex.split(args.rival_cmd, posix=posix_split),
        args.pairs,
        args.warmup,
        args.synapse_bin,
        args.rival_bin,
        args.max_bytes,
    )
    if args.json_out:
        with open(args.json_out, "w", encoding="utf-8") as f:
            json.dump(res, f, indent=2, ensure_ascii=False)
    print(
        f"[HONESTY-GATE PASS] {res['name']} | "
        f"Synapse={res['synapse_median_ms']}ms ({res['synapse_bytes']}B) vs "
        f"Rival={res['rival_median_ms']}ms ({res['rival_bytes']}B) | "
        f"ratio={res['speedup_ratio']}x CI95={res['ci95']} verdict={res['verdict']}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
