// 자동 생성됨 — Synapse Lang Tauri v2 보안 브릿지 (모듈: tauri_core_demo)
// 외부 크레이트 0개: SHA-256 무결성 검증 + 절대 경로/안전 검색 플래그 적용

use std::ffi::{c_void, CString};
use std::sync::OnceLock;

#[allow(dead_code)]
pub const SN_MODULE_NAME: &str = "tauri_core_demo";
#[allow(dead_code)]
pub const SN_DLL_NAME: &str = "tauri_core_demo.dll";
#[allow(dead_code)]
pub const SN_DLL_SHA256: &str = "2a764529c73050fdf252433ef25ded8f75372d35b9060e36b8c73322a4911e88";
#[allow(dead_code)]
pub const SN_MODULE_SHA256: &str = "cb007e3a1e6caca96d4b69df009e9117efe19d05617905849e83e2371ea7f058";
#[allow(dead_code)]
pub const SN_INTERFACE_SHA256: &str = "7f5fbe5b3ba82e41cd0ce6987f021d5393a526a0243decbdba2ad8c5ac85b32a";

#[cfg(target_os = "windows")]
extern "system" {
fn LoadLibraryExA(lp_lib_file_name: *const u8, h_file: *mut c_void, dw_flags: u32) -> *mut c_void;
fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
}

#[cfg(target_os = "windows")]
const SN_SAFE_DLL_FLAGS: u32 = 0x0000_0900; // LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32

#[cfg(not(target_os = "windows"))]
extern "C" {
fn dlopen(filename: *const u8, flags: i32) -> *mut c_void;
fn dlsym(handle: *mut c_void, symbol: *const u8) -> *const c_void;
}

fn sn_sha256_hex(data: &[u8]) -> String {
const K: [u32; 64] = [
0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,
0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,
0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,
0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2,
];
let mut h: [u32; 8] = [0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19];
let mut msg = data.to_vec();
let bit_len = (data.len() as u64).wrapping_mul(8);
msg.push(0x80);
while (msg.len() % 64) != 56 { msg.push(0); }
msg.extend_from_slice(&bit_len.to_be_bytes());
for chunk in msg.chunks_exact(64) {
let mut w = [0u32; 64];
for i in 0..16 { w[i] = u32::from_be_bytes([chunk[4*i],chunk[4*i+1],chunk[4*i+2],chunk[4*i+3]]); }
for i in 16..64 {
let s0 = w[i-15].rotate_right(7) ^ w[i-15].rotate_right(18) ^ (w[i-15] >> 3);
let s1 = w[i-2].rotate_right(17) ^ w[i-2].rotate_right(19) ^ (w[i-2] >> 10);
w[i] = w[i-16].wrapping_add(s0).wrapping_add(w[i-7]).wrapping_add(s1);
}
let [mut a,mut b,mut c,mut d,mut e,mut f,mut g,mut hh] = h;
for i in 0..64 {
let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
let ch = (e & f) ^ ((!e) & g);
let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
let maj = (a & b) ^ (a & c) ^ (b & c);
let t2 = s0.wrapping_add(maj);
hh = g; g = f; f = e; e = d.wrapping_add(t1); d = c; c = b; b = a; a = t1.wrapping_add(t2);
}
for (slot, delta) in h.iter_mut().zip([a,b,c,d,e,f,g,hh]) { *slot = slot.wrapping_add(delta); }
}
let mut out = String::with_capacity(64);
for word in h { out.push_str(&format!("{word:08x}")); }
out
}

static SN_DLL_HANDLE: OnceLock<Result<usize, String>> = OnceLock::new();

fn resolve_dll_path() -> Result<std::path::PathBuf, String> {
#[cfg(any(debug_assertions, test))]
if let Ok(env_p) = std::env::var("SN_DLL_PATH") {
let p = std::path::PathBuf::from(env_p);
return std::fs::canonicalize(&p)
.map_err(|_| format!("지정된 SN_DLL_PATH를 찾을 수 없습니다: {}", p.display()));
}
let exe = std::env::current_exe()
.map_err(|e| format!("실행 파일 경로 확인 실패: {e}"))?;
let dir = exe.parent().ok_or_else(|| "실행 파일 상위 디렉토리를 찾을 수 없습니다.".to_string())?;
let beside = dir.join(SN_DLL_NAME);
if !beside.is_file() {
return Err(format!("신뢰 경로에 네이티브 DLL이 없습니다: {}", beside.display()));
}
std::fs::canonicalize(&beside)
.map_err(|e| format!("DLL 경로 정규화 실패: {e}"))
}

