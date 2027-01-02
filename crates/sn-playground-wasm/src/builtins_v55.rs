//! Synapse Lang v6.0.0 플레이그라운드 표준 내장함수 모듈 (`std.provide`, `std.prop`, `std.algebra`, `std.async_rt`, `std.verify`)
//! - 0-의존성 순수 Rust `std`, 네이티브 `std/algebra.sn`·`std/provide.sn`·`std/verify.sn`과 100% 패리티 일치
//! - 모든 문자열/맵 할당을 `HEAP_BUDGET`(8 MB) 및 `MAX_ALLOC_SLOTS`에 정밀 회계하고, `i64::MIN`/`MAX` 오버플로우 패닉 0건 보장

use std::collections::HashMap;

use crate::config::{HEAP_BUDGET, MAP_ENTRY_BYTES, MAX_ALLOC_SLOTS, TRAP_OOM, TRAP_UAF};
use crate::vm::{Value, VmTrap};

const CX_Q16_ONE: i64 = 65_536;
const CX_Q16_COS45: i64 = 46_341;
const TROP_INF: i64 = 4_611_686_018_427_387_903; // (1<<62) - 1

#[derive(Debug, Clone)]
struct ProvEnv {
    fs_id: i64,
    clock_ms: i64,
}

#[derive(Debug, Default)]
pub struct V55State {
    memfs: HashMap<i64, HashMap<String, String>>,
    provs: HashMap<i64, ProvEnv>,
    tapes: HashMap<i64, u64>,
    scopes: HashMap<i64, bool>,
    next_fs_id: i64,
    next_prov_id: i64,
    next_tape_id: i64,
    next_scope_id: i64,
    ticks: i64,
}

impl V55State {
    pub fn new() -> Self {
        Self {
            memfs: HashMap::new(),
            provs: HashMap::new(),
            tapes: HashMap::new(),
            scopes: HashMap::new(),
            next_fs_id: 1,
            next_prov_id: 1,
            next_tape_id: 1,
            next_scope_id: 1,
            ticks: 0,
        }
    }

