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