fn load_sn_handle() -> Result<*mut c_void, String> {
let cached = SN_DLL_HANDLE.get_or_init(|| {
let canonical = resolve_dll_path()?;
if !SN_DLL_SHA256.is_empty() {
let bytes = std::fs::read(&canonical)
.map_err(|e| format!("DLL 무결성 검사 읽기 실패: {e}"))?;
let actual = sn_sha256_hex(&bytes);
if !actual.eq_ignore_ascii_case(SN_DLL_SHA256) {
return Err(format!(
"DLL 무결성(SHA-256) 검증 실패로 로드를 차단했습니다 (기대={} / 실제={})",
&SN_DLL_SHA256[..SN_DLL_SHA256.len().min(12)],
&actual[..12]
));
}
}
let mut path_str = canonical.to_string_lossy().into_owned();
if let Some(stripped) = path_str.strip_prefix("\\\\?\\") {
path_str = stripped.to_string();
}
let c_path = CString::new(path_str.clone())
.map_err(|_| format!("잘못된 DLL 경로입니다: {path_str}"))?;
#[cfg(target_os = "windows")]
let handle = unsafe { LoadLibraryExA(c_path.as_ptr().cast::<u8>(), std::ptr::null_mut(), SN_SAFE_DLL_FLAGS) };
#[cfg(not(target_os = "windows"))]
let handle = unsafe { dlopen(c_path.as_ptr().cast::<u8>(), 1) };
if handle.is_null() {
return Err(format!("Synapse 네이티브 DLL 로드 실패: {path_str}"));
}
Ok(handle as usize)
});
match cached {
Ok(addr) => Ok(*addr as *mut c_void),
Err(msg) => Err(msg.clone()),
}
}

fn load_sn_symbol(name: &str) -> Result<*const c_void, String> {
let handle = load_sn_handle()?;
let c_name = CString::new(name)
.map_err(|_| format!("잘못된 심볼 이름입니다: {name}"))?;
#[cfg(target_os = "windows")]
let sym = unsafe { GetProcAddress(handle, c_name.as_ptr().cast::<u8>()) };
#[cfg(not(target_os = "windows"))]
let sym = unsafe { dlsym(handle, c_name.as_ptr().cast::<u8>()) };
if sym.is_null() {
return Err(format!("DLL 내 심볼 '{name}'을 찾을 수 없습니다."));
}
Ok(sym)
}

#[cfg_attr(feature = "tauri", tauri::command)]
pub fn sn_calc_risk_score(base: i32, penalty: i32) -> Result<i32, String> {
let sym = load_sn_symbol("calc_risk_score")?;
let func: extern "C" fn(i32, i32) -> i32 = unsafe { std::mem::transmute(sym) };
Ok(func(base, penalty))
}

#[cfg_attr(feature = "tauri", tauri::command)]
pub fn sn_clamp_quota(used: i64, limit: i64) -> Result<i64, String> {
let sym = load_sn_symbol("clamp_quota")?;
let func: extern "C" fn(i64, i64) -> i64 = unsafe { std::mem::transmute(sym) };
Ok(func(used, limit))
}

#[cfg_attr(feature = "tauri", tauri::command)]
pub fn sn_sum_weights(a: i64, b: i64) -> Result<i64, String> {
let sym = load_sn_symbol("sum_weights")?;
let func: extern "C" fn(i64, i64) -> i64 = unsafe { std::mem::transmute(sym) };
Ok(func(a, b))
}

// Tauri v2 등록 예시:
// .invoke_handler(tauri::generate_handler![sn_calc_risk_score, sn_clamp_quota, sn_sum_weights])