    pub fn try_call(
        &mut self,
        name: &str,
        args: &[Value],
        line: usize,
        live_bytes: &mut usize,
    ) -> Option<Result<Value, VmTrap>> {
        let a0 = args.first().map(Value::as_i64).unwrap_or(0);
        let a1 = args.get(1).map(Value::as_i64).unwrap_or(0);
        let a2 = args.get(2).map(Value::as_i64).unwrap_or(0);
        let s1 = match args.get(1) {
            Some(Value::Str(s)) => s.as_str(),
            _ => "",
        };
        let s2 = match args.get(2) {
            Some(Value::Str(s)) => s.as_str(),
            _ => "",
        };

        let res = match name {
            // ── std.provide: MemFs & MockClock RAII 환경 ──
            "memfs_new" => {
                if self.memfs.len() >= MAX_ALLOC_SLOTS {
                    return Some(Err(oom(line)));
                }
                if let Err(t) = reserve(live_bytes, MAP_ENTRY_BYTES, line) {
                    return Some(Err(t));
                }
                let id = self.next_fs_id;
                self.next_fs_id += 1;
                self.memfs.insert(id, HashMap::new());
                Ok(Value::Int(id))
            }
            "memfs_put" | "memfs_write_cstr" => {
                if let Some(fs) = self.memfs.get_mut(&a0) {
                    let is_existing = fs.contains_key(s1);
                    if !is_existing && fs.len() >= 1024 {
                        return Some(Err(oom(line)));
                    }
                    let old_bytes = fs
                        .get(s1)
                        .map(|v| MAP_ENTRY_BYTES.saturating_add(s1.len()).saturating_add(v.len()))
                        .unwrap_or(0);
                    let new_bytes = MAP_ENTRY_BYTES
                        .saturating_add(s1.len())
                        .saturating_add(s2.len());
                    if new_bytes > old_bytes {
                        if let Err(t) = reserve(live_bytes, new_bytes - old_bytes, line) {
                            return Some(Err(t));
                        }
                    } else {
                        release(live_bytes, old_bytes - new_bytes);
                    }
                    fs.insert(s1.to_string(), s2.to_string());
                    Ok(Value::Int(1))
                } else {
                    Ok(Value::Int(0))
                }
            }
            "memfs_exists" => {
                let ok = self.memfs.get(&a0).is_some_and(|fs| fs.contains_key(s1));
                Ok(Value::Int(if ok { 1 } else { 0 }))
            }
            "memfs_get" => {
                let val = self
                    .memfs
                    .get(&a0)
                    .and_then(|fs| fs.get(s1))
                    .cloned()
                    .unwrap_or_default();
                Ok(Value::Str(val))
            }
            "memfs_free" => {
                if let Some(fs) = self.memfs.remove(&a0) {
                    let mut freed = MAP_ENTRY_BYTES;
                    for (k, v) in fs {
                        freed = freed
                            .saturating_add(MAP_ENTRY_BYTES)
                            .saturating_add(k.len())
                            .saturating_add(v.len());
                    }
                    release(live_bytes, freed);
                }
                Ok(Value::Int(0))
            }
            "prov_new" => {
                if self.provs.len() >= MAX_ALLOC_SLOTS {
                    return Some(Err(oom(line)));
                }
                if let Err(t) = reserve(live_bytes, MAP_ENTRY_BYTES, line) {
                    return Some(Err(t));
                }
                let id = self.next_prov_id;
                self.next_prov_id += 1;
                self.provs.insert(id, ProvEnv { fs_id: 0, clock_ms: 0 });
                Ok(Value::Int(id))
            }
            "prov_derive" => {
                if self.provs.len() >= MAX_ALLOC_SLOTS {
                    return Some(Err(oom(line)));
                }
                let Some(parent) = self.provs.get(&a0).cloned() else {
                    return Some(Err(uaf_prov(line)));
                };
                if let Err(t) = reserve(live_bytes, MAP_ENTRY_BYTES, line) {
                    return Some(Err(t));
                }
                let id = self.next_prov_id;
                self.next_prov_id += 1;
                self.provs.insert(id, parent);
                Ok(Value::Int(id))
            }
            "prov_set_fs" | "prov_set_memfs" => {
                let Some(p) = self.provs.get_mut(&a0) else {
                    return Some(Err(uaf_prov(line)));
                };
                p.fs_id = a1;
                Ok(Value::Int(0))
            }
            "prov_set_clock_at" => {
                let Some(p) = self.provs.get_mut(&a0) else {
                    return Some(Err(uaf_prov(line)));
                };
                p.clock_ms = a1;
                Ok(Value::Int(0))
            }
            "mock_clock_advance" | "clock_mock_advance" => {
                let Some(p) = self.provs.get_mut(&a0) else {
                    return Some(Err(uaf_prov(line)));
                };
                p.clock_ms = p.clock_ms.wrapping_add(a1);
                Ok(Value::Int(p.clock_ms))
            }
            "prov_free" => {
                if self.provs.remove(&a0).is_some() {
                    release(live_bytes, MAP_ENTRY_BYTES);
                }
                Ok(Value::Int(0))
            }
            "svc_time_ms" => {
                let Some(p) = self.provs.get(&a0) else {
                    return Some(Err(uaf_prov(line)));
                };
                Ok(Value::Int(p.clock_ms))
            }
            "svc_fs_exists" => {
                let Some(p) = self.provs.get(&a0) else {
                    return Some(Err(uaf_prov(line)));
                };
                let ok = self
                    .memfs
                    .get(&p.fs_id)
                    .is_some_and(|fs| fs.contains_key(s1));
                Ok(Value::Int(if ok { 1 } else { 0 }))
            }
            "svc_fs_read" => {
                let Some(p) = self.provs.get(&a0) else {
                    return Some(Err(uaf_prov(line)));
                };
                let val = self
                    .memfs
                    .get(&p.fs_id)
                    .and_then(|fs| fs.get(s1))
                    .cloned()
                    .unwrap_or_default();
                if args.len() >= 4 {
                    // 네이티브 4인자 시그니처 `svc_fs_read(env, path, dst, cap)` 호환 (실제 버퍼 복사는 vm.rs에서 수행)
                    return None;
                }
                Ok(Value::Str(val))
            }

            // ── std.prop: SplitMix64 결정론 PBT ──
            "prop_tape_new" => {
                if self.tapes.len() >= MAX_ALLOC_SLOTS {
                    return Some(Err(oom(line)));
                }
                if let Err(t) = reserve(live_bytes, MAP_ENTRY_BYTES, line) {
                    return Some(Err(t));
                }
                let id = self.next_tape_id;
                self.next_tape_id += 1;
                self.tapes
                    .insert(id, (a0 as u64).wrapping_add(0x9E37_79B9_7F4A_7C15));
                Ok(Value::Int(id))
            }
            "prop_tape_free" => {
                if self.tapes.remove(&a0).is_some() {
                    release(live_bytes, MAP_ENTRY_BYTES);
                }
                Ok(Value::Int(0))
            }
            "prop_i64" => {
                if !self.tapes.contains_key(&a0) {
                    if self.tapes.len() >= MAX_ALLOC_SLOTS {
                        return Some(Err(oom(line)));
                    }
                    if let Err(t) = reserve(live_bytes, MAP_ENTRY_BYTES, line) {
                        return Some(Err(t));
                    }
                    self.tapes.insert(a0, 0x9E37_79B9_7F4A_7C15);
                }
                let state = self.tapes.get_mut(&a0).unwrap();
                let r = splitmix64(state);
                let lo = a1.min(a2);
                let hi = a1.max(a2);
                let span = (hi as i128 - lo as i128 + 1).max(1) as u128;
                let v = lo as i128 + (r as u128 % span) as i128;
                Ok(Value::Int(v as i64))
            }
            "prop_cegar_hint" => {
                if args.len() >= 4 {
                    // 네이티브 시그니처 `prop_cegar_hint(near_pass, min_fail, out_buf, cap)` 호환
                    let np = a0;
                    let mf = a1;
                    Ok(Value::Str(format!("boundary(pass={}, fail={})", np, mf)))
                } else {
                    Ok(Value::Str(format!("boundary(pass={}, fail={})", a0, a1)))
                }
            }

            // ── std.async_rt: 구조적 스코프 & 결정론 틱 ──
            "fut_scope_new" => {
                if self.scopes.len() >= MAX_ALLOC_SLOTS {
                    return Some(Err(oom(line)));
                }
                if let Err(t) = reserve(live_bytes, MAP_ENTRY_BYTES, line) {
                    return Some(Err(t));
                }
                let id = self.next_scope_id;
                self.next_scope_id += 1;
                self.scopes.insert(id, true);
                Ok(Value::Int(id))
            }
            "fut_scope_free" => {
                if self.scopes.remove(&a0).is_some() {
                    release(live_bytes, MAP_ENTRY_BYTES);
                }
                Ok(Value::Int(0))
            }
            "rt_tick" => {
                self.ticks = self.ticks.wrapping_add(1);
                Ok(Value::Int(self.ticks))
            }

            // ── std.algebra: 0-alloc 8종 통일 대수 (std/algebra.sn과 100% lo/hi 비트 패킹 일치) ──
            "alg_gcd" => Ok(Value::Int(gcd_i64(a0, a1))),
            "alg_tzcnt" => Ok(Value::Int(alg_tzcnt(a0))),
            "cx_q16_one" => Ok(Value::Int(CX_Q16_ONE)),
            "cx_q16_cos45" => Ok(Value::Int(CX_Q16_COS45)),
            "trop_inf" => Ok(Value::Int(TROP_INF)),

            // 1) ProjRat [N : D] (lo=num, hi=den)
            "proj_inf" => Ok(Value::Int(pack_lo_hi(1, 0))),
            "proj_indet" => Ok(Value::Int(pack_lo_hi(0, 0))),
            "proj_zero" => Ok(Value::Int(pack_lo_hi(0, 1))),
            "proj_new" => Ok(Value::Int(proj_pack(a0, a1))),
            "proj_num" => Ok(Value::Int(unpack_lo(a0))),
            "proj_den" => Ok(Value::Int(unpack_hi(a0))),
            "proj_is_inf" => Ok(Value::Int(if unpack_hi(a0) == 0 && unpack_lo(a0) != 0 { 1 } else { 0 })),
            "proj_is_indet" => Ok(Value::Int(if unpack_hi(a0) == 0 && unpack_lo(a0) == 0 { 1 } else { 0 })),
            "proj_add" => {
                let (n1, d1) = (unpack_lo(a0) as i128, unpack_hi(a0) as i128);
                let (n2, d2) = (unpack_lo(a1) as i128, unpack_hi(a1) as i128);
                if (d1 == 0 && n1 == 0) || (d2 == 0 && n2 == 0) || (d1 == 0 && d2 == 0) {
                    Ok(Value::Int(pack_lo_hi(0, 0)))
                } else {
                    Ok(Value::Int(proj_pack_i128(n1 * d2 + n2 * d1, d1 * d2)))
                }
            }
            "proj_sub" => {
                let (n1, d1) = (unpack_lo(a0) as i128, unpack_hi(a0) as i128);
                let (n2, d2) = (unpack_lo(a1) as i128, unpack_hi(a1) as i128);
                if (d1 == 0 && n1 == 0) || (d2 == 0 && n2 == 0) || (d1 == 0 && d2 == 0) {
                    Ok(Value::Int(pack_lo_hi(0, 0)))
                } else {
                    Ok(Value::Int(proj_pack_i128(n1 * d2 - n2 * d1, d1 * d2)))
                }
            }
            "proj_mul" => {
                let (n1, d1) = (unpack_lo(a0) as i128, unpack_hi(a0) as i128);
                let (n2, d2) = (unpack_lo(a1) as i128, unpack_hi(a1) as i128);
                Ok(Value::Int(proj_pack_i128(n1 * n2, d1 * d2)))
            }
            "proj_div" => {
                let (n1, d1) = (unpack_lo(a0) as i128, unpack_hi(a0) as i128);
                let (n2, d2) = (unpack_lo(a1) as i128, unpack_hi(a1) as i128);
                Ok(Value::Int(proj_pack_i128(n1 * d2, d1 * n2)))
            }
            "proj_inv" => Ok(Value::Int(proj_pack(unpack_hi(a0), unpack_lo(a0)))),
            "proj_eq" => {
                let indet_a = unpack_hi(a0) == 0 && unpack_lo(a0) == 0;
                let indet_b = unpack_hi(a1) == 0 && unpack_lo(a1) == 0;
                Ok(Value::Int(if !indet_a && !indet_b && a0 == a1 { 1 } else { 0 }))
            }

            // 2) CxQ16 (lo=re, hi=im)
            "cx_new" => Ok(Value::Int(pack_lo_hi(a0, a1))),
            "cx_re" => Ok(Value::Int(unpack_lo(a0))),
            "cx_im" => Ok(Value::Int(unpack_hi(a0))),
            "cx_add" => Ok(Value::Int(pack_lo_hi(
                unpack_lo(a0).wrapping_add(unpack_lo(a1)),
                unpack_hi(a0).wrapping_add(unpack_hi(a1)),
            ))),
            "cx_sub" => Ok(Value::Int(pack_lo_hi(
                unpack_lo(a0).wrapping_sub(unpack_lo(a1)),
                unpack_hi(a0).wrapping_sub(unpack_hi(a1)),
            ))),
            "cx_mul" => {
                let (r1, i1) = (unpack_lo(a0) as i128, unpack_hi(a0) as i128);
                let (r2, i2) = (unpack_lo(a1) as i128, unpack_hi(a1) as i128);
                let re = alg_arshift16_i128(r1 * r2 - i1 * i2);
                let im = alg_arshift16_i128(r1 * i2 + i1 * r2);
                Ok(Value::Int(pack_lo_hi(re, im)))
            }
            "cx_conj" => Ok(Value::Int(pack_lo_hi(unpack_lo(a0), unpack_hi(a0).wrapping_neg()))),
            "cx_norm2_q16" => {
                let (r, i) = (unpack_lo(a0) as i128, unpack_hi(a0) as i128);
                Ok(Value::Int(alg_arshift16_i128(r * r + i * i)))
            }
            "cx_rot90" => Ok(Value::Int(pack_lo_hi(unpack_hi(a0).wrapping_neg(), unpack_lo(a0)))),
            "cx_rot45" => {
                let (r1, i1) = (unpack_lo(a0) as i128, unpack_hi(a0) as i128);
                let c = CX_Q16_COS45 as i128;
                let re = alg_arshift16_i128(r1 * c - i1 * c);
                let im = alg_arshift16_i128(r1 * c + i1 * c);
                Ok(Value::Int(pack_lo_hi(re, im)))
            }

            // 3) Z_n 모듈러 환 (i128 오버플로우 안전)
            "mod_norm" => Ok(Value::Int(if a1 <= 0 {
                0
            } else {
                (a0 as i128).rem_euclid(a1 as i128) as i64
            })),
            "mod_add" => Ok(Value::Int(if a2 <= 0 {
                0
            } else {
                ((a0 as i128 + a1 as i128).rem_euclid(a2 as i128)) as i64
            })),
            "mod_sub" => Ok(Value::Int(if a2 <= 0 {
                0
            } else {
                ((a0 as i128 - a1 as i128).rem_euclid(a2 as i128)) as i64
            })),
            "mod_mul" => Ok(Value::Int(if a2 <= 0 {
                0
            } else {
                ((a0 as i128 * a1 as i128).rem_euclid(a2 as i128)) as i64
            })),
            "mod_pow" => Ok(Value::Int(mod_pow_i64(a0, a1, a2))),
            "mod_inv" => Ok(Value::Int(mod_inv_i64(a0, a1))),

            // 4) 트로피컬 Min-Plus 반환 (min, +)
            "trop_add" => Ok(Value::Int(a0.min(a1))),
            "trop_mul" => {
                if a0 >= TROP_INF || a1 >= TROP_INF {
                    Ok(Value::Int(TROP_INF))
                } else {
                    let s = (a0 as i128) + (a1 as i128);
                    Ok(Value::Int(if s >= TROP_INF as i128 { TROP_INF } else { s as i64 }))
                }
            }

            // 5) p-진 초거리 공간
            "padic_val_2" => Ok(Value::Int(alg_tzcnt(a0))),
            "padic_dist_2_exp" => Ok(Value::Int(alg_tzcnt(a0 ^ a1))),
            "padic_val_p" => Ok(Value::Int(padic_val_p(a0, a1))),
            "padic_ultrametric_holds" => {
                let dxy = alg_tzcnt(a0 ^ a1);
                let dyz = alg_tzcnt(a1 ^ a2);
                let dxz = alg_tzcnt(a0 ^ a2);
                Ok(Value::Int(if dxz >= dxy.min(dyz) { 1 } else { 0 }))
            }

            // 6) DualQ16 전방향 자동미분 (lo=val, hi=deriv) — `dual_deriv` 정규 + `dual_der`/`dual_var` 별칭
            "dual_new" => Ok(Value::Int(pack_lo_hi(a0, a1))),
            "dual_var" => Ok(Value::Int(pack_lo_hi(a0, CX_Q16_ONE))),
            "dual_val" => Ok(Value::Int(unpack_lo(a0))),
            "dual_deriv" | "dual_der" => Ok(Value::Int(unpack_hi(a0))),
            "dual_add" => Ok(Value::Int(pack_lo_hi(
                unpack_lo(a0).wrapping_add(unpack_lo(a1)),
                unpack_hi(a0).wrapping_add(unpack_hi(a1)),
            ))),
            "dual_sub" => Ok(Value::Int(pack_lo_hi(
                unpack_lo(a0).wrapping_sub(unpack_lo(a1)),
                unpack_hi(a0).wrapping_sub(unpack_hi(a1)),
            ))),
            "dual_mul" => {
                let (u, du) = (unpack_lo(a0) as i128, unpack_hi(a0) as i128);
                let (v, dv) = (unpack_lo(a1) as i128, unpack_hi(a1) as i128);
                let val = alg_arshift16_i128(u * v);
                let der = alg_arshift16_i128(du * v + u * dv);
                Ok(Value::Int(pack_lo_hi(val, der)))
            }
            "dual_div" => {
                let (u, du) = (unpack_lo(a0) as i128, unpack_hi(a0) as i128);
                let (v, dv) = (unpack_lo(a1) as i128, unpack_hi(a1) as i128);
                if v == 0 {
                    Ok(Value::Int(pack_lo_hi(0, 0)))
                } else {
                    let val = ((u * CX_Q16_ONE as i128) / v) as i64;
                    let v2 = alg_arshift16_i128(v * v) as i128;
                    let der = if v2 == 0 { 0 } else { ((du * v - u * dv) / v2) as i64 };
                    Ok(Value::Int(pack_lo_hi(val, der)))
                }
            }

            // 7) IvQ16 보수적 구간 대수 (lo=lo, hi=hi)
            "iv_new" => Ok(Value::Int(pack_lo_hi(a0.min(a1), a0.max(a1)))),
            "iv_lo" => Ok(Value::Int(unpack_lo(a0))),
            "iv_hi" => Ok(Value::Int(unpack_hi(a0))),
            "iv_add" => Ok(Value::Int(pack_lo_hi(
                unpack_lo(a0).wrapping_add(unpack_lo(a1)),
                unpack_hi(a0).wrapping_add(unpack_hi(a1)),
            ))),
            "iv_sub" => Ok(Value::Int(pack_lo_hi(
                unpack_lo(a0).wrapping_sub(unpack_hi(a1)),
                unpack_hi(a0).wrapping_sub(unpack_lo(a1)),
            ))),
            "iv_mul" => {
                let (l1, h1) = (unpack_lo(a0) as i128, unpack_hi(a0) as i128);
                let (l2, h2) = (unpack_lo(a1) as i128, unpack_hi(a1) as i128);
                let prods = [
                    alg_arshift16_i128(l1 * l2),
                    alg_arshift16_i128(l1 * h2),
                    alg_arshift16_i128(h1 * l2),
                    alg_arshift16_i128(h1 * h2),
                ];
                let lo = *prods.iter().min().unwrap_or(&0);
                let hi = *prods.iter().max().unwrap_or(&0);
                Ok(Value::Int(pack_lo_hi(lo, hi)))
            }
            "iv_contains" => {
                let (l, h) = (unpack_lo(a0), unpack_hi(a0));
                Ok(Value::Int(if a1 >= l && a1 <= h { 1 } else { 0 }))
            }
            "iv_width" => Ok(Value::Int(unpack_hi(a0).wrapping_sub(unpack_lo(a0)))),

            // 8) GF(2^8) AES / Reed-Solomon Galois Field (0x11B)
            "gf256_add" => Ok(Value::Int((a0 ^ a1) & 0xFF)),
            "gf256_mul" => Ok(Value::Int(
                gf256_mul((a0 & 0xFF) as u8, (a1 & 0xFF) as u8) as i64,
            )),
            "gf256_pow" => Ok(Value::Int(
                gf256_pow((a0 & 0xFF) as u8, a1.max(0) as u32) as i64,
            )),
            "gf256_inv" => {
                let x = (a0 & 0xFF) as u8;
                Ok(Value::Int(if x == 0 { 0 } else { gf256_pow(x, 254) as i64 }))
            }
            "gf256_div" => {
                let b = (a1 & 0xFF) as u8;
                if b == 0 {
                    Ok(Value::Int(0))
                } else {
                    Ok(Value::Int(
                        gf256_mul((a0 & 0xFF) as u8, gf256_pow(b, 254)) as i64,
                    ))
                }
            }

            // std.verify Leveled Lock 스텁 (0인자 `lock_new()` 및 구 1인자 호환, 네이티브와 동일하게 level 반환)
            "lock_new" => Ok(Value::Int(if args.is_empty() { 1 } else { a0.max(1) })),
            "lock_free" => Ok(Value::Int(0)),
            "lock_acquire_level" => Ok(Value::Int(a1)),
            "lock_release_level" => Ok(Value::Int(a1)),
            // ── std.f128: 1급 106-bit Double-Double 자유 함수 패리티 ──
            "f128_from_f64" => Ok(f128_val(args.first().map(Value::as_f64_arith).unwrap_or(0.0), 0.0)),
            "f128_from_i64" => Ok(f128_val(a0 as f64, 0.0)),
            "f128_from_parts" => Ok(f128_val(
                args.first().map(Value::as_f64_arith).unwrap_or(0.0),
                args.get(1).map(Value::as_f64_arith).unwrap_or(0.0),
            )),
            "f128_from_str" => {
                let s = match args.first() { Some(Value::Str(x)) => x.as_str(), _ => "0" };
                Ok(f128_parse(s))
            }
            "f128_to_f64" => {
                let (hi, _) = args.first().and_then(f128_extract).unwrap_or((0.0, 0.0));
                Ok(Value::Float(hi))
            }
            "f128_to_str" => {
                let (hi, lo) = args.first().and_then(f128_extract).unwrap_or((0.0, 0.0));
                Ok(Value::Str(f128_format(hi, lo)))
            }
            "f128_pi" => Ok(f128_val(DD_PI_HI, DD_PI_LO)),
            "f128_e" => Ok(f128_val(DD_E_HI, DD_E_LO)),
            "f128_add" => {
                let a = args.first().and_then(f128_extract).unwrap_or((0.0, 0.0));
                let b = args.get(1).and_then(f128_extract).unwrap_or((0.0, 0.0));
                let (h, l) = dd_add(a, b);
                Ok(f128_val(h, l))
            }
            "f128_sub" => {
                let a = args.first().and_then(f128_extract).unwrap_or((0.0, 0.0));
                let b = args.get(1).and_then(f128_extract).unwrap_or((0.0, 0.0));
                let (h, l) = dd_sub(a, b);
                Ok(f128_val(h, l))
            }
            "f128_mul" => {
                let a = args.first().and_then(f128_extract).unwrap_or((0.0, 0.0));
                let b = args.get(1).and_then(f128_extract).unwrap_or((0.0, 0.0));
                let (h, l) = dd_mul(a, b);
                Ok(f128_val(h, l))
            }
            "f128_div" => {
                let a = args.first().and_then(f128_extract).unwrap_or((0.0, 0.0));
                let b = args.get(1).and_then(f128_extract).unwrap_or((1.0, 0.0));
                let (h, l) = dd_div(a, b);
                Ok(f128_val(h, l))
            }
            "f128_neg" => {
                let (h, l) = args.first().and_then(f128_extract).unwrap_or((0.0, 0.0));
                Ok(f128_val(-h, -l))
            }
            "f128_abs" => {
                let (h, l) = dd_abs(args.first().and_then(f128_extract).unwrap_or((0.0, 0.0)));
                Ok(f128_val(h, l))
            }
            "f128_fma" => {
                let a = args.first().and_then(f128_extract).unwrap_or((0.0, 0.0));
                let b = args.get(1).and_then(f128_extract).unwrap_or((0.0, 0.0));
                let c = args.get(2).and_then(f128_extract).unwrap_or((0.0, 0.0));
                let (h, l) = dd_add(dd_mul(a, b), c);
                Ok(f128_val(h, l))
            }
            "f128_sqrt" => {
                let (h, l) = dd_sqrt(args.first().and_then(f128_extract).unwrap_or((0.0, 0.0)));
                Ok(f128_val(h, l))
            }
            "f128_exp" => {
                let (h, l) = dd_exp(args.first().and_then(f128_extract).unwrap_or((0.0, 0.0)));
                Ok(f128_val(h, l))
            }
            "f128_log" | "f128_ln" => {
                let (h, l) = dd_ln(args.first().and_then(f128_extract).unwrap_or((1.0, 0.0)));
                Ok(f128_val(h, l))
            }
            "f128_sin" => {
                let (h, l) = dd_sin(args.first().and_then(f128_extract).unwrap_or((0.0, 0.0)));
                Ok(f128_val(h, l))
            }
            "f128_cos" => {
                let (h, l) = dd_cos(args.first().and_then(f128_extract).unwrap_or((0.0, 0.0)));
                Ok(f128_val(h, l))
            }
            "f128_cmp" => {
                let a = args.first().and_then(f128_extract).unwrap_or((0.0, 0.0));
                let b = args.get(1).and_then(f128_extract).unwrap_or((0.0, 0.0));
                Ok(Value::Int(dd_cmp(a, b)))
            }
            _ => return None,
        };
        Some(res)
    }
}

