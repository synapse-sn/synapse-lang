//! 순수 Rust 0-Dep WebAssembly v1 (`\0asm`) 바이너리 에미터
//! - 다중 함수 export, `let`/대입 로컬 변수, `if`/`else`, `while` 루프, 단락 평가(`&&`/`||`),
//!   0 나눗셈 안전 방어, `clamp`/`sanitize_i32` 인라인 클램프를 표준 WASM 바이트로 컴파일한다.

use std::collections::HashMap;

use sn_mir::{MirBinOp, MirExpr, MirFunction, MirModule, MirStmt, MirTransport, MirType, MirUnaryOp};

const WASM_MAGIC: [u8; 4] = [0x00, 0x61, 0x73, 0x6d];
const WASM_VERSION: [u8; 4] = [0x01, 0x00, 0x00, 0x00];

const VAL_I32: u8 = 0x7f;
const VAL_I64: u8 = 0x7e;
const VAL_F64: u8 = 0x7c;
const BLOCK_VOID: u8 = 0x40;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScalarTy {
    I32,
    I64,
    F64,
}

impl ScalarTy {
    fn from_mir(ty: &MirType) -> Self {
        match ty.unwrap_security() {
            MirType::I64 | MirType::U64 => ScalarTy::I64,
            MirType::F64 | MirType::F32 => ScalarTy::F64,
            _ => ScalarTy::I32,
        }
    }

    fn val_byte(self) -> u8 {
        match self {
            ScalarTy::I32 => VAL_I32,
            ScalarTy::I64 => VAL_I64,
            ScalarTy::F64 => VAL_F64,
        }
    }
}

fn encode_u32(mut v: u32, out: &mut Vec<u8>) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
}

fn encode_s32(mut v: i32, out: &mut Vec<u8>) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        let done = (v == 0 && (b & 0x40) == 0) || (v == -1 && (b & 0x40) != 0);
        if !done {
            b |= 0x80;
        }
        out.push(b);
        if done {
            break;
        }
    }
}

fn encode_s64(mut v: i64, out: &mut Vec<u8>) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        let done = (v == 0 && (b & 0x40) == 0) || (v == -1 && (b & 0x40) != 0);
        if !done {
            b |= 0x80;
        }
        out.push(b);
        if done {
            break;
        }
    }
}

fn encode_str(s: &str, out: &mut Vec<u8>) {
    let bytes = s.as_bytes();
    encode_u32(bytes.len() as u32, out);
    out.extend_from_slice(bytes);
}

fn emit_section(id: u8, payload: &[u8], out: &mut Vec<u8>) {
    out.push(id);
    encode_u32(payload.len() as u32, out);
    out.extend_from_slice(payload);
}

struct FnEmitter {
    locals: HashMap<String, (u32, ScalarTy)>,
    extra_locals: Vec<ScalarTy>,
    tmp_i32_a: u32,
    tmp_i32_b: u32,
    tmp_i32_c: u32,
    tmp_i64_a: u32,
    tmp_i64_b: u32,
    fn_indices: HashMap<String, (u32, ScalarTy)>,
    ret_ty: ScalarTy,
    param_count: u32,
}

impl FnEmitter {
    fn new(
        f: &MirFunction,
        fn_indices: &HashMap<String, (u32, ScalarTy)>,
    ) -> Self {
        let mut locals = HashMap::new();
        for (i, p) in f.params.iter().enumerate() {
            locals.insert(p.name.clone(), (i as u32, ScalarTy::from_mir(&p.ty)));
        }
        let base = f.params.len() as u32;
        let extra_locals = vec![
            ScalarTy::I32,
            ScalarTy::I32,
            ScalarTy::I32,
            ScalarTy::I64,
            ScalarTy::I64,
        ];
        let mut em = Self {
            locals,
            extra_locals,
            tmp_i32_a: base,
            tmp_i32_b: base + 1,
            tmp_i32_c: base + 2,
            tmp_i64_a: base + 3,
            tmp_i64_b: base + 4,
            fn_indices: fn_indices.clone(),
            ret_ty: ScalarTy::from_mir(&f.ret_type),
            param_count: base,
        };
        em.collect_let_locals(&f.body);
        em
    }

