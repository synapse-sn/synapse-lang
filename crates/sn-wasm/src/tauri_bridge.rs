//! Tauri v2 / Svelte / TypeScript 양방향 브릿지 및 최소 권한 정책 자동 생성기 (`sn-wasm/src/tauri_bridge.rs`)

use sn_mir::{escape_json, EffectKind, MirFunction, MirModule, MirTransport, MirType};

/// C-ABI 스칼라 타입인지 판별한다.
fn is_cabi_scalar(ty: &MirType) -> bool {
    matches!(
        ty.unwrap_security(),
        MirType::I32 | MirType::I64 | MirType::U64 | MirType::Bool
    )
}

fn rust_cabi_type(ty: &MirType) -> &'static str {
    match ty.unwrap_security() {
        MirType::I32 => "i32",
        MirType::I64 => "i64",
        MirType::U64 => "u64",
        MirType::Bool => "bool",
        _ => "i64",
    }
}

fn ts_cabi_type(ty: &MirType) -> &'static str {
    match ty.unwrap_security() {
        MirType::Bool => "boolean",
        MirType::I32 | MirType::I64 | MirType::U64 => "number",
        _ => "number",
    }
}

/// Tauri IPC 브릿지로 노출 가능한 공개 스칼라 함수 목록을 추출한다.
fn collect_bridge_fns(module: &MirModule) -> Vec<&MirFunction> {
    module
        .functions
        .iter()
        .filter(|f| {
            f.is_pub
                && f.name != "main"
                && !matches!(f.transport, MirTransport::Ffi(_))
                && !f.effects.iter().any(|e| {
                    matches!(e, EffectKind::Mem | EffectKind::Shell | EffectKind::Ffi)
                })
                && is_cabi_scalar(&f.ret_type)
                && f.params.iter().all(|p| is_cabi_scalar(&p.ty))
        })
        .collect()
}

/// `.sn` 모듈용 Tauri v2 Rust 브릿지(`sn_bridge.rs`)를 생성한다 (하위 호환 래퍼).
pub fn emit_tauri_rust_bridge(module: &MirModule, dll_name: &str) -> String {
    emit_tauri_rust_bridge_with_hash(module, dll_name, "")
}

