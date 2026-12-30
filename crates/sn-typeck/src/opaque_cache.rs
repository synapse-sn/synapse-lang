//! 선언 단위 `opaque` 이중 해시(`body_sha256` + `interface_sha256`) 증분 캐시
//! - 함수 내부 본문만 수정되고 외부 공개 시그니처/계약/효과가 동일하면
//!   `interface_sha256`가 변하지 않아 상위 `use` 호출 모듈의 캐시가 100% 보존된다.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::Path;

use sn_mir::{encode_expr, sha256_hex, MirExpr};
use sn_syntax::{BinOp, EnsuresClause, Expr, FnDecl, Program, Stmt, Transport, UnaryOp};

use crate::config::{CACHE_DIR_NAME, CACHE_FILE_NAME};

#[derive(Debug, Clone)]
pub struct OpaqueCacheEntry {
    pub body_sha256: String,
    pub interface_sha256: String,
    pub uses: Vec<String>,
    pub ok: bool,
}

#[derive(Debug, Default, Clone)]
pub struct OpaqueIncrementalCache {
    pub entries: HashMap<String, OpaqueCacheEntry>,
}

#[derive(Debug, Clone)]
pub struct ModuleInput {
    pub name: String,
    pub source: String,
    pub program: Program,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncrementalPlan {
    /// 재검사가 필요한 모듈 이름 목록
    pub recheck: HashSet<String>,
    /// 캐시 적중으로 스킵된 모듈 이름 목록
    pub cached_hits: HashSet<String>,
    /// 본문만 수정되어 상위 호출자를 무효화하지 않은 모듈 목록 (Opaque 적중)
    pub opaque_contained: HashSet<String>,
}

pub fn normalize_rel_key(path: &str) -> String {
    path.replace('\\', "/")
}

/// AST의 외부 공개 인터페이스만 정규화해 `interface_sha256`를 계산한다.
/// (비공개 함수 본문·공개 함수 본문·주석·공백 변경은 해시에 영향을 주지 않음)
pub fn compute_program_interface_sha256(prog: &Program) -> String {
    let mut lines: Vec<String> = Vec::new();
    for u in &prog.uses {
        lines.push(format!("USE:{u}"));
    }
    for p in &prog.policies {
        lines.push(format!(
            "POL:{}:{:?}:{:?}:{:?}:{:?}",
            p.name, p.taint_denies, p.allowed_caps, p.denied_caps, p.quotas
        ));
    }
    for s in &prog.structs {
        if !s.is_pub {
            continue;
        }
        let fs: Vec<String> = s
            .fields
            .iter()
            .map(|(n, t)| format!("{n}:{}", t.to_sig()))
            .collect();
        let inv = s
            .invariant
            .as_ref()
            .map(|e| encode_expr(&ast_expr_to_mir_preview(e)))
            .unwrap_or_default();
        lines.push(format!("STR:{}:{}:{}", s.name, fs.join(","), inv));
    }
    for f in &prog.functions {
        // 비공개 일반 함수는 외부 인터페이스에 노출하지 않음 (Opaque)
        if !f.is_pub && !f.is_native {
            continue;
        }
        lines.push(format!("FN_SIG:{}", fn_interface_signature(f)));
    }
    for inv in &prog.invariants {
        lines.push(format!(
            "INV:{}:{}:{}",
            inv.name,
            inv.severity,
            encode_expr(&ast_expr_to_mir_preview(&inv.require_expr))
        ));
    }
    for w in &prog.wires {
        lines.push(format!(
            "WIR:{}:{}:{}:{:?}:{:?}:{:?}:{}",
            w.name, w.from_topic, w.taint_level, w.guard_policy, w.sanitize_fn, w.check_inv, w.to_topic
        ));
    }
    lines.sort();
    sha256_hex(lines.join("\n").as_bytes())
}

pub fn compute_fn_interface_sha256(f: &FnDecl) -> String {
    sha256_hex(fn_interface_signature(f).as_bytes())
}

pub fn compute_fn_body_sha256(f: &FnDecl) -> String {
    let mut parts = Vec::new();
    for s in &f.body {
        parts.push(stmt_preview(s));
    }
    sha256_hex(parts.join(";").as_bytes())
}

fn fn_interface_signature(f: &FnDecl) -> String {
    let ps: Vec<String> = f
        .params
        .iter()
        .map(|p| format!("{}:{}", p.name, p.ty.to_sig()))
        .collect();
    let effs = f
        .effects
        .as_ref()
        .map(|v| v.join(","))
        .unwrap_or_else(|| if matches!(f.transport, Transport::Ffi(_)) { "ffi".to_string() } else { "pure".to_string() });
    let reqs: Vec<String> = f
        .requires
        .iter()
        .map(|e| encode_expr(&ast_expr_to_mir_preview(e)))
        .collect();
    let enss: Vec<String> = f
        .ensures
        .iter()
        .map(ensures_sig)
        .collect();
    format!(
        "{}|pub={}|nat={}|tot={}|np={}|({})->{}|eff={}|req=[{}]|ens=[{}]|tr={:?}",
        f.name,
        f.is_pub,
        f.is_native,
        f.is_total,
        f.never_panics,
        ps.join(","),
        f.ret_type.to_sig(),
        effs,
        reqs.join(","),
        enss.join(","),
        f.transport
    )
}

fn ensures_sig(e: &EnsuresClause) -> String {
    format!(
        "{}=>{}",
        e.ok_binder.as_deref().unwrap_or(""),
        encode_expr(&ast_expr_to_mir_preview(&e.expr))
    )
}

fn stmt_preview(st: &Stmt) -> String {
    match st {
        Stmt::Let { name, mutable, ty, value, .. } => format!(
            "let:{}:{}:{}:{}",
            name,
            mutable,
            ty.as_ref().map(|t| t.to_sig()).unwrap_or_default(),
            encode_expr(&ast_expr_to_mir_preview(value))
        ),
        Stmt::Assign { name, value, .. } => {
            format!("asg:{}:{}", name, encode_expr(&ast_expr_to_mir_preview(value)))
        }
        Stmt::If { cond, then_body, else_body, .. } => format!(
            "if:{}:[{}]:[{}]",
            encode_expr(&ast_expr_to_mir_preview(cond)),
            then_body.iter().map(stmt_preview).collect::<Vec<_>>().join(","),
            else_body.iter().map(stmt_preview).collect::<Vec<_>>().join(","),
        ),
        Stmt::While { cond, invariant, body, .. } => format!(
            "whl:{}:{}:[{}]",
            encode_expr(&ast_expr_to_mir_preview(cond)),
            invariant.as_ref().map(|e| encode_expr(&ast_expr_to_mir_preview(e))).unwrap_or_default(),
            body.iter().map(stmt_preview).collect::<Vec<_>>().join(","),
        ),
        Stmt::Prove { expr, .. } => format!("prv:{}", encode_expr(&ast_expr_to_mir_preview(expr))),
        Stmt::Decreases { expr, .. } => format!("dec:{}", encode_expr(&ast_expr_to_mir_preview(expr))),
        Stmt::UnsafeBlock { body, .. } => format!(
            "uns:[{}]",
            body.iter().map(stmt_preview).collect::<Vec<_>>().join(",")
        ),
        Stmt::Break { .. } => "brk".to_string(),
        Stmt::Continue { .. } => "cnt".to_string(),
        Stmt::Return { value, .. } => format!(
            "ret:{}",
            value.as_ref().map(|e| encode_expr(&ast_expr_to_mir_preview(e))).unwrap_or_default()
        ),
        Stmt::ExprStmt { expr, .. } => {
            format!("exp:{}", encode_expr(&ast_expr_to_mir_preview(expr)))
        }
    }
}

fn ast_expr_to_mir_preview(e: &Expr) -> MirExpr {
    match e {
        Expr::Int { value, .. } => MirExpr::Int(*value),
        Expr::Float { value, .. } => {
            MirExpr::Int(value.parse::<f64>().map(|v| v.to_bits() as i64).unwrap_or(0))
        }
        Expr::Bool { value, .. } => MirExpr::Bool(*value),
        Expr::Str { value, .. } => MirExpr::Str(value.clone()),
        Expr::Ident { name, .. } => MirExpr::Var(name.clone()),
        Expr::Field { obj, field, .. } => {
            MirExpr::Field(Box::new(ast_expr_to_mir_preview(obj)), field.clone())
        }
        Expr::Index { obj, index, .. } => MirExpr::Call(
            "mem_get_i64".to_string(),
            vec![ast_expr_to_mir_preview(obj), ast_expr_to_mir_preview(index)],
        ),
        Expr::AddrOf { inner, .. } | Expr::Deref { inner, .. } => ast_expr_to_mir_preview(inner),
        Expr::Unary { op, operand, .. } => MirExpr::Unary(
            match op {
                UnaryOp::Neg => sn_mir::MirUnaryOp::Neg,
                UnaryOp::Not => sn_mir::MirUnaryOp::Not,
            },
            Box::new(ast_expr_to_mir_preview(operand)),
        ),
        Expr::Binary { op, left, right, .. } => MirExpr::Binary(
            match op {
                BinOp::Add => sn_mir::MirBinOp::Add,
                BinOp::Sub => sn_mir::MirBinOp::Sub,
                BinOp::Mul => sn_mir::MirBinOp::Mul,
                BinOp::Div => sn_mir::MirBinOp::Div,
                BinOp::Rem => sn_mir::MirBinOp::Rem,
                BinOp::Eq => sn_mir::MirBinOp::Eq,
                BinOp::Ne => sn_mir::MirBinOp::Ne,
                BinOp::Lt => sn_mir::MirBinOp::Lt,
                BinOp::Le => sn_mir::MirBinOp::Le,
                BinOp::Gt => sn_mir::MirBinOp::Gt,
                BinOp::Ge => sn_mir::MirBinOp::Ge,
                BinOp::And => sn_mir::MirBinOp::And,
                BinOp::Or => sn_mir::MirBinOp::Or,
            },
            Box::new(ast_expr_to_mir_preview(left)),
            Box::new(ast_expr_to_mir_preview(right)),
        ),
        Expr::Call { callee, args, .. } => MirExpr::Call(
            callee.clone(),
            args.iter().map(ast_expr_to_mir_preview).collect(),
        ),
        Expr::StructInit { name, fields, .. } => MirExpr::StructInit(
            name.clone(),
            fields
                .iter()
                .map(|(k, v)| (k.clone(), ast_expr_to_mir_preview(v)))
                .collect(),
        ),
        Expr::OkVal { inner, .. } => MirExpr::OkVal(Box::new(ast_expr_to_mir_preview(inner))),
        Expr::ErrVal { inner, .. } => MirExpr::ErrVal(Box::new(ast_expr_to_mir_preview(inner))),
        Expr::Try { inner, .. } => MirExpr::Try(Box::new(ast_expr_to_mir_preview(inner))),
    }
}

/// 이중 해시 Opaque 증분 재검사 계획을 산출한다.
pub fn plan_incremental_check(
    modules: &[ModuleInput],
    cache: &OpaqueIncrementalCache,
) -> IncrementalPlan {
    let mut reverse_deps: HashMap<String, Vec<String>> = HashMap::new();
    for m in modules {
        for dep in &m.program.uses {
            reverse_deps
                .entry(dep.clone())
                .or_default()
                .push(m.name.clone());
        }
    }

    let mut recheck = HashSet::new();
    let mut cached_hits = HashSet::new();
    let mut opaque_contained = HashSet::new();
    let mut iface_changed_queue = VecDeque::new();

    for m in modules {
        let key = normalize_rel_key(&m.name);
        let body_sha = sha256_hex(m.source.as_bytes());
        let iface_sha = compute_program_interface_sha256(&m.program);

        match cache.entries.get(&key) {
            Some(prev) if prev.ok && prev.body_sha256 == body_sha => {
                cached_hits.insert(m.name.clone());
            }
            Some(prev) if prev.interface_sha256 == iface_sha => {
                // 핵심: 본문만 수정되고 인터페이스가 동일 -> 자기 자신만 재검사, 상위 호출자 무효화 0건!
                recheck.insert(m.name.clone());
                opaque_contained.insert(m.name.clone());
            }
            _ => {
                recheck.insert(m.name.clone());
                iface_changed_queue.push_back(m.name.clone());
            }
        }
    }

    // interface_sha256가 바뀐 모듈에 대해서만 역의존 상위 모듈 전파
    while let Some(changed) = iface_changed_queue.pop_front() {
        if let Some(parents) = reverse_deps.get(&changed) {
            for parent in parents {
                if recheck.insert(parent.clone()) {
                    cached_hits.remove(parent);
                    iface_changed_queue.push_back(parent.clone());
                }
            }
        }
    }

    IncrementalPlan {
        recheck,
        cached_hits,
        opaque_contained,
    }
}

impl OpaqueIncrementalCache {
    pub fn load(root: &Path) -> Self {
        let path = root.join(CACHE_DIR_NAME).join(CACHE_FILE_NAME);
        let Ok(text) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut entries = HashMap::new();
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 5 {
                let uses = if parts[4].is_empty() {
                    Vec::new()
                } else {
                    parts[4].split(',').map(str::to_string).collect()
                };
                entries.insert(
                    normalize_rel_key(parts[0]),
                    OpaqueCacheEntry {
                        body_sha256: parts[1].to_string(),
                        interface_sha256: parts[2].to_string(),
                        ok: parts[3] == "1",
                        uses,
                    },
                );
            }
        }
        Self { entries }
    }

    pub fn save(&self, root: &Path) -> Result<(), String> {
        let dir = root.join(CACHE_DIR_NAME);
        fs::create_dir_all(&dir).map_err(|e| format!("Opaque 캐시 디렉토리 생성 실패: {e}"))?;
        let path = dir.join(CACHE_FILE_NAME);
        let mut out = String::new();
        for (k, v) in &self.entries {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\n",
                normalize_rel_key(k),
                v.body_sha256,
                v.interface_sha256,
                if v.ok { "1" } else { "0" },
                v.uses.join(",")
            ));
        }
        fs::write(&path, out).map_err(|e| format!("Opaque 캐시 저장 실패: {e}"))
    }

    pub fn update_from(&mut self, module: &ModuleInput, ok: bool) {
        let key = normalize_rel_key(&module.name);
        self.entries.insert(
            key,
            OpaqueCacheEntry {
                body_sha256: sha256_hex(module.source.as_bytes()),
                interface_sha256: compute_program_interface_sha256(&module.program),
                uses: module.program.uses.clone(),
                ok,
            },
        );
    }
}