    fn alloc_local(&mut self, name: &str, ty: ScalarTy) -> u32 {
        if let Some((idx, _)) = self.locals.get(name) {
            return *idx;
        }
        let idx = self.param_count + self.extra_locals.len() as u32;
        self.extra_locals.push(ty);
        self.locals.insert(name.to_string(), (idx, ty));
        idx
    }

    fn collect_let_locals(&mut self, stmts: &[MirStmt]) {
        for st in stmts {
            match st {
                MirStmt::Let { name, ty, .. } => {
                    let st_ty = ty.as_ref().map(ScalarTy::from_mir).unwrap_or(ScalarTy::I32);
                    self.alloc_local(name, st_ty);
                }
                MirStmt::If { then_body, else_body, .. } => {
                    self.collect_let_locals(then_body);
                    self.collect_let_locals(else_body);
                }
                MirStmt::While { body, .. } | MirStmt::UnsafeBlock(body) => {
                    self.collect_let_locals(body);
                }
                _ => {}
            }
        }
    }

    fn infer_ty(&self, expr: &MirExpr) -> ScalarTy {
        match expr {
            MirExpr::Var(n) => self.locals.get(n).map(|x| x.1).unwrap_or(ScalarTy::I32),
            MirExpr::Int(v) if *v > i32::MAX as i64 || *v < i32::MIN as i64 => ScalarTy::I64,
            MirExpr::Float(_) => ScalarTy::F64,
            MirExpr::Bool(_) => ScalarTy::I32,
            MirExpr::Unary(MirUnaryOp::Not, _) => ScalarTy::I32,
            MirExpr::Unary(MirUnaryOp::Neg, inner) => self.infer_ty(inner),
            MirExpr::Binary(op, l, r) => match op {
                MirBinOp::FAdd | MirBinOp::FSub | MirBinOp::FMul | MirBinOp::FDiv => ScalarTy::F64,
                MirBinOp::Eq
                | MirBinOp::Ne
                | MirBinOp::Lt
                | MirBinOp::Le
                | MirBinOp::Gt
                | MirBinOp::Ge
                | MirBinOp::And
                | MirBinOp::Or => ScalarTy::I32,
                _ => {
                    if self.infer_ty(l) == ScalarTy::F64 || self.infer_ty(r) == ScalarTy::F64 {
                        ScalarTy::F64
                    } else if self.infer_ty(l) == ScalarTy::I64 || self.infer_ty(r) == ScalarTy::I64 {
                        ScalarTy::I64
                    } else {
                        ScalarTy::I32
                    }
                }
            },
            MirExpr::Call(name, _) => {
                self.fn_indices.get(name).map(|x| x.1).unwrap_or(ScalarTy::I32)
            }
            MirExpr::OkVal(inner) | MirExpr::Try(inner) => self.infer_ty(inner),
            _ => ScalarTy::I32,
        }
    }

    fn emit_convert(&self, from: ScalarTy, to: ScalarTy, code: &mut Vec<u8>) {
        match (from, to) {
            (ScalarTy::I32, ScalarTy::I64) => code.push(0xac), // i64.extend_i32_s
            (ScalarTy::I64, ScalarTy::I32) => code.push(0xa7), // i32.wrap_i64
            (ScalarTy::I32, ScalarTy::F64) => code.push(0xb7), // f64.convert_i32_s
            (ScalarTy::I64, ScalarTy::F64) => code.push(0xb9), // f64.convert_i64_s
            (ScalarTy::F64, ScalarTy::I32) => code.push(0xaa), // i32.trunc_f64_s
            (ScalarTy::F64, ScalarTy::I64) => code.push(0xb0), // i64.trunc_f64_s
            _ => {}
        }
    }

