//! Synapse Lang (`.sn` v2.0) AST 모델

use crate::token::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeExpr {
    Named(String),
    Generic(String, Vec<TypeExpr>),
    Ref { mutable: bool, inner: Box<TypeExpr> },
}

impl TypeExpr {
    pub fn to_sig(&self) -> String {
        match self {
            TypeExpr::Named(n) => n.clone(),
            TypeExpr::Generic(n, args) => {
                let inner: Vec<String> = args.iter().map(TypeExpr::to_sig).collect();
                format!("{n}<{}>", inner.join(","))
            }
            TypeExpr::Ref { mutable, inner } => {
                if *mutable {
                    format!("&mut {}", inner.to_sig())
                } else {
                    format!("&{}", inner.to_sig())
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Int { value: i64, span: Span },
    Float { value: String, span: Span },
    Bool { value: bool, span: Span },
    Str { value: String, span: Span },
    Ident { name: String, span: Span },
    Field { obj: Box<Expr>, field: String, span: Span },
    Index { obj: Box<Expr>, index: Box<Expr>, span: Span },
    Unary { op: UnaryOp, operand: Box<Expr>, span: Span },
    AddrOf { mutable: bool, inner: Box<Expr>, span: Span },
    Deref { inner: Box<Expr>, span: Span },
    Binary { op: BinOp, left: Box<Expr>, right: Box<Expr>, span: Span },
    Call { callee: String, args: Vec<Expr>, span: Span },
    StructInit { name: String, fields: Vec<(String, Expr)>, span: Span },
    OkVal { inner: Box<Expr>, span: Span },
    ErrVal { inner: Box<Expr>, span: Span },
    Try { inner: Box<Expr>, span: Span },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Let {
        name: String,
        mutable: bool,
        ty: Option<TypeExpr>,
        value: Expr,
        span: Span,
    },
    Assign {
        name: String,
        value: Expr,
        span: Span,
    },
    If {
        cond: Expr,
        then_body: Vec<Stmt>,
        else_body: Vec<Stmt>,
        span: Span,
    },
    While {
        cond: Expr,
        invariant: Option<Expr>,
        body: Vec<Stmt>,
        span: Span,
    },
    Prove {
        expr: Expr,
        span: Span,
    },
    Decreases {
        expr: Expr,
        span: Span,
    },
    UnsafeBlock {
        body: Vec<Stmt>,
        span: Span,
    },
    Break {
        span: Span,
    },
    Continue {
        span: Span,
    },
    Return {
        value: Option<Expr>,
        span: Span,
    },
    ExprStmt {
        expr: Expr,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnsuresClause {
    pub ok_binder: Option<String>,
    pub expr: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transport {
    Normal,
    Wasm,
    Ffi(String),
    Bus(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FnDecl {
    pub name: String,
    pub is_pub: bool,
    pub is_native: bool,
    pub is_total: bool,
    pub never_panics: bool,
    pub params: Vec<Param>,
    pub ret_type: TypeExpr,
    pub transport: Transport,
    pub effects: Option<Vec<String>>,
    pub requires: Vec<Expr>,
    pub ensures: Vec<EnsuresClause>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDecl {
    pub name: String,
    pub is_pub: bool,
    pub fields: Vec<(String, TypeExpr)>,
    pub invariant: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyDecl {
    pub name: String,
    pub taint_denies: Vec<(String, Vec<String>)>,
    pub allowed_caps: Vec<String>,
    pub denied_caps: Vec<String>,
    pub quotas: Vec<(String, i64)>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvariantDecl {
    pub name: String,
    pub cause: String,
    pub require_expr: Expr,
    pub effect: String,
    pub severity: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireDecl {
    pub name: String,
    pub from_topic: String,
    pub taint_level: String,
    pub guard_policy: Option<String>,
    pub sanitize_fn: Option<String>,
    pub map_fn: Option<String>,
    pub check_inv: Option<String>,
    pub to_topic: String,
    pub on_error: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub uses: Vec<String>,
    pub policies: Vec<PolicyDecl>,
    pub structs: Vec<StructDecl>,
    pub functions: Vec<FnDecl>,
    pub invariants: Vec<InvariantDecl>,
    pub wires: Vec<WireDecl>,
}