fn reserve(live_bytes: &mut usize, add: usize, line: usize) -> Result<(), VmTrap> {
    let next = live_bytes
        .checked_add(add)
        .filter(|&n| n <= HEAP_BUDGET)
        .ok_or_else(|| oom(line))?;
    *live_bytes = next;
    Ok(())
}

fn release(live_bytes: &mut usize, sub: usize) {
    *live_bytes = live_bytes.saturating_sub(sub);
}

fn oom(line: usize) -> VmTrap {
    VmTrap {
        exit_code: TRAP_OOM,
        code: "E_VM_OOM",
        line,
        message: "샌드박스 리소스/메모리 예산(8 MB) 상한을 초과했습니다.".to_string(),
    }
}

fn uaf_prov(line: usize) -> VmTrap {
    VmTrap {
        exit_code: TRAP_UAF,
        code: "E_VM_UAF",
        line,
        message: "이미 해제된 `provide` 컨텍스트 핸들에 접근했습니다.".to_string(),
    }
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// `std/algebra.sn`의 `alg_pack_i32x2(lo, hi)`와 동일한 비트 배치: lo=bits[0..31], hi=bits[32..63]
fn pack_lo_hi(lo: i64, hi: i64) -> i64 {
    (((hi as i32) as u32 as u64) << 32 | ((lo as i32) as u32 as u64)) as i64
}

fn unpack_lo(v: i64) -> i64 {
    (v as i32) as i64
}

fn unpack_hi(v: i64) -> i64 {
    ((v >> 32) as i32) as i64
}

/// `std/algebra.sn`의 `alg_arshift16`와 동일한 0-방향 절단 Q16.16 시프트
fn alg_arshift16_i128(v: i128) -> i64 {
    if v >= 0 {
        (v >> 16) as i64
    } else {
        (-((-v) >> 16)) as i64
    }
}

fn alg_tzcnt(x: i64) -> i64 {
    if x == 0 {
        64
    } else {
        (x as u64).trailing_zeros() as i64
    }
}

fn padic_val_p(x_in: i64, p: i64) -> i64 {
    if p <= 1 {
        return 0;
    }
    if x_in == 0 {
        return 64;
    }
    let mut x = x_in.unsigned_abs() as u128;
    let pu = p as u128;
    let mut v = 0i64;
    while x > 0 && x.is_multiple_of(pu) {
        x /= pu;
        v += 1;
    }
    v
}

fn gcd_i64(a: i64, b: i64) -> i64 {
    let mut x = a.unsigned_abs();
    let mut y = b.unsigned_abs();
    while y != 0 {
        let t = x % y;
        x = y;
        y = t;
    }
    (x.min(i64::MAX as u64)) as i64
}

fn gcd_u128(mut x: u128, mut y: u128) -> u128 {
    while y != 0 {
        let t = x % y;
        x = y;
        y = t;
    }
    x
}

fn proj_pack(n: i64, d: i64) -> i64 {
    proj_pack_i128(n as i128, d as i128)
}

fn proj_pack_i128(mut n: i128, mut d: i128) -> i64 {
    if d == 0 {
        return if n == 0 {
            pack_lo_hi(0, 0)
        } else {
            pack_lo_hi(1, 0)
        };
    }
    if n == 0 {
        return pack_lo_hi(0, 1);
    }
    if d < 0 {
        n = -n;
        d = -d;
    }
    let g = gcd_u128(n.unsigned_abs(), d.unsigned_abs()).max(1) as i128;
    n /= g;
    d /= g;
    if n < i32::MIN as i128 || n > i32::MAX as i128 || d > i32::MAX as i128 {
        return pack_lo_hi(0, 0);
    }
    pack_lo_hi(n as i64, d as i64)
}

fn mod_pow_i64(base: i64, mut exp: i64, m: i64) -> i64 {
    if m <= 1 || exp < 0 {
        return 0;
    }
    let mut b = (base as i128).rem_euclid(m as i128);
    let mut acc: i128 = 1;
    let mm = m as i128;
    while exp > 0 {
        if (exp & 1) != 0 {
            acc = (acc * b) % mm;
        }
        b = (b * b) % mm;
        exp >>= 1;
    }
    acc as i64
}

fn mod_inv_i64(a: i64, m: i64) -> i64 {
    if m <= 1 {
        return -1;
    }
    let (mut t, mut new_t) = (0i128, 1i128);
    let (mut r, mut new_r) = (m as i128, (a as i128).rem_euclid(m as i128));
    while new_r != 0 {
        let q = r / new_r;
        let tmp_t = t - q * new_t;
        t = new_t;
        new_t = tmp_t;
        let tmp_r = r - q * new_r;
        r = new_r;
        new_r = tmp_r;
    }
    if r != 1 {
        return -1;
    }
    if t < 0 {
        t += m as i128;
    }
    t as i64
}

fn gf256_mul(mut a: u8, mut b: u8) -> u8 {
    let mut acc = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            acc ^= a;
        }
        let hi = (a & 0x80) != 0;
        a <<= 1;
        if hi {
            a ^= 0x1B;
        }
        b >>= 1;
    }
    acc
}

