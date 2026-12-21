//! Synapse Lang (`.sn` v2.0) 0-Dep WASM32 및 Rust/Tauri FFI 백엔드 (`sn-wasm`)

pub mod rust_ffi;
pub mod tauri_bridge;
pub mod wasm;

pub use rust_ffi::emit_rust_ffi_stub;
pub use tauri_bridge::{
    emit_svelte_ts_client, emit_tauri_capabilities_json, emit_tauri_rust_bridge,
    emit_tauri_rust_bridge_with_hash,
};
pub use wasm::emit_wasm_module;

#[cfg(test)]
mod tests {
    use super::*;
    use sn_mir::{
        EffectKind, MirBinOp, MirFunction, MirModule, MirParam, MirStmt, MirTransport, MirType,
    };

    #[test]
    fn emits_valid_wasm_header_and_rust_ffi_stub() {
        let m = MirModule {
            name: "math_mod".into(),
            uses: vec![],
            policies: vec![],
            structs: vec![],
            functions: vec![
                MirFunction {
                    name: "add_bonus".into(),
                    is_pub: true,
                    params: vec![
                        MirParam { name: "a".into(), ty: MirType::I32 },
                        MirParam { name: "b".into(), ty: MirType::I32 },
                    ],
                    ret_type: MirType::I32,
                    effects: vec![EffectKind::Pure],
                    requires: vec![],
                    ensures: vec![],
                    body: vec![MirStmt::Return(Some(MirStmtExpr::add()))],
                    transport: MirTransport::Wasm,
                    interface_sha256: "i".into(),
                    body_sha256: "b".into(),
                },
                MirFunction {
                    name: "ext_hash".into(),
                    is_pub: false,
                    params: vec![MirParam { name: "ptr".into(), ty: MirType::I64 }],
                    ret_type: MirType::I64,
                    effects: vec![EffectKind::Ffi],
                    requires: vec![],
                    ensures: vec![],
                    body: vec![],
                    transport: MirTransport::Ffi("core".into()),
                    interface_sha256: "i".into(),
                    body_sha256: "b".into(),
                },
            ],
            invariants: vec![],
            wires: vec![],
            assumptions: vec![],
            interface_sha256: "mi".into(),
            body_sha256: "mb".into(),
            module_sha256: "mm".into(),
        };

        let (wasm, exported) = emit_wasm_module(&m).expect("WASM 컴파일 성공");
        assert_eq!(&wasm[0..4], &[0x00, 0x61, 0x73, 0x6d]);
        assert_eq!(exported, vec!["add_bonus"]);

        let stub = emit_rust_ffi_stub(&m);
        assert!(stub.contains("extern \"C\""));
        assert!(stub.contains("pub fn ext_hash(ptr: i64) -> i64;"));
    }

    #[test]
    fn emits_tauri_v2_rust_ts_and_capabilities_bridge() {
        let m = MirModule {
            name: "dash_core".into(),
            uses: vec![],
            policies: vec![],
            structs: vec![],
            functions: vec![MirFunction {
                name: "score_calc".into(),
                is_pub: true,
                params: vec![
                    MirParam { name: "a".into(), ty: MirType::I32 },
                    MirParam { name: "b".into(), ty: MirType::I32 },
                ],
                ret_type: MirType::I32,
                effects: vec![EffectKind::Pure],
                requires: vec![],
                ensures: vec![],
                body: vec![],
                transport: MirTransport::Normal,
                interface_sha256: "i".into(),
                body_sha256: "b".into(),
            }],
            invariants: vec![],
            wires: vec![],
            assumptions: vec![],
            interface_sha256: "iface_hash".into(),
            body_sha256: "body_hash".into(),
            module_sha256: "mod_hash".into(),
        };

        let rs = emit_tauri_rust_bridge_with_hash(&m, "dash_core.dll", "deadbeef0123");
        assert!(rs.contains("pub fn sn_score_calc(a: i32, b: i32) -> Result<i32, String>"));
        assert!(rs.contains("load_sn_symbol(\"score_calc\")"));
        assert!(rs.contains("SN_DLL_NAME: &str = \"dash_core.dll\""));
        assert!(rs.contains("SN_DLL_SHA256: &str = \"deadbeef0123\""));
        assert!(rs.contains("LoadLibraryExA"));
        assert!(rs.contains("sn_sha256_hex"));

        let ts = emit_svelte_ts_client(&m);
        assert!(ts.contains("createSnBridgeClient"));
        assert!(ts.contains("invoker<number>(\"sn_score_calc\", { a, b })"));

        let cap = emit_tauri_capabilities_json(&m);
        assert!(cap.contains("\"identifier\": \"synapse-dash_core\""));
        assert!(cap.contains("\"sn_score_calc\""));
    }

    struct MirStmtExpr;
    impl MirStmtExpr {
        fn add() -> sn_mir::MirExpr {
            sn_mir::MirExpr::Binary(
                MirBinOp::Add,
                Box::new(sn_mir::MirExpr::Var("a".into())),
                Box::new(sn_mir::MirExpr::Var("b".into())),
            )
        }
    }
}