    fn emit_expr(&mut self, expr: &MirExpr, target: ScalarTy, code: &mut Vec<u8>) -> Result<ScalarTy, String> {
        match expr {
            MirExpr::Int(v) => {
                if target == ScalarTy::F64 {
                    code.push(0x44); // f64.const
                    code.extend_from_slice(&(*v as f64).to_bits().to_le_bytes());
                    Ok(ScalarTy::F64)
                } else if target == ScalarTy::I64 {
                    code.push(0x42); // i64.const
                    encode_s64(*v, code);
                    Ok(ScalarTy::I64)
                } else {
                    code.push(0x41); // i32.const
                    encode_s32(*v as i32, code);
                    Ok(ScalarTy::I32)
                }
            }
            MirExpr::Float(bits) => {
                code.push(0x44); // f64.const
                code.extend_from_slice(&bits.to_le_bytes());
                self.emit_convert(ScalarTy::F64, target, code);
                Ok(target)
            }
            MirExpr::Bool(b) => {
                code.push(0x41);
                encode_s32(if *b { 1 } else { 0 }, code);
                self.emit_convert(ScalarTy::I32, target, code);
                Ok(target)
            }
            MirExpr::Var(name) => {
                let (idx, ty) = self
                    .locals
                    .get(name)
                    .copied()
                    .ok_or_else(|| format!("WASM 코드젠 오류: 알 수 없는 변수 '{name}'입니다."))?;
                code.push(0x20); // local.get
                encode_u32(idx, code);
                self.emit_convert(ty, target, code);
                Ok(target)
            }
            MirExpr::Unary(MirUnaryOp::Neg, inner) => {
                let ty = self.infer_ty(inner);
                if ty == ScalarTy::F64 {
                    self.emit_expr(inner, ScalarTy::F64, code)?;
                    code.push(0x9a); // f64.neg
                } else if ty == ScalarTy::I64 {
                    code.push(0x42);
                    encode_s64(0, code);
                    self.emit_expr(inner, ScalarTy::I64, code)?;
                    code.push(0x7d); // i64.sub
                } else {
                    code.push(0x41);
                    encode_s32(0, code);
                    self.emit_expr(inner, ScalarTy::I32, code)?;
                    code.push(0x6b); // i32.sub
                }
                self.emit_convert(ty, target, code);
                Ok(target)
            }
            MirExpr::Unary(MirUnaryOp::Not, inner) => {
                let ty = self.infer_ty(inner);
                self.emit_expr(inner, ty, code)?;
                code.push(if ty == ScalarTy::I64 { 0x50 } else { 0x45 }); // eqz
                self.emit_convert(ScalarTy::I32, target, code);
                Ok(target)
            }
            MirExpr::Binary(MirBinOp::And, l, r) => {
                self.emit_expr(l, ScalarTy::I32, code)?;
                code.push(0x04);
                code.push(VAL_I32);
                self.emit_expr(r, ScalarTy::I32, code)?;
                code.push(0x45); // eqz
                code.push(0x45); // != 0
                code.push(0x05); // else
                code.push(0x41);
                encode_s32(0, code);
                code.push(0x0b); // end
                self.emit_convert(ScalarTy::I32, target, code);
                Ok(target)
            }
            MirExpr::Binary(MirBinOp::Or, l, r) => {
                self.emit_expr(l, ScalarTy::I32, code)?;
                code.push(0x04);
                code.push(VAL_I32);
                code.push(0x41);
                encode_s32(1, code);
                code.push(0x05); // else
                self.emit_expr(r, ScalarTy::I32, code)?;
                code.push(0x45);
                code.push(0x45);
                code.push(0x0b);
                self.emit_convert(ScalarTy::I32, target, code);
                Ok(target)
            }
            MirExpr::Binary(op, l, r)
                if matches!(op, MirBinOp::FAdd | MirBinOp::FSub | MirBinOp::FMul | MirBinOp::FDiv) =>
            {
                self.emit_expr(l, ScalarTy::F64, code)?;
                self.emit_expr(r, ScalarTy::F64, code)?;
                code.push(match op {
                    MirBinOp::FAdd => 0xa0, // f64.add
                    MirBinOp::FSub => 0xa1, // f64.sub
                    MirBinOp::FMul => 0xa2, // f64.mul
                    MirBinOp::FDiv => 0xa3, // f64.div
                    _ => unreachable!(),
                });
                self.emit_convert(ScalarTy::F64, target, code);
                Ok(target)
            }
            MirExpr::Binary(op, l, r) => {
                let op_ty = if self.infer_ty(l) == ScalarTy::F64 || self.infer_ty(r) == ScalarTy::F64 {
                    ScalarTy::F64
                } else if self.infer_ty(l) == ScalarTy::I64 || self.infer_ty(r) == ScalarTy::I64 {
                    ScalarTy::I64
                } else {
                    ScalarTy::I32
                };
                if op_ty == ScalarTy::F64 {
                    self.emit_expr(l, ScalarTy::F64, code)?;
                    self.emit_expr(r, ScalarTy::F64, code)?;
                    let (opcode, res_ty) = match op {
                        MirBinOp::Eq => (0x61, ScalarTy::I32), // f64.eq
                        MirBinOp::Ne => (0x62, ScalarTy::I32), // f64.ne
                        MirBinOp::Lt => (0x63, ScalarTy::I32), // f64.lt
                        MirBinOp::Gt => (0x64, ScalarTy::I32), // f64.gt
                        MirBinOp::Le => (0x65, ScalarTy::I32), // f64.le
                        MirBinOp::Ge => (0x66, ScalarTy::I32), // f64.ge
                        MirBinOp::Add => (0xa0, ScalarTy::F64),
                        MirBinOp::Sub => (0xa1, ScalarTy::F64),
                        MirBinOp::Mul => (0xa2, ScalarTy::F64),
                        MirBinOp::Div => (0xa3, ScalarTy::F64),
                        _ => return Err(format!("지원하지 않는 WASM f64 이항 연산자입니다: {:?}", op)),
                    };
                    code.push(opcode);
                    self.emit_convert(res_ty, target, code);
                    return Ok(target);
                }
                match op {
                    MirBinOp::Div | MirBinOp::Rem => {
                        // 0 나눗셈 안전 방어 (제수가 0이면 0 반환)
                        self.emit_expr(l, op_ty, code)?;
                        let (ta, tb) = if op_ty == ScalarTy::I64 {
                            (self.tmp_i64_a, self.tmp_i64_b)
                        } else {
                            (self.tmp_i32_a, self.tmp_i32_b)
                        };
                        code.push(0x21);
                        encode_u32(ta, code);
                        self.emit_expr(r, op_ty, code)?;
                        code.push(0x21);
                        encode_u32(tb, code);
                        code.push(0x20);
                        encode_u32(tb, code);
                        code.push(if op_ty == ScalarTy::I64 { 0x50 } else { 0x45 });
                        code.push(0x04);
                        code.push(op_ty.val_byte());
                        if op_ty == ScalarTy::I64 {
                            code.push(0x42);
                            encode_s64(0, code);
                        } else {
                            code.push(0x41);
                            encode_s32(0, code);
                        }
                        code.push(0x05);
                        code.push(0x20);
                        encode_u32(ta, code);
                        code.push(0x20);
                        encode_u32(tb, code);
                        code.push(match (op, op_ty) {
                            (MirBinOp::Div, ScalarTy::I32) => 0x6d, // i32.div_s
                            (MirBinOp::Div, ScalarTy::I64) => 0x7f, // i64.div_s
                            (MirBinOp::Rem, ScalarTy::I32) => 0x6f, // i32.rem_s
                            (MirBinOp::Rem, ScalarTy::I64) => 0x81, // i64.rem_s
                            _ => unreachable!(),
                        });
                        code.push(0x0b);
                        self.emit_convert(op_ty, target, code);
                        Ok(target)
                    }
                    _ => {
                        self.emit_expr(l, op_ty, code)?;
                        self.emit_expr(r, op_ty, code)?;
                        let (opcode, res_ty) = match (op, op_ty) {
                            (MirBinOp::Add, ScalarTy::I32) => (0x6a, ScalarTy::I32),
                            (MirBinOp::Add, ScalarTy::I64) => (0x7c, ScalarTy::I64),
                            (MirBinOp::Sub, ScalarTy::I32) => (0x6b, ScalarTy::I32),
                            (MirBinOp::Sub, ScalarTy::I64) => (0x7d, ScalarTy::I64),
                            (MirBinOp::Mul, ScalarTy::I32) => (0x6c, ScalarTy::I32),
                            (MirBinOp::Mul, ScalarTy::I64) => (0x7e, ScalarTy::I64),
                            (MirBinOp::Eq, ScalarTy::I32) => (0x46, ScalarTy::I32),
                            (MirBinOp::Eq, ScalarTy::I64) => (0x51, ScalarTy::I32),
                            (MirBinOp::Ne, ScalarTy::I32) => (0x47, ScalarTy::I32),
                            (MirBinOp::Ne, ScalarTy::I64) => (0x52, ScalarTy::I32),
                            (MirBinOp::Lt, ScalarTy::I32) => (0x48, ScalarTy::I32),
                            (MirBinOp::Lt, ScalarTy::I64) => (0x53, ScalarTy::I32),
                            (MirBinOp::Le, ScalarTy::I32) => (0x4c, ScalarTy::I32),
                            (MirBinOp::Le, ScalarTy::I64) => (0x57, ScalarTy::I32),
                            (MirBinOp::Gt, ScalarTy::I32) => (0x4a, ScalarTy::I32),
                            (MirBinOp::Gt, ScalarTy::I64) => (0x55, ScalarTy::I32),
                            (MirBinOp::Ge, ScalarTy::I32) => (0x4e, ScalarTy::I32),
                            (MirBinOp::Ge, ScalarTy::I64) => (0x59, ScalarTy::I32),
                            _ => return Err(format!("지원하지 않는 WASM 이항 연산자입니다: {:?}", op)),
                        };
                        code.push(opcode);
                        self.emit_convert(res_ty, target, code);
                        Ok(target)
                    }
                }
            }
            MirExpr::Call(name, args) if (name == "clamp" || name == "sanitize_i32") && args.len() == 3 => {
                // 인라인 clamp(x, lo, hi)
                self.emit_expr(&args[0], ScalarTy::I32, code)?;
                code.push(0x21);
                encode_u32(self.tmp_i32_a, code);
                self.emit_expr(&args[1], ScalarTy::I32, code)?;
                code.push(0x21);
                encode_u32(self.tmp_i32_b, code);
                self.emit_expr(&args[2], ScalarTy::I32, code)?;
                code.push(0x21);
                encode_u32(self.tmp_i32_c, code);

                // if x < lo { lo } else if x > hi { hi } else { x }
                code.push(0x20);
                encode_u32(self.tmp_i32_a, code);
                code.push(0x20);
                encode_u32(self.tmp_i32_b, code);
                code.push(0x48); // lt_s
                code.push(0x04);
                code.push(VAL_I32);
                code.push(0x20);
                encode_u32(self.tmp_i32_b, code);
                code.push(0x05);
                code.push(0x20);
                encode_u32(self.tmp_i32_a, code);
                code.push(0x20);
                encode_u32(self.tmp_i32_c, code);
                code.push(0x4a); // gt_s
                code.push(0x04);
                code.push(VAL_I32);
                code.push(0x20);
                encode_u32(self.tmp_i32_c, code);
                code.push(0x05);
                code.push(0x20);
                encode_u32(self.tmp_i32_a, code);
                code.push(0x0b);
                code.push(0x0b);
                self.emit_convert(ScalarTy::I32, target, code);
                Ok(target)
            }
            MirExpr::Call(name, args) => {
                let (fn_idx, fn_ret) = self
                    .fn_indices
                    .get(name)
                    .copied()
                    .ok_or_else(|| format!("WASM 코드젠 오류: 정의되지 않은 함수 '{name}' 호출입니다."))?;
                for a in args {
                    self.emit_expr(a, ScalarTy::I32, code)?;
                }
                code.push(0x10); // call
                encode_u32(fn_idx, code);
                self.emit_convert(fn_ret, target, code);
                Ok(target)
            }
            MirExpr::OkVal(inner) | MirExpr::Try(inner) => self.emit_expr(inner, target, code),
            MirExpr::ErrVal(_) => {
                code.push(0x41);
                encode_s32(-1, code);
                self.emit_convert(ScalarTy::I32, target, code);
                Ok(target)
            }
            _ => Err("구조체/문자열 표현식은 Phase 4 선형 메모리 백엔드에서 지원됩니다.".to_string()),
        }
    }

