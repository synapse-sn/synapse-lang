//! Rust `extern "C"` FFI 바인딩 및 `#[tauri::command]` 스텁 자동 생성기

use sn_mir::{MirModule, MirTransport, MirType};

fn to_rust_type(ty: &MirType) -> String {
    match ty.unwrap_security() {
        MirType::I32 => "i32".to_string(),
        MirType::I64 => "i64".to_string(),
        MirType::U64 => "u64".to_string(),
        MirType::F64 => "f64".to_string(),
        MirType::F32 => "f32".to_string(),
        MirType::Bool => "bool".to_string(),
        MirType::Str => "String".to_string(),
        MirType::Void => "()".to_string(),
        MirType::Struct(n) => n.clone(),
        MirType::Ref(inner, mutable) => {
            if *mutable {
                format!("&mut {}", to_rust_type(inner))
            } else {
                format!("&{}", to_rust_type(inner))
            }
        }
        MirType::Result(ok, err) => format!("Result<{}, {}>", to_rust_type(ok), to_rust_type(err)),
        other => other.to_sig(),
    }
}

/// SN-MIR 모듈로부터 Rust C-ABI 바인딩 및 Wire 상수 코드를 생성한다.
pub fn emit_rust_ffi_stub(module: &MirModule) -> String {
    let mut lines = vec![
        format!("// 자동 생성됨 — Synapse Lang (.sn v2.0) 모듈: {}", module.name),
        format!("// module_sha256: {}", module.module_sha256),
        format!("// interface_sha256: {}", module.interface_sha256),
        String::new(),
    ];

    for w in &module.wires {
        let const_name = w.name.to_uppercase().replace('-', "_");
        lines.push(format!("pub const WIRE_{const_name}_FROM: &str = \"{}\";", w.from_topic));
        lines.push(format!("pub const WIRE_{const_name}_TO: &str = \"{}\";", w.to_topic));
        if let Some(ref err_t) = w.on_error {
            lines.push(format!("pub const WIRE_{const_name}_ON_ERROR: &str = \"{err_t}\";"));
        }
    }

    let ffi_fns: Vec<_> = module
        .functions
        .iter()
        .filter(|f| matches!(f.transport, MirTransport::Ffi(_)))
        .collect();
    if !ffi_fns.is_empty() {
        lines.push(String::new());
        lines.push("extern \"C\" {".to_string());
        for f in ffi_fns {
            let ps: Vec<String> = f
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name, to_rust_type(&p.ty)))
                .collect();
            lines.push(format!(
                "    pub fn {}({}) -> {};",
                f.name,
                ps.join(", "),
                to_rust_type(&f.ret_type)
            ));
        }
        lines.push("}".to_string());
    }

    let pub_fns: Vec<_> = module
        .functions
        .iter()
        .filter(|f| f.is_pub && !matches!(f.transport, MirTransport::Ffi(_)))
        .collect();
    if !pub_fns.is_empty() {
        lines.push(String::new());
        lines.push("// Tauri v2 IPC 어댑터 시그니처 후보".to_string());
        for f in pub_fns {
            let ps: Vec<String> = f
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name, to_rust_type(&p.ty)))
                .collect();
            lines.push(format!(
                "// #[tauri::command] pub fn {}({}) -> {}",
                f.name,
                ps.join(", "),
                to_rust_type(&f.ret_type)
            ));
        }
    }

    lines.push(String::new());
    lines.join("\n")
}