fn gf256_pow(mut base: u8, mut exp: u32) -> u8 {
    let mut acc = 1u8;
    while exp > 0 {
        if (exp & 1) != 0 {
            acc = gf256_mul(acc, base);
        }
        base = gf256_mul(base, base);
        exp >>= 1;
    }
    acc
}

// ===================== 106-bit Double-Double (`F128`) 내장 엔진 =====================

const DD_PI_HI: f64 = 3.141592653589793115997963468544185161590576171875;
const DD_PI_LO: f64 = 1.2246467991473532071737640294583966046256921246775800637962561268e-16;
const DD_PI_2_HI: f64 = 1.5707963267948965579989817342720925807952880859375;
const DD_PI_2_LO: f64 = 6.123233995736766035868820147291983023128460623387900318981280634e-17;
const DD_E_HI: f64 = 2.718281828459045090795598298427648842334747314453125;
const DD_E_LO: f64 = 1.4456468917292501580346838239411220265864329894513031521801151096e-16;
const DD_LN2_HI: f64 = 0.69314718055994528622676398299518041312694549560546875;
const DD_LN2_LO: f64 = 2.3190468138462995584177713068089626179545495479109717607498168945e-17;

pub fn f128_val(hi: f64, lo: f64) -> Value {
    let mut fields = HashMap::with_capacity(2);
    fields.insert(String::from("hi"), Value::Float(hi));
    fields.insert(String::from("lo"), Value::Float(lo));
    Value::Struct { name: String::from("F128"), fields }
}