/// DLL 파일 SHA-256 무결성 검증 및 안전 검색 플래그(`LOAD_LIBRARY_SEARCH_*`)가 포함된 Tauri v2 브릿지를 생성한다.
pub fn emit_tauri_rust_bridge_with_hash(
    module: &MirModule,
    dll_name: &str,
    dll_sha256: &str,
) -> String {
    let fns = collect_bridge_fns(module);
    let mut out = String::new();

    out.push_str(&format!(
        "// 자동 생성됨 — Synapse Lang Tauri v2 보안 브릿지 (모듈: {})\n\
         // 외부 크레이트 0개: SHA-256 무결성 검증 + 절대 경로/안전 검색 플래그 적용\n\n\
         use std::ffi::{{c_void, CString}};\n\
         use std::sync::OnceLock;\n\n\
         #[allow(dead_code)]\n\
         pub const SN_MODULE_NAME: &str = \"{}\";\n\
         #[allow(dead_code)]\n\
         pub const SN_DLL_NAME: &str = \"{}\";\n\
         #[allow(dead_code)]\n\
         pub const SN_DLL_SHA256: &str = \"{}\";\n\
         #[allow(dead_code)]\n\
         pub const SN_MODULE_SHA256: &str = \"{}\";\n\
         #[allow(dead_code)]\n\
         pub const SN_INTERFACE_SHA256: &str = \"{}\";\n\n",
        module.name,
        escape_json(&module.name),
        escape_json(dll_name),
        escape_json(dll_sha256),
        escape_json(&module.module_sha256),
        escape_json(&module.interface_sha256),
    ));

    out.push_str(
        "#[cfg(target_os = \"windows\")]\n\
         extern \"system\" {\n\
             fn LoadLibraryExA(lp_lib_file_name: *const u8, h_file: *mut c_void, dw_flags: u32) -> *mut c_void;\n\
             fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;\n\
         }\n\n\
         #[cfg(target_os = \"windows\")]\n\
         const SN_SAFE_DLL_FLAGS: u32 = 0x0000_0900; // LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32\n\n\
         #[cfg(not(target_os = \"windows\"))]\n\
         extern \"C\" {\n\
             fn dlopen(filename: *const u8, flags: i32) -> *mut c_void;\n\
             fn dlsym(handle: *mut c_void, symbol: *const u8) -> *const c_void;\n\
         }\n\n\
         fn sn_sha256_hex(data: &[u8]) -> String {\n\
             const K: [u32; 64] = [\n\
                 0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,\n\
                 0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,\n\
                 0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,\n\
                 0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,\n\
                 0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,\n\
                 0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,\n\
                 0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,\n\
                 0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2,\n\
             ];\n\
             let mut h: [u32; 8] = [0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19];\n\
             let mut msg = data.to_vec();\n\
             let bit_len = (data.len() as u64).wrapping_mul(8);\n\
             msg.push(0x80);\n\
             while (msg.len() % 64) != 56 { msg.push(0); }\n\
             msg.extend_from_slice(&bit_len.to_be_bytes());\n\
             for chunk in msg.chunks_exact(64) {\n\
                 let mut w = [0u32; 64];\n\
                 for i in 0..16 { w[i] = u32::from_be_bytes([chunk[4*i],chunk[4*i+1],chunk[4*i+2],chunk[4*i+3]]); }\n\
                 for i in 16..64 {\n\
                     let s0 = w[i-15].rotate_right(7) ^ w[i-15].rotate_right(18) ^ (w[i-15] >> 3);\n\
                     let s1 = w[i-2].rotate_right(17) ^ w[i-2].rotate_right(19) ^ (w[i-2] >> 10);\n\
                     w[i] = w[i-16].wrapping_add(s0).wrapping_add(w[i-7]).wrapping_add(s1);\n\
                 }\n\
                 let [mut a,mut b,mut c,mut d,mut e,mut f,mut g,mut hh] = h;\n\
                 for i in 0..64 {\n\
                     let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);\n\
                     let ch = (e & f) ^ ((!e) & g);\n\
                     let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);\n\
                     let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);\n\
                     let maj = (a & b) ^ (a & c) ^ (b & c);\n\
                     let t2 = s0.wrapping_add(maj);\n\
                     hh = g; g = f; f = e; e = d.wrapping_add(t1); d = c; c = b; b = a; a = t1.wrapping_add(t2);\n\
                 }\n\
                 for (slot, delta) in h.iter_mut().zip([a,b,c,d,e,f,g,hh]) { *slot = slot.wrapping_add(delta); }\n\
             }\n\
             let mut out = String::with_capacity(64);\n\
             for word in h { out.push_str(&format!(\"{word:08x}\")); }\n\
             out\n\
         }\n\n\
         static SN_DLL_HANDLE: OnceLock<Result<usize, String>> = OnceLock::new();\n\n\
         fn resolve_dll_path() -> Result<std::path::PathBuf, String> {\n\
             #[cfg(any(debug_assertions, test))]\n\
             if let Ok(env_p) = std::env::var(\"SN_DLL_PATH\") {\n\
                 let p = std::path::PathBuf::from(env_p);\n\
                 return std::fs::canonicalize(&p)\n\
                     .map_err(|_| format!(\"지정된 SN_DLL_PATH를 찾을 수 없습니다: {}\", p.display()));\n\
             }\n\
             let exe = std::env::current_exe()\n\
                 .map_err(|e| format!(\"실행 파일 경로 확인 실패: {e}\"))?;\n\
             let dir = exe.parent().ok_or_else(|| \"실행 파일 상위 디렉토리를 찾을 수 없습니다.\".to_string())?;\n\
             let beside = dir.join(SN_DLL_NAME);\n\
             if !beside.is_file() {\n\
                 return Err(format!(\"신뢰 경로에 네이티브 DLL이 없습니다: {}\", beside.display()));\n\
             }\n\
             std::fs::canonicalize(&beside)\n\
                 .map_err(|e| format!(\"DLL 경로 정규화 실패: {e}\"))\n\
         }\n\n\
         fn load_sn_handle() -> Result<*mut c_void, String> {\n\
             let cached = SN_DLL_HANDLE.get_or_init(|| {\n\
                 let canonical = resolve_dll_path()?;\n\
                 if !SN_DLL_SHA256.is_empty() {\n\
                     let bytes = std::fs::read(&canonical)\n\
                         .map_err(|e| format!(\"DLL 무결성 검사 읽기 실패: {e}\"))?;\n\
                     let actual = sn_sha256_hex(&bytes);\n\
                     if !actual.eq_ignore_ascii_case(SN_DLL_SHA256) {\n\
                         return Err(format!(\n\
                             \"DLL 무결성(SHA-256) 검증 실패로 로드를 차단했습니다 (기대={} / 실제={})\",\n\
                             &SN_DLL_SHA256[..SN_DLL_SHA256.len().min(12)],\n\
                             &actual[..12]\n\
                         ));\n\
                     }\n\
                 }\n\
                 let mut path_str = canonical.to_string_lossy().into_owned();\n\
                 if let Some(stripped) = path_str.strip_prefix(\"\\\\\\\\?\\\\\") {\n\
                     path_str = stripped.to_string();\n\
                 }\n\
                 let c_path = CString::new(path_str.clone())\n\
                     .map_err(|_| format!(\"잘못된 DLL 경로입니다: {path_str}\"))?;\n\
                 #[cfg(target_os = \"windows\")]\n\
                 let handle = unsafe { LoadLibraryExA(c_path.as_ptr().cast::<u8>(), std::ptr::null_mut(), SN_SAFE_DLL_FLAGS) };\n\
                 #[cfg(not(target_os = \"windows\"))]\n\
                 let handle = unsafe { dlopen(c_path.as_ptr().cast::<u8>(), 1) };\n\
                 if handle.is_null() {\n\
                     return Err(format!(\"Synapse 네이티브 DLL 로드 실패: {path_str}\"));\n\
                 }\n\
                 Ok(handle as usize)\n\
             });\n\
             match cached {\n\
                 Ok(addr) => Ok(*addr as *mut c_void),\n\
                 Err(msg) => Err(msg.clone()),\n\
             }\n\
         }\n\n\
         fn load_sn_symbol(name: &str) -> Result<*const c_void, String> {\n\
             let handle = load_sn_handle()?;\n\
             let c_name = CString::new(name)\n\
                 .map_err(|_| format!(\"잘못된 심볼 이름입니다: {name}\"))?;\n\
             #[cfg(target_os = \"windows\")]\n\
             let sym = unsafe { GetProcAddress(handle, c_name.as_ptr().cast::<u8>()) };\n\
             #[cfg(not(target_os = \"windows\"))]\n\
             let sym = unsafe { dlsym(handle, c_name.as_ptr().cast::<u8>()) };\n\
             if sym.is_null() {\n\
                 return Err(format!(\"DLL 내 심볼 '{name}'을 찾을 수 없습니다.\"));\n\
             }\n\
             Ok(sym)\n\
         }\n\n",
    );

    let mut handler_names = Vec::new();
    for f in &fns {
        let cmd_name = format!("sn_{}", f.name);
        handler_names.push(cmd_name.clone());

        let params_sig: Vec<String> = f
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, rust_cabi_type(&p.ty)))
            .collect();
        let param_types: Vec<&str> = f.params.iter().map(|p| rust_cabi_type(&p.ty)).collect();
        let param_names: Vec<&str> = f.params.iter().map(|p| p.name.as_str()).collect();
        let ret_ty = rust_cabi_type(&f.ret_type);

        out.push_str("#[cfg_attr(feature = \"tauri\", tauri::command)]\n");
        out.push_str(&format!(
            "pub fn {cmd_name}({}) -> Result<{ret_ty}, String> {{\n\
                 let sym = load_sn_symbol(\"{}\")?;\n\
                 let func: extern \"C\" fn({}) -> {ret_ty} = unsafe {{ std::mem::transmute(sym) }};\n\
                 Ok(func({}))\n\
             }}\n\n",
            params_sig.join(", "),
            escape_json(&f.name),
            param_types.join(", "),
            param_names.join(", "),
        ));
    }

    out.push_str(&format!(
        "// Tauri v2 등록 예시:\n\
         // .invoke_handler(tauri::generate_handler![{}])\n",
        handler_names.join(", ")
    ));
    out
}

