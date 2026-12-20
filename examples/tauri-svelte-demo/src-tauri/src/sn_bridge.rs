// 자동 생성됨 — Synapse Lang Tauri v2 브릿지 (모듈: tauri_core_demo)
// 외부 크레이트 0개: std::sync::OnceLock + OS 동적 로더만 사용

use std::ffi::{c_void, CString};
use std::sync::OnceLock;

#[allow(dead_code)]
pub const SN_MODULE_NAME: &str = "tauri_core_demo";
#[allow(dead_code)]
pub const SN_DLL_NAME: &str = "tauri_core_demo.dll";
#[allow(dead_code)]
pub const SN_MODULE_SHA256: &str = "cb007e3a1e6caca96d4b69df009e9117efe19d05617905849e83e2371ea7f058";
#[allow(dead_code)]
pub const SN_INTERFACE_SHA256: &str = "7f5fbe5b3ba82e41cd0ce6987f021d5393a526a0243decbdba2ad8c5ac85b32a";

#[cfg(target_os = "windows")]
extern "system" {
fn LoadLibraryA(lp_lib_file_name: *const u8) -> *mut c_void;
fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
}

#[cfg(not(target_os = "windows"))]
extern "C" {
fn dlopen(filename: *const u8, flags: i32) -> *mut c_void;
fn dlsym(handle: *mut c_void, symbol: *const u8) -> *const c_void;
}

static SN_DLL_HANDLE: OnceLock<Result<usize, String>> = OnceLock::new();

fn load_sn_handle() -> Result<*mut c_void, String> {
let cached = SN_DLL_HANDLE.get_or_init(|| {
let candidate = std::env::var("SN_DLL_PATH").unwrap_or_else(|_| {
if let Ok(exe) = std::env::current_exe() {
if let Some(dir) = exe.parent() {
let beside = dir.join(SN_DLL_NAME);
if beside.is_file() {
return beside.to_string_lossy().into_owned();
}
}
}
SN_DLL_NAME.to_string()
});
let c_path = CString::new(candidate.clone())
.map_err(|_| format!("잘못된 DLL 경로입니다: {candidate}"))?;
#[cfg(target_os = "windows")]
let handle = unsafe { LoadLibraryA(c_path.as_ptr().cast::<u8>()) };
#[cfg(not(target_os = "windows"))]
let handle = unsafe { dlopen(c_path.as_ptr().cast::<u8>(), 1) };
if handle.is_null() {
return Err(format!("Synapse 네이티브 DLL 로드 실패: {candidate}"));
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