pub fn f128_extract(v: &Value) -> Option<(f64, f64)> {
    match v {
        Value::Struct { name, fields } if name == "F128" => {
            let hi = fields.get("hi").map(Value::as_f64_arith).unwrap_or(0.0);
            let lo = fields.get("lo").map(Value::as_f64_arith).unwrap_or(0.0);
            Some((hi, lo))
        }
        Value::Float(f) => Some((*f, 0.0)),
        Value::Int(i) => Some((*i as f64, 0.0)),
        _ => None,
    }
}

#[inline]
pub fn dd_add(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let s1 = a.0 + b.0;
    let v1 = s1 - a.0;
    let s2 = (a.0 - (s1 - v1)) + (b.0 - v1);
    let t1 = a.1 + b.1;
    let v2 = t1 - a.1;
    let t2 = (a.1 - (t1 - v2)) + (b.1 - v2);
    let c = s2 + t1;
    let hi1 = s1 + c;
    let lo1 = (s1 - hi1) + c;
    let lo2 = t2 + lo1;
    let hi = hi1 + lo2;
    let lo = (hi1 - hi) + lo2;
    (hi, lo)
}

#[inline]
pub fn dd_sub(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    dd_add(a, (-b.0, -b.1))
}

#[inline]
pub fn dd_mul(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let p = a.0 * b.0;
    let err = a.0.mul_add(b.0, -p);
    let t = err + a.0.mul_add(b.1, a.1 * b.0);
    let hi = p + t;
    let lo = (p - hi) + t;
    (hi, lo)
}