    fn emit_stmts(&mut self, stmts: &[MirStmt], code: &mut Vec<u8>) -> Result<(), String> {
        for st in stmts {
            match st {
                MirStmt::Let { name, value, .. } | MirStmt::Assign { name, value } => {
                    let (idx, ty) = self
                        .locals
                        .get(name)
                        .copied()
                        .ok_or_else(|| format!("WASM 로컬 변수 '{name}'를 찾을 수 없습니다."))?;
                    self.emit_expr(value, ty, code)?;
                    code.push(0x21); // local.set
                    encode_u32(idx, code);
                }
                MirStmt::If { cond, then_body, else_body } => {
                    self.emit_expr(cond, ScalarTy::I32, code)?;
                    code.push(0x04);
                    code.push(BLOCK_VOID);
                    self.emit_stmts(then_body, code)?;
                    if !else_body.is_empty() {
                        code.push(0x05);
                        self.emit_stmts(else_body, code)?;
                    }
                    code.push(0x0b);
                }
                MirStmt::While { cond, body, .. } => {
                    // block { loop { br_if(!cond, 1); body; br 0; } }
                    code.push(0x02);
                    code.push(BLOCK_VOID);
                    code.push(0x03);
                    code.push(BLOCK_VOID);
                    self.emit_expr(cond, ScalarTy::I32, code)?;
                    code.push(0x45); // eqz
                    code.push(0x0d); // br_if 1
                    encode_u32(1, code);
                    self.emit_stmts(body, code)?;
                    code.push(0x0c); // br 0
                    encode_u32(0, code);
                    code.push(0x0b); // end loop
                    code.push(0x0b); // end block
                }
                MirStmt::Return(Some(expr)) => {
                    self.emit_expr(expr, self.ret_ty, code)?;
                    code.push(0x0f); // return
                }
                MirStmt::Return(None) => {
                    code.push(0x0f);
                }
                MirStmt::ExprStmt(expr) => {
                    let ty = self.infer_ty(expr);
                    self.emit_expr(expr, ty, code)?;
                    code.push(0x1a); // drop
                }
                MirStmt::Prove(_) | MirStmt::Decreases(_) => {}
                MirStmt::UnsafeBlock(body) => {
                    self.emit_stmts(body, code)?;
                }
                MirStmt::Break => {
                    code.push(0x0c); // br 1 (outer block)
                    encode_u32(1, code);
                }
                MirStmt::Continue => {
                    code.push(0x0c); // br 0 (loop)
                    encode_u32(0, code);
                }
            }
        }
        Ok(())
    }
}

