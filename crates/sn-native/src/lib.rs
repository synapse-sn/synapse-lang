//! Synapse Lang (`.sn` v2.0) 순수 Rust 0-Dep 네이티브 x86-64 컴파일러 (`sn-native`)
//! - 외부 링커/LLVM/MSVC 없이 PE32+ (`.exe`/`.dll`) 및 Linux ELF64 바이너리를 직접 방출한다.

pub mod codegen;
pub mod config;
pub mod elf;
pub mod opt;
pub mod pe;
pub mod verify_asm;
pub mod x64;

pub use elf::emit_elf64_exe;
pub use pe::{emit_pe64_dll, emit_pe64_exe};

/// 방출된 네이티브 바이너리 산출물
#[derive(Debug, Clone)]
pub struct NativeArtifact {
    pub bytes: Vec<u8>,
    pub exports: Vec<String>,
    pub entry_rva: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verify_asm::{verify_elf64_artifact, verify_pe64_artifact};
    use crate::x64::{Cond, Reg, X64Buf};
    use sn_mir::{
        EffectKind, MirBinOp, MirExpr, MirFunction, MirModule, MirParam, MirStmt, MirTransport,
        MirType,
    };

    fn sample_module(with_main: bool) -> MirModule {
        let mut functions = vec![
            MirFunction {
                name: "zebra_add".to_string(),
                is_pub: true,
                params: vec![
                    MirParam { name: "a".into(), ty: MirType::I32 },
                    MirParam { name: "b".into(), ty: MirType::I32 },
                ],
                ret_type: MirType::I32,
                effects: vec![EffectKind::Pure],
                requires: vec![],
                ensures: vec![],
                body: vec![MirStmt::Return(Some(MirExpr::Binary(
                    MirBinOp::Add,
                    Box::new(MirExpr::Var("a".into())),
                    Box::new(MirExpr::Var("b".into())),
                )))],
                transport: MirTransport::Normal,
                interface_sha256: String::new(),
                body_sha256: String::new(),
            },
            MirFunction {
                name: "alpha_mul".to_string(),
                is_pub: true,
                params: vec![MirParam { name: "x".into(), ty: MirType::I32 }],
                ret_type: MirType::I32,
                effects: vec![EffectKind::Pure],
                requires: vec![],
                ensures: vec![],
                body: vec![MirStmt::Return(Some(MirExpr::Binary(
                    MirBinOp::Mul,
                    Box::new(MirExpr::Var("x".into())),
                    Box::new(MirExpr::Int(3)),
                )))],
                transport: MirTransport::Normal,
                interface_sha256: String::new(),
                body_sha256: String::new(),
            },
        ];
        if with_main {
            functions.push(MirFunction {
                name: "main".to_string(),
                is_pub: true,
                params: vec![],
                ret_type: MirType::I32,
                effects: vec![EffectKind::Io],
                requires: vec![],
                ensures: vec![],
                body: vec![
                    MirStmt::Let {
                        name: "v".into(),
                        mutable: false,
                        ty: Some(MirType::I32),
                        value: MirExpr::Call(
                            "zebra_add".into(),
                            vec![MirExpr::Int(10), MirExpr::Int(32)],
                        ),
                    },
                    MirStmt::ExprStmt(MirExpr::Call("print_i64".into(), vec![MirExpr::Var("v".into())])),
                    MirStmt::Return(Some(MirExpr::Var("v".into()))),
                ],
                transport: MirTransport::Normal,
                interface_sha256: String::new(),
                body_sha256: String::new(),
            });
        }
        MirModule {
            name: "nat_demo".into(),
            uses: vec![],
            policies: vec![],
            structs: vec![],
            functions,
            invariants: vec![],
            wires: vec![],
            assumptions: vec![],
            interface_sha256: String::new(),
            body_sha256: String::new(),
            module_sha256: String::new(),
        }
    }

    #[test]
    fn x64_encoder_and_label_patch() {
        let mut b = X64Buf::new();
        let lbl = b.new_label();
        b.mov_ri32_sext(Reg::Rax, 42);
        b.movsxd_rr(Reg::Rcx, Reg::Rcx);
        b.cmp_rr(Reg::Rax, Reg::Rcx);
        b.jcc_label(Cond::E, lbl);
        b.xor_rr(Reg::Rax, Reg::Rax);
        b.bind_label(lbl);
        b.ret();
        b.patch_labels().expect("라벨 패치 성공");
        assert!(b.pos() > 10);
        // 마지막 바이트는 ret (0xC3)
        assert_eq!(*b.code.last().unwrap(), 0xC3);
    }