pub fn dd_div(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (mut bh, mut bl) = b;
    if bh == 0.0 {
        if bl == 0.0 { return (a.0 / 0.0, 0.0); }
        bh = bl;
        bl = 0.0;
    }
    let q1 = a.0 / bh;
    let r1 = dd_sub(a, dd_mul((q1, 0.0), (bh, bl)));
    let q2 = r1.0 / bh;
    let r2 = dd_sub(r1, dd_mul((q2, 0.0), (bh, bl)));
    let q3 = r2.0 / bh;
    let s1 = q1 + q2;
    let qe = ((q1 - s1) + q2) + q3;
    let hi = s1 + qe;
    let lo = (s1 - hi) + qe;
    (hi, lo)
}

pub fn dd_abs(a: (f64, f64)) -> (f64, f64) {
    if a.0 < 0.0 || (a.0 == 0.0 && a.1 < 0.0) { (-a.0, -a.1) } else { a }
}

pub fn dd_cmp(a: (f64, f64), b: (f64, f64)) -> i64 {
    if a.0 < b.0 { -1 } else if a.0 > b.0 { 1 }
    else if a.1 < b.1 { -1 } else if a.1 > b.1 { 1 }
    else { 0 }
}

pub fn dd_sqrt(a: (f64, f64)) -> (f64, f64) {
    if a.0 == 0.0 && a.1 == 0.0 { return (0.0, 0.0); }
    if a.0 < 0.0 { return (f64::NAN, f64::NAN); }
    let x = (a.0.sqrt(), 0.0);
    let q = dd_div(a, x);
    let mut r = dd_mul(dd_add(x, q), (0.5, 0.0));
    let q2 = dd_div(a, r);
    r = dd_mul(dd_add(r, q2), (0.5, 0.0));
    r
}