/// Svelte 5 / TypeScript용 Tauri v2 IPC 클라이언트(`sn_ipc.ts`)를 생성한다.
pub fn emit_svelte_ts_client(module: &MirModule) -> String {
    let fns = collect_bridge_fns(module);
    let mut out = String::new();

    out.push_str(&format!(
        "// 자동 생성됨 — Synapse Lang Svelte/TS IPC 클라이언트 (모듈: {})\n\n\
         export const SN_MODULE_NAME = \"{}\";\n\
         export const SN_MODULE_SHA256 = \"{}\";\n\
         export const SN_INTERFACE_SHA256 = \"{}\";\n\n\
         export type SnInvoker = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;\n\n\
         async function defaultTauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {{\n\
           const mod = await import(\"@tauri-apps/api/core\");\n\
           return mod.invoke<T>(cmd, args);\n\
         }}\n\n\
         function formatSnError(cmd: string, err: unknown): Error {{\n\
           const detail = err instanceof Error ? err.message : String(err);\n\
           return new Error(`Synapse IPC 호출 실패 (${{cmd}}): ${{detail}}`);\n\
         }}\n\n\
         /** 테스트 시 목 invoker를 주입할 수 있는 타입 안전 브릿지 클라이언트 */\n\
         export function createSnBridgeClient(invoker: SnInvoker = defaultTauriInvoke) {{\n\
           return {{\n",
        module.name,
        escape_json(&module.name),
        escape_json(&module.module_sha256),
        escape_json(&module.interface_sha256),
    ));

    for f in &fns {
        let cmd_name = format!("sn_{}", f.name);
        let params_ts: Vec<String> = f
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, ts_cabi_type(&p.ty)))
            .collect();
        let args_obj: Vec<String> = f.params.iter().map(|p| p.name.clone()).collect();
        let ret_ts = ts_cabi_type(&f.ret_type);
        let args_lit = if args_obj.is_empty() {
            "{}".to_string()
        } else {
            format!("{{ {} }}", args_obj.join(", "))
        };
        out.push_str(&format!(
            "    async {}({}): Promise<{ret_ts}> {{\n\
               try {{\n\
                 return await invoker<{ret_ts}>(\"{cmd_name}\", {args_lit});\n\
               }} catch (err) {{\n\
                 throw formatSnError(\"{cmd_name}\", err);\n\
               }}\n\
             }},\n",
            f.name,
            params_ts.join(", "),
        ));
    }

    out.push_str(
        "  };\n\
         }\n\n\
         export const snClient = createSnBridgeClient();\n",
    );
    out
}