    #[test]
    fn emits_valid_pe64_exe_with_iat() {
        let art = emit_pe64_exe(&sample_module(true)).expect("PE32+ EXE 생성 성공");
        verify_pe64_artifact(&art.bytes, false).expect("PE32+ EXE 검증 통과");
        assert!(art.bytes.windows(12).any(|w| w == b"KERNEL32.dll"));
        assert!(art.bytes.windows(11).any(|w| w == b"ExitProcess"));
        assert!(art.bytes.windows(9).any(|w| w == b"WriteFile"));
    }

    #[test]
    fn emits_valid_pe64_dll_with_sorted_exports() {
        let art = emit_pe64_dll(&sample_module(false)).expect("PE32+ DLL 생성 성공");
        verify_pe64_artifact(&art.bytes, true).expect("PE32+ DLL 검증 통과");
        assert_eq!(art.exports, vec!["alpha_mul", "zebra_add"]);
    }

    #[test]
    fn emits_valid_elf64_exe() {
        let art = emit_elf64_exe(&sample_module(true)).expect("ELF64 생성 성공");
        verify_elf64_artifact(&art.bytes).expect("ELF64 검증 통과");
        assert_eq!(&art.bytes[0..4], &[0x7F, b'E', b'L', b'F']);
    }

    #[test]
    fn exe_requires_main_function_in_korean() {
        let err = emit_pe64_exe(&sample_module(false)).expect_err("main 없으면 실패해야 함");
        assert!(err.contains("main"), "한국어 안내에 main 누락: {err}");
    }

    #[test]
    fn emits_magic_div_mul_for_loop_invariant_divisor() {
        let f_loop = MirFunction {
            name: "main".to_string(),
            is_pub: true,
            params: vec![
                MirParam { name: "n".into(), ty: MirType::I64 },
                MirParam { name: "d".into(), ty: MirType::I64 },
            ],
            ret_type: MirType::I64,
            effects: vec![EffectKind::Pure],
            requires: vec![
                MirExpr::Binary(MirBinOp::Ge, Box::new(MirExpr::Var("n".into())), Box::new(MirExpr::Int(0))),
                MirExpr::Binary(MirBinOp::Gt, Box::new(MirExpr::Var("d".into())), Box::new(MirExpr::Int(0))),
            ],
            ensures: vec![],
            body: vec![
                MirStmt::Let { name: "i".into(), mutable: true, ty: Some(MirType::I64), value: MirExpr::Int(0) },
                MirStmt::Let { name: "acc".into(), mutable: true, ty: Some(MirType::I64), value: MirExpr::Int(0) },
                MirStmt::While {
                    cond: MirExpr::Binary(MirBinOp::Lt, Box::new(MirExpr::Var("i".into())), Box::new(MirExpr::Var("n".into()))),
                    invariant: None,
                    body: vec![
                        MirStmt::Assign {
                            name: "acc".into(),
                            value: MirExpr::Binary(
                                MirBinOp::Add,
                                Box::new(MirExpr::Var("acc".into())),
                                Box::new(MirExpr::Binary(MirBinOp::Div, Box::new(MirExpr::Var("i".into())), Box::new(MirExpr::Var("d".into())))),
                            ),
                        },
                        MirStmt::Assign {
                            name: "i".into(),
                            value: MirExpr::Binary(MirBinOp::Add, Box::new(MirExpr::Var("i".into())), Box::new(MirExpr::Int(1))),
                        },
                    ],
                },
                MirStmt::Return(Some(MirExpr::Var("acc".into()))),
            ],
            transport: MirTransport::Normal,
            interface_sha256: String::new(),
            body_sha256: String::new(),
        };
        let mut m = sample_module(false);
        m.functions = vec![f_loop];
        let art = emit_pe64_exe(&m).expect("매직 곱셈 루프 버저닝 PE32+ 방출 성공");
        verify_pe64_artifact(&art.bytes, false).expect("PE32+ 검증 통과");
        // x86-64 unsigned `mul r64` (0xF7 /4: ModRM 0xE0..0xE7) 존재 확인
        assert!(
            art.bytes.windows(2).any(|w| w[0] == 0xF7 && (0xE0..=0xE7).contains(&w[1])),
            "루프 내 mul r_magic 명령이 방출되지 않았습니다."
        );
    }

    #[test]
    fn pe64_exe_includes_proc_and_dll_ffi_imports() {
        let art = emit_pe64_exe(&sample_module(true)).expect("확장 IAT PE32+ 생성 성공");
        verify_pe64_artifact(&art.bytes, false).expect("PE32+ 검증 통과");
        for sym in [
            "CreateDirectoryA",
            "DeleteFileA",
            "MoveFileExA",
            "CreateProcessA",
            "WaitForSingleObject",
            "GetExitCodeProcess",
            "GetTickCount64",
            "LoadLibraryA",
            "GetProcAddress",
        ] {
            let needle = sym.as_bytes();
            assert!(
                art.bytes.windows(needle.len()).any(|w| w == needle),
                "PE32+ IAT에 심볼 '{sym}'이 누락되었습니다."
            );
        }
    }
}