pub fn dd_exp(a: (f64, f64)) -> (f64, f64) {
    if a.0 > 709.0 { return (f64::INFINITY, 0.0); }
    if a.0 < -745.0 { return (0.0, 0.0); }
    let k = (a.0 / DD_LN2_HI).round();
    let r = dd_sub(a, dd_mul((k, 0.0), (DD_LN2_HI, DD_LN2_LO)));
    let mut term = (1.0, 0.0);
    let mut sum = (1.0, 0.0);
    for n in 1..=28 {
        term = dd_div(dd_mul(term, r), (n as f64, 0.0));
        sum = dd_add(sum, term);
        if term.0.abs() < 1e-34 { break; }
    }
    let scale = 2.0_f64.powi(k as i32);
    (sum.0 * scale, sum.1 * scale)
}

pub fn dd_ln(a: (f64, f64)) -> (f64, f64) {
    if a.0 <= 0.0 { return (f64::NAN, f64::NAN); }
    let mut y = (a.0.ln(), 0.0);
    for _ in 0..3 {
        let ey = dd_exp(y);
        y = dd_add(y, dd_div(dd_sub(a, ey), ey));
    }
    y
}

pub fn dd_sin_cos(a: (f64, f64)) -> ((f64, f64), (f64, f64)) {
    let qf = (a.0 / DD_PI_2_HI).round();
    let q = (qf as i64).rem_euclid(4);
    let r = dd_sub(a, dd_mul((qf, 0.0), (DD_PI_2_HI, DD_PI_2_LO)));
    let r2 = dd_mul(r, r);
    let mut st = r;
    let mut s = r;
    let mut ct = (1.0, 0.0);
    let mut c = (1.0, 0.0);
    for n in 1..=16 {
        let d1 = (2 * n) as f64;
        let d2 = (2 * n + 1) as f64;
        ct = dd_div(dd_mul((-ct.0, -ct.1), r2), ((d1 - 1.0) * d1, 0.0));
        c = dd_add(c, ct);
        st = dd_div(dd_mul((-st.0, -st.1), r2), (d1 * d2, 0.0));
        s = dd_add(s, st);
        if st.0.abs() < 1e-34 && ct.0.abs() < 1e-34 { break; }
    }
    match q {
        0 => (s, c),
        1 => (c, (-s.0, -s.1)),
        2 => ((-s.0, -s.1), (-c.0, -c.1)),
        _ => ((-c.0, -c.1), s),
    }
}

pub fn dd_sin(a: (f64, f64)) -> (f64, f64) { dd_sin_cos(a).0 }
pub fn dd_cos(a: (f64, f64)) -> (f64, f64) { dd_sin_cos(a).1 }

pub fn dd_atan2(y: (f64, f64), x: (f64, f64)) -> (f64, f64) {
    if x.0 == 0.0 && y.0 == 0.0 { return (0.0, 0.0); }
    let mut z = (y.0.atan2(x.0), 0.0);
    let r = dd_sqrt(dd_add(dd_mul(x, x), dd_mul(y, y)));
    for _ in 0..3 {
        let (sz, cz) = dd_sin_cos(z);
        let diff = dd_sub(dd_mul(y, cz), dd_mul(x, sz));
        z = dd_add(z, dd_div(diff, r));
    }
    z
}

fn dd_pow10(mut n: i32) -> (f64, f64) {
    let neg = n < 0;
    if neg { n = -n; }
    let mut base = (10.0, 0.0);
    let mut acc = (1.0, 0.0);
    while n > 0 {
        if (n & 1) != 0 { acc = dd_mul(acc, base); }
        base = dd_mul(base, base);
        n >>= 1;
    }
    if neg { dd_div((1.0, 0.0), acc) } else { acc }
}

pub fn f128_parse(raw: &str) -> Value {
    let s = raw.trim();
    let b = s.as_bytes();
    let (mut i, n) = (0usize, b.len());
    let mut neg = false;
    if i < n && (b[i] == b'-' || b[i] == b'+') {
        neg = b[i] == b'-';
        i += 1;
    }
    let mut acc = (0.0, 0.0);
    let mut frac_digits = 0i32;
    let mut in_frac = false;
    while i < n {
        let ch = b[i];
        if ch == b'_' { i += 1; continue; }
        if ch == b'.' && !in_frac { in_frac = true; i += 1; continue; }
        if ch.is_ascii_digit() {
            acc = dd_add(dd_mul(acc, (10.0, 0.0)), ((ch - b'0') as f64, 0.0));
            if in_frac { frac_digits += 1; }
            i += 1;
            continue;
        }
        break;
    }
    let mut exp10 = -frac_digits;
    if i < n && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        let mut eneg = false;
        if i < n && (b[i] == b'-' || b[i] == b'+') {
            eneg = b[i] == b'-';
            i += 1;
        }
        let mut ev = 0i32;
        while i < n && b[i].is_ascii_digit() {
            ev = ev.saturating_mul(10).saturating_add((b[i] - b'0') as i32);
            i += 1;
        }
        exp10 += if eneg { -ev } else { ev };
    }
    if exp10 != 0 {
        acc = dd_mul(acc, dd_pow10(exp10));
    }
    if neg { acc = (-acc.0, -acc.1); }
    f128_val(acc.0, acc.1)
}