/// Tauri v2 최소 권한 Capability JSON(`sn-capabilities.json`)을 생성한다.
pub fn emit_tauri_capabilities_json(module: &MirModule) -> String {
    let fns = collect_bridge_fns(module);
    let cmds: Vec<String> = fns
        .iter()
        .map(|f| format!("    \"sn_{}\"", escape_json(&f.name)))
        .collect();
    format!(
        "{{\n\
           \"$schema\": \"../gen/schemas/desktop-schema.json\",\n\
           \"identifier\": \"synapse-{}\",\n\
           \"description\": \"Synapse Lang ({}) 네이티브 브릿지 최소 권한 정책\",\n\
           \"windows\": [\"main\"],\n\
           \"permissions\": [\n\
             \"core:default\"\n\
           ],\n\
           \"synapse_meta\": {{\n\
             \"module\": \"{}\",\n\
             \"module_sha256\": \"{}\",\n\
             \"interface_sha256\": \"{}\",\n\
             \"allowed_commands\": [\n{}\n             ]\n\
           }}\n\
         }}\n",
        escape_json(&module.name),
        escape_json(&module.name),
        escape_json(&module.name),
        escape_json(&module.module_sha256),
        escape_json(&module.interface_sha256),
        cmds.join(",\n"),
    )
}
