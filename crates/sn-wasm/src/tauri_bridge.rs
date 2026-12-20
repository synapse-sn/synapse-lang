//! Tauri v2 / Svelte / TypeScript 양방향 브릿지 및 최소 권한 정책 자동 생성기 (`sn-wasm/src/tauri_bridge.rs`)

use sn_mir::{escape_json, MirFunction, MirModule, MirTransport, MirType};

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
                && is_cabi_scalar(&f.ret_type)
                && f.params.iter().all(|p| is_cabi_scalar(&p.ty))
        })
        .collect()
}

/// `.sn` 모듈용 Tauri v2 Rust 브릿지(`sn_bridge.rs`)를 생성한다 (외부 크레이트 0개).
pub fn emit_tauri_rust_bridge(module: &MirModule, dll_name: &str) -> String {
    let fns = collect_bridge_fns(module);
    let mut out = String::new();

    out.push_str(&format!(
        "// 자동 생성됨 — Synapse Lang Tauri v2 브릿지 (모듈: {})\n\
         // 외부 크레이트 0개: std::sync::OnceLock + OS 동적 로더만 사용\n\n\
         use std::ffi::{{c_void, CString}};\n\
         use std::sync::OnceLock;\n\n\
         #[allow(dead_code)]\n\
         pub const SN_MODULE_NAME: &str = \"{}\";\n\
         #[allow(dead_code)]\n\
         pub const SN_DLL_NAME: &str = \"{}\";\n\
         #[allow(dead_code)]\n\
         pub const SN_MODULE_SHA256: &str = \"{}\";\n\
         #[allow(dead_code)]\n\
         pub const SN_INTERFACE_SHA256: &str = \"{}\";\n\n",
        module.name,
        escape_json(&module.name),
        escape_json(dll_name),
        escape_json(&module.module_sha256),
        escape_json(&module.interface_sha256),
    ));

    out.push_str(
        "#[cfg(target_os = \"windows\")]\n\
         extern \"system\" {\n\
             fn LoadLibraryA(lp_lib_file_name: *const u8) -> *mut c_void;\n\
             fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;\n\
         }\n\n\
         #[cfg(not(target_os = \"windows\"))]\n\
         extern \"C\" {\n\
             fn dlopen(filename: *const u8, flags: i32) -> *mut c_void;\n\
             fn dlsym(handle: *mut c_void, symbol: *const u8) -> *const c_void;\n\
         }\n\n\
         static SN_DLL_HANDLE: OnceLock<Result<usize, String>> = OnceLock::new();\n\n\
         fn load_sn_handle() -> Result<*mut c_void, String> {\n\
             let cached = SN_DLL_HANDLE.get_or_init(|| {\n\
                 let candidate = std::env::var(\"SN_DLL_PATH\").unwrap_or_else(|_| {\n\
                     if let Ok(exe) = std::env::current_exe() {\n\
                         if let Some(dir) = exe.parent() {\n\
                             let beside = dir.join(SN_DLL_NAME);\n\
                             if beside.is_file() {\n\
                                 return beside.to_string_lossy().into_owned();\n\
                             }\n\
                         }\n\
                     }\n\
                     SN_DLL_NAME.to_string()\n\
                 });\n\
                 let c_path = CString::new(candidate.clone())\n\
                     .map_err(|_| format!(\"잘못된 DLL 경로입니다: {candidate}\"))?;\n\
                 #[cfg(target_os = \"windows\")]\n\
                 let handle = unsafe { LoadLibraryA(c_path.as_ptr().cast::<u8>()) };\n\
                 #[cfg(not(target_os = \"windows\"))]\n\
                 let handle = unsafe { dlopen(c_path.as_ptr().cast::<u8>(), 1) };\n\
                 if handle.is_null() {\n\
                     return Err(format!(\"Synapse 네이티브 DLL 로드 실패: {candidate}\"));\n\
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