pub fn f128_format(hi: f64, lo: f64) -> String {
    if hi.is_nan() { return String::from("NaN"); }
    if hi.is_infinite() { return String::from(if hi.is_sign_negative() { "-Inf" } else { "Inf" }); }
    if hi == 0.0 && lo == 0.0 { return String::from("0.0"); }
    let mut x = (hi, lo);
    let mut out = String::with_capacity(40);
    if x.0 < 0.0 || (x.0 == 0.0 && x.1 < 0.0) {
        out.push('-');
        x = (-x.0, -x.1);
    }
    let mut exp = (x.0.log10().floor()) as i32;
    let mut scaled = if exp != 0 { dd_mul(x, dd_pow10(-exp)) } else { x };
    while scaled.0 >= 10.0 { scaled = dd_div(scaled, (10.0, 0.0)); exp += 1; }
    while scaled.0 < 1.0 && scaled.0 > 0.0 { scaled = dd_mul(scaled, (10.0, 0.0)); exp -= 1; }
    let mut digits = [0u8; 32];
    for d in &mut digits {
        let mut dig = scaled.0.floor() as i32;
        if dig < 0 { dig = 0; }
        if dig > 9 { dig = 9; }
        *d = dig as u8;
        scaled = dd_mul(dd_sub(scaled, (dig as f64, 0.0)), (10.0, 0.0));
    }
    let mut carry = if digits[31] >= 5 { 1u8 } else { 0u8 };
    for idx in (0..31).rev() {
        let sum = digits[idx] + carry;
        if sum >= 10 { digits[idx] = sum - 10; carry = 1; } else { digits[idx] = sum; carry = 0; break; }
    }
    if carry > 0 {
        for idx in (1..31).rev() { digits[idx] = digits[idx - 1]; }
        digits[0] = 1;
        exp += 1;
    }
    let mut last = 30usize;
    while last > 0 && digits[last] == 0 { last -= 1; }
    if (-4..=15).contains(&exp) {
        if exp >= 0 {
            let int_len = (exp + 1) as usize;
            for idx in 0..int_len {
                out.push((b'0' + if idx <= last { digits[idx] } else { 0 }) as char);
            }
            out.push('.');
            if last >= int_len {
                for &d in &digits[int_len..=last] { out.push((b'0' + d) as char); }
            } else {
                out.push('0');
            }
        } else {
            out.push_str("0.");
            for _ in 0..((-exp - 1) as usize) { out.push('0'); }
            for &d in &digits[..=last] { out.push((b'0' + d) as char); }
        }
    } else {
        out.push((b'0' + digits[0]) as char);
        out.push('.');
        if last >= 1 {
            for &d in &digits[1..=last] { out.push((b'0' + d) as char); }
        } else {
            out.push('0');
        }
        out.push('e');
        if exp >= 0 { out.push('+'); }
        out.push_str(&exp.to_string());
    }
    out
}

pub fn f128_assoc_call(method: &str, args: &[Value]) -> Option<Value> {
    Some(match method {
        "zero" => f128_val(0.0, 0.0),
        "one" => f128_val(1.0, 0.0),
        "pi" => f128_val(DD_PI_HI, DD_PI_LO),
        "tau" => { let (h, l) = dd_mul((2.0, 0.0), (DD_PI_HI, DD_PI_LO)); f128_val(h, l) }
        "e" => f128_val(DD_E_HI, DD_E_LO),
        "ln2" => f128_val(DD_LN2_HI, DD_LN2_LO),
        "from_f64" => f128_val(args.first().map(Value::as_f64_arith).unwrap_or(0.0), 0.0),
        "from_i64" => f128_val(args.first().map(Value::as_i64).unwrap_or(0) as f64, 0.0),
        "from_parts" => f128_val(
            args.first().map(Value::as_f64_arith).unwrap_or(0.0),
            args.get(1).map(Value::as_f64_arith).unwrap_or(0.0),
        ),
        "from_str" => {
            let s = match args.first() { Some(Value::Str(x)) => x.as_str(), _ => "0" };
            f128_parse(s)
        }
        "atan2" => {
            let y = args.first().and_then(f128_extract).unwrap_or((0.0, 0.0));
            let x = args.get(1).and_then(f128_extract).unwrap_or((1.0, 0.0));
            let (h, l) = dd_atan2(y, x);
            f128_val(h, l)
        }
        _ => return None,
    })
}

pub fn f128_method_call(a: (f64, f64), method: &str, args: &[Value]) -> Option<Value> {
    Some(match method {
        "to_f64" => Value::Float(a.0),
        "to_i64" => Value::Int(a.0 as i64),
        "hi" => Value::Float(a.0),
        "lo" => Value::Float(a.1),
        "abs" => { let (h, l) = dd_abs(a); f128_val(h, l) }
        "neg" => f128_val(-a.0, -a.1),
        "recip" => { let (h, l) = dd_div((1.0, 0.0), a); f128_val(h, l) }
        "sqrt" => { let (h, l) = dd_sqrt(a); f128_val(h, l) }
        "exp" => { let (h, l) = dd_exp(a); f128_val(h, l) }
        "log" | "ln" => { let (h, l) = dd_ln(a); f128_val(h, l) }
        "pow" => {
            let b = args.first().and_then(f128_extract).unwrap_or((1.0, 0.0));
            let (h, l) = dd_exp(dd_mul(b, dd_ln(a)));
            f128_val(h, l)
        }
        "sin" => { let (h, l) = dd_sin(a); f128_val(h, l) }
        "cos" => { let (h, l) = dd_cos(a); f128_val(h, l) }
        "tan" => { let (s, c) = dd_sin_cos(a); let (h, l) = dd_div(s, c); f128_val(h, l) }
        "atan" => { let (h, l) = dd_atan2(a, (1.0, 0.0)); f128_val(h, l) }
        "sinh" => {
            let ep = dd_exp(a);
            let em = dd_exp((-a.0, -a.1));
            let (h, l) = dd_mul(dd_sub(ep, em), (0.5, 0.0));
            f128_val(h, l)
        }
        "cosh" => {
            let ep = dd_exp(a);
            let em = dd_exp((-a.0, -a.1));
            let (h, l) = dd_mul(dd_add(ep, em), (0.5, 0.0));
            f128_val(h, l)
        }
        "tanh" => {
            let ep = dd_exp(a);
            let em = dd_exp((-a.0, -a.1));
            let (h, l) = dd_div(dd_sub(ep, em), dd_add(ep, em));
            f128_val(h, l)
        }
        "floor" => {
            let fh = a.0.floor();
            if fh == a.0 { f128_val(fh, a.1.floor()) } else { f128_val(fh, 0.0) }
        }
        "ceil" => {
            let ch = a.0.ceil();
            if ch == a.0 { f128_val(ch, a.1.ceil()) } else { f128_val(ch, 0.0) }
        }
        "fmt" | "to_str" | "display" => Value::Str(f128_format(a.0, a.1)),
        _ => return None,
    })
}
