//! Synapse Lang v5.5.0 플레이그라운드 표준 내장함수 모듈 (`std.provide`, `std.prop`, `std.algebra`, `std.async_rt`)
//! - 0-의존성 순수 Rust `std`, 결정론적 동작 및 샌드박스 용량 상한 준수

use std::collections::HashMap;

use crate::config::{MAX_ALLOC_SLOTS, TRAP_OOM};
use crate::vm::{Value, VmTrap};

#[derive(Debug, Clone)]
struct ProvEnv {
    fs_id: i64,
    clock_ms: i64,
    freed: bool,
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
                let id = self.next_fs_id;
                self.next_fs_id += 1;
                self.memfs.insert(id, HashMap::new());
                Ok(Value::Int(id))
            }
            "memfs_put" => {
                if let Some(fs) = self.memfs.get_mut(&a0) {
                    if fs.len() >= 1024 {
                        return Some(Err(oom(line)));
                    }
                    fs.insert(s1.to_string(), s2.to_string());
                    Ok(Value::Int(1))
                } else {
                    Ok(Value::Int(0))
                }
            }
            "memfs_exists" => {
                let ok = self
                    .memfs
                    .get(&a0)
                    .map_or(false, |fs| fs.contains_key(s1));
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
                self.memfs.remove(&a0);
                Ok(Value::Int(0))
            }
            "prov_new" => {
                if self.provs.len() >= MAX_ALLOC_SLOTS {
                    return Some(Err(oom(line)));
                }
                let id = self.next_prov_id;
                self.next_prov_id += 1;
                self.provs.insert(
                    id,
                    ProvEnv {
                        fs_id: 0,
                        clock_ms: 0,
                        freed: false,
                    },
                );
                Ok(Value::Int(id))
            }
            "prov_derive" => {
                if self.provs.len() >= MAX_ALLOC_SLOTS {
                    return Some(Err(oom(line)));
                }
                let parent = self
                    .provs
                    .get(&a0)
                    .cloned()
                    .unwrap_or(ProvEnv {
                        fs_id: 0,
                        clock_ms: 0,
                        freed: false,
                    });
                let id = self.next_prov_id;
                self.next_prov_id += 1;
                self.provs.insert(
                    id,
                    ProvEnv {
                        fs_id: parent.fs_id,
                        clock_ms: parent.clock_ms,
                        freed: false,
                    },
                );
                Ok(Value::Int(id))
            }
            "prov_set_fs" => {
                if let Some(p) = self.provs.get_mut(&a0) {
                    p.fs_id = a1;
                }
                Ok(Value::Int(0))
            }
            "prov_set_clock_at" => {
                if let Some(p) = self.provs.get_mut(&a0) {
                    p.clock_ms = a1;
                }
                Ok(Value::Int(0))
            }
            "mock_clock_advance" => {
                if let Some(p) = self.provs.get_mut(&a0) {
                    p.clock_ms = p.clock_ms.wrapping_add(a1);
                    Ok(Value::Int(p.clock_ms))
                } else {
                    Ok(Value::Int(0))
                }
            }
            "prov_free" => {
                if let Some(p) = self.provs.get_mut(&a0) {
                    p.freed = true;
                }
                Ok(Value::Int(0))
            }
            "svc_time_ms" => Ok(Value::Int(
                self.provs.get(&a0).map_or(0, |p| p.clock_ms),
            )),
            "svc_fs_exists" => {
                let fs_id = self.provs.get(&a0).map_or(0, |p| p.fs_id);
                let ok = self
                    .memfs
                    .get(&fs_id)
                    .map_or(false, |fs| fs.contains_key(s1));
                Ok(Value::Int(if ok { 1 } else { 0 }))
            }
            "svc_fs_read" => {
                let fs_id = self.provs.get(&a0).map_or(0, |p| p.fs_id);
                let val = self
                    .memfs
                    .get(&fs_id)
                    .and_then(|fs| fs.get(s1))
                    .cloned()
                    .unwrap_or_default();
                Ok(Value::Str(val))
            }

            // ── std.prop: SplitMix64 결정론 PBT ──
            "prop_tape_new" => {
                if self.tapes.len() >= MAX_ALLOC_SLOTS {
                    return Some(Err(oom(line)));
                }
                let id = self.next_tape_id;
                self.next_tape_id += 1;
                self.tapes.insert(id, (a0 as u64).wrapping_add(0x9E37_79B9_7F4A_7C15));
                Ok(Value::Int(id))
            }
            "prop_tape_free" => {
                self.tapes.remove(&a0);
                Ok(Value::Int(0))
            }
            "prop_i64" => {
                let state = self.tapes.entry(a0).or_insert(0x9E37_79B9_7F4A_7C15);
                let r = splitmix64(state);
                let lo = a1.min(a2);
                let hi = a1.max(a2);
                let span = (hi as i128 - lo as i128 + 1).max(1) as u128;
                let v = lo as i128 + (r as u128 % span) as i128;
                Ok(Value::Int(v as i64))
            }
            "prop_cegar_hint" => {
                let pass_v = a0;
                let fail_v = a1;
                Ok(Value::Str(format!("boundary(pass={}, fail={})", pass_v, fail_v)))
            }

            // ── std.async_rt: 구조적 스코프 & 결정론 틱 ──
            "fut_scope_new" => {
                if self.scopes.len() >= MAX_ALLOC_SLOTS {
                    return Some(Err(oom(line)));
                }
                let id = self.next_scope_id;
                self.next_scope_id += 1;
                self.scopes.insert(id, true);
                Ok(Value::Int(id))
            }
            "fut_scope_free" => {
                self.scopes.remove(&a0);
                Ok(Value::Int(0))
            }
            "rt_tick" => {
                self.ticks = self.ticks.wrapping_add(1);
                Ok(Value::Int(self.ticks))
            }

            // ── std.algebra: 0-alloc 8종 통일 대수 (ProjRat / CxQ16 / Z_n / DualQ16 / IvQ16 / GF(2^8)) ──
            "proj_new" => Ok(Value::Int(proj_pack(a0, a1))),
            "proj_num" => Ok(Value::Int((a0 >> 32) as i32 as i64)),
            "proj_den" => Ok(Value::Int((a0 as i32) as i64)),
            "proj_is_inf" => Ok(Value::Int(if (a0 as i32) == 0 && (a0 >> 32) != 0 { 1 } else { 0 })),
            "proj_is_indet" => Ok(Value::Int(if a0 == 0 { 1 } else { 0 })),
            "proj_add" => {
                let (n1, d1) = proj_unpack(a0);
                let (n2, d2) = proj_unpack(a1);
                Ok(Value::Int(proj_pack(n1 * d2 + n2 * d1, d1 * d2)))
            }
            "proj_sub" => {
                let (n1, d1) = proj_unpack(a0);
                let (n2, d2) = proj_unpack(a1);
                Ok(Value::Int(proj_pack(n1 * d2 - n2 * d1, d1 * d2)))
            }
            "proj_mul" => {
                let (n1, d1) = proj_unpack(a0);
                let (n2, d2) = proj_unpack(a1);
                Ok(Value::Int(proj_pack(n1 * n2, d1 * d2)))
            }
            "proj_div" => {
                let (n1, d1) = proj_unpack(a0);
                let (n2, d2) = proj_unpack(a1);
                Ok(Value::Int(proj_pack(n1 * d2, d1 * n2)))
            }
            "proj_inv" => {
                let (n1, d1) = proj_unpack(a0);
                Ok(Value::Int(proj_pack(d1, n1)))
            }
            "cx_new" => Ok(Value::Int(pack_i32_pair(a0, a1))),
            "cx_re" => Ok(Value::Int((a0 >> 32) as i32 as i64)),
            "cx_im" => Ok(Value::Int((a0 as i32) as i64)),
            "cx_add" => {
                let (r1, i1) = unpack_i32_pair(a0);
                let (r2, i2) = unpack_i32_pair(a1);
                Ok(Value::Int(pack_i32_pair(r1 + r2, i1 + i2)))
            }
            "cx_sub" => {
                let (r1, i1) = unpack_i32_pair(a0);
                let (r2, i2) = unpack_i32_pair(a1);
                Ok(Value::Int(pack_i32_pair(r1 - r2, i1 - i2)))
            }
            "cx_mul" => {
                let (r1, i1) = unpack_i32_pair(a0);
                let (r2, i2) = unpack_i32_pair(a1);
                let re = (r1 * r2 - i1 * i2) >> 16;
                let im = (r1 * i2 + i1 * r2) >> 16;
                Ok(Value::Int(pack_i32_pair(re, im)))
            }
            "cx_rot90" => {
                let (r, i) = unpack_i32_pair(a0);
                Ok(Value::Int(pack_i32_pair(-i, r)))
            }
            "mod_norm" => Ok(Value::Int(if a1 <= 0 { 0 } else { a0.rem_euclid(a1) })),
            "mod_add" => Ok(Value::Int(if a2 <= 0 { 0 } else { (a0 + a1).rem_euclid(a2) })),
            "mod_mul" => Ok(Value::Int(if a2 <= 0 {
                0
            } else {
                ((a0 as i128 * a1 as i128).rem_euclid(a2 as i128)) as i64
            })),
            "mod_pow" => Ok(Value::Int(mod_pow_i64(a0, a1, a2))),
            "mod_inv" => Ok(Value::Int(mod_inv_i64(a0, a1))),

            // DualQ16 forward-mode autodiff (a + b*eps)
            "dual_new" => Ok(Value::Int(pack_i32_pair(a0, a1))),
            "dual_var" => Ok(Value::Int(pack_i32_pair(a0, 65536))),
            "dual_val" => Ok(Value::Int((a0 >> 32) as i32 as i64)),
            "dual_der" => Ok(Value::Int((a0 as i32) as i64)),
            "dual_add" => {
                let (v1, d1) = unpack_i32_pair(a0);
                let (v2, d2) = unpack_i32_pair(a1);
                Ok(Value::Int(pack_i32_pair(v1 + v2, d1 + d2)))
            }
            "dual_sub" => {
                let (v1, d1) = unpack_i32_pair(a0);
                let (v2, d2) = unpack_i32_pair(a1);
                Ok(Value::Int(pack_i32_pair(v1 - v2, d1 - d2)))
            }
            "dual_mul" => {
                let (v1, d1) = unpack_i32_pair(a0);
                let (v2, d2) = unpack_i32_pair(a1);
                let val = (v1 * v2) >> 16;
                let der = (d1 * v2 + v1 * d2) >> 16;
                Ok(Value::Int(pack_i32_pair(val, der)))
            }
            "dual_div" => {
                let (v1, d1) = unpack_i32_pair(a0);
                let (v2, d2) = unpack_i32_pair(a1);
                if v2 == 0 {
                    Ok(Value::Int(0))
                } else {
                    let val = (v1 << 16) / v2;
                    let num = (d1 * v2 - v1 * d2) >> 16;
                    let den = (v2 * v2) >> 16;
                    let der = if den == 0 { 0 } else { (num << 16) / den };
                    Ok(Value::Int(pack_i32_pair(val, der)))
                }
            }

            // IvQ16 conservative interval arithmetic [lo, hi]
            "iv_new" => Ok(Value::Int(pack_i32_pair(a0.min(a1), a0.max(a1)))),
            "iv_lo" => Ok(Value::Int((a0 >> 32) as i32 as i64)),
            "iv_hi" => Ok(Value::Int((a0 as i32) as i64)),
            "iv_add" => {
                let (l1, h1) = unpack_i32_pair(a0);
                let (l2, h2) = unpack_i32_pair(a1);
                Ok(Value::Int(pack_i32_pair(l1 + l2, h1 + h2)))
            }
            "iv_sub" => {
                let (l1, h1) = unpack_i32_pair(a0);
                let (l2, h2) = unpack_i32_pair(a1);
                Ok(Value::Int(pack_i32_pair(l1 - h2, h1 - l2)))
            }
            "iv_mul" => {
                let (l1, h1) = unpack_i32_pair(a0);
                let (l2, h2) = unpack_i32_pair(a1);
                let prods = [
                    (l1 * l2) >> 16,
                    (l1 * h2) >> 16,
                    (h1 * l2) >> 16,
                    (h1 * h2) >> 16,
                ];
                let lo = *prods.iter().min().unwrap_or(&0);
                let hi = *prods.iter().max().unwrap_or(&0);
                Ok(Value::Int(pack_i32_pair(lo, hi)))
            }
            "iv_contains" => {
                let (l, h) = unpack_i32_pair(a0);
                Ok(Value::Int(if a1 >= l && a1 <= h { 1 } else { 0 }))
            }
            "iv_width" => {
                let (l, h) = unpack_i32_pair(a0);
                Ok(Value::Int(h - l))
            }

            // GF(2^8) AES / Reed-Solomon Galois Field (0x11B)
            "gf256_add" => Ok(Value::Int((a0 ^ a1) & 0xFF)),
            "gf256_mul" => Ok(Value::Int(gf256_mul((a0 & 0xFF) as u8, (a1 & 0xFF) as u8) as i64)),
            "gf256_pow" => Ok(Value::Int(gf256_pow((a0 & 0xFF) as u8, a1.max(0) as u32) as i64)),
            "gf256_inv" => {
                let x = (a0 & 0xFF) as u8;
                Ok(Value::Int(if x == 0 { 0 } else { gf256_pow(x, 254) as i64 }))
            }
            "gf256_div" => {
                let b = (a1 & 0xFF) as u8;
                if b == 0 {
                    Ok(Value::Int(0))
                } else {
                    Ok(Value::Int(gf256_mul((a0 & 0xFF) as u8, gf256_pow(b, 254)) as i64))
                }
            }
            // std.verify Leveled Lock 스텁 (정적 E89 검증과 연동)
            "lock_new" => Ok(Value::Int(a0.max(1))),
            "lock_free" => Ok(Value::Int(0)),
            "lock_acquire_level" => Ok(Value::Int(1)),
            "lock_release_level" => Ok(Value::Int(1)),
            _ => return None,
        };
        Some(res)
    }
}

fn oom(line: usize) -> VmTrap {
    VmTrap {
        exit_code: TRAP_OOM,
        code: "E_VM_OOM",
        line,
        message: "샌드박스 리소스 슬롯 상한을 초과했습니다.".to_string(),
    }
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn pack_i32_pair(hi: i64, lo: i64) -> i64 {
    (((hi as i32) as u32 as u64) << 32 | ((lo as i32) as u32 as u64)) as i64
}

fn unpack_i32_pair(v: i64) -> (i64, i64) {
    ((v >> 32) as i32 as i64, (v as i32) as i64)
}

fn gcd_i64(mut a: i64, mut b: i64) -> i64 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

fn proj_pack(mut n: i64, mut d: i64) -> i64 {
    if n == 0 && d == 0 {
        return 0;
    }
    if d == 0 {
        return pack_i32_pair(1, 0);
    }
    if n == 0 {
        return pack_i32_pair(0, 1);
    }
    if d < 0 {
        n = -n;
        d = -d;
    }
    let g = gcd_i64(n, d).max(1);
    pack_i32_pair(n / g, d / g)
}

fn proj_unpack(p: i64) -> (i64, i64) {
    unpack_i32_pair(p)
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