/// 스칼라(`i32`/`i64`/`bool`) 기반의 순수/WASM 함수를 단일 표준 WASM 바이너리로 컴파일한다.
pub fn emit_wasm_module(module: &MirModule) -> Result<(Vec<u8>, Vec<String>), String> {
    let compile_targets: Vec<&MirFunction> = module
        .functions
        .iter()
        .filter(|f| {
            matches!(f.transport, MirTransport::Wasm | MirTransport::Normal)
                && !f.body.is_empty()
                && !matches!(f.ret_type.unwrap_security(), MirType::Struct(_) | MirType::Str)
                && !matches!(f.ret_type, MirType::Result(_, _))
                && f.params
                    .iter()
                    .all(|p| matches!(p.ty.unwrap_security(), MirType::I32 | MirType::I64 | MirType::U64 | MirType::Bool))
        })
        .collect();

    if compile_targets.is_empty() {
        return Err("WASM32로 컴파일 가능한 스칼라 함수가 없습니다.".to_string());
    }

    let mut fn_indices = HashMap::new();
    for (i, f) in compile_targets.iter().enumerate() {
        fn_indices.insert(f.name.clone(), (i as u32, ScalarTy::from_mir(&f.ret_type)));
    }

    // Type section (1)
    let mut type_sec = Vec::new();
    encode_u32(compile_targets.len() as u32, &mut type_sec);
    for f in &compile_targets {
        type_sec.push(0x60); // func type
        encode_u32(f.params.len() as u32, &mut type_sec);
        for p in &f.params {
            type_sec.push(ScalarTy::from_mir(&p.ty).val_byte());
        }
        if f.ret_type == MirType::Void {
            encode_u32(0, &mut type_sec);
        } else {
            encode_u32(1, &mut type_sec);
            type_sec.push(ScalarTy::from_mir(&f.ret_type).val_byte());
        }
    }

    // Function section (3)
    let mut fn_sec = Vec::new();
    encode_u32(compile_targets.len() as u32, &mut fn_sec);
    for i in 0..compile_targets.len() {
        encode_u32(i as u32, &mut fn_sec);
    }

    // Export section (7)
    let mut exp_sec = Vec::new();
    encode_u32(compile_targets.len() as u32, &mut exp_sec);
    let mut exported = Vec::new();
    for (i, f) in compile_targets.iter().enumerate() {
        encode_str(&f.name, &mut exp_sec);
        exp_sec.push(0x00); // func export
        encode_u32(i as u32, &mut exp_sec);
        exported.push(f.name.clone());
    }

    // Code section (10)
    let mut code_sec = Vec::new();
    encode_u32(compile_targets.len() as u32, &mut code_sec);
    for f in &compile_targets {
        let mut emitter = FnEmitter::new(f, &fn_indices);
        let mut body_instrs = Vec::new();
        emitter.emit_stmts(&f.body, &mut body_instrs)?;
        // fallback return value (도달 불가 안전 기본값)
        if f.ret_type == MirType::I64 || f.ret_type == MirType::U64 {
            body_instrs.push(0x42);
            encode_s64(0, &mut body_instrs);
        } else if f.ret_type != MirType::Void {
            body_instrs.push(0x41);
            encode_s32(0, &mut body_instrs);
        }
        body_instrs.push(0x0b); // end func

        let mut fn_body = Vec::new();
        encode_u32(emitter.extra_locals.len() as u32, &mut fn_body);
        for lt in &emitter.extra_locals {
            encode_u32(1, &mut fn_body);
            fn_body.push(lt.val_byte());
        }
        fn_body.extend_from_slice(&body_instrs);

        encode_u32(fn_body.len() as u32, &mut code_sec);
        code_sec.extend_from_slice(&fn_body);
    }

    let mut wasm = Vec::new();
    wasm.extend_from_slice(&WASM_MAGIC);
    wasm.extend_from_slice(&WASM_VERSION);
    emit_section(1, &type_sec, &mut wasm);
    emit_section(3, &fn_sec, &mut wasm);
    emit_section(7, &exp_sec, &mut wasm);
    emit_section(10, &code_sec, &mut wasm);
    Ok((wasm, exported))
}
