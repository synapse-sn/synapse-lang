//! Synapse Lang 플레이그라운드 AST 모델

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecurityTag {
    Plain,
    Tainted,
    Secret,
    Trusted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeRef {
    pub name: String,
    pub security: SecurityTag,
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
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Int { value: i64, span: Span },
    Float { value: f64, span: Span },
    F128Lit { raw: String, span: Span },
    Bool { value: bool, span: Span },
    Str { value: String, span: Span },
    Ident { name: String, span: Span },
    Unary { op: UnaryOp, operand: Box<Expr>, span: Span },
    Binary { op: BinOp, left: Box<Expr>, right: Box<Expr>, span: Span },
    Call { callee: String, args: Vec<Expr>, span: Span },
    CallExpr { callee: Box<Expr>, args: Vec<Expr>, span: Span },
    Field { obj: Box<Expr>, field: String, span: Span },
    Index { obj: Box<Expr>, index: Box<Expr>, span: Span },
    Slice {
        obj: Box<Expr>,
        start: Option<Box<Expr>>,
        end: Option<Box<Expr>>,
        inclusive: bool,
        span: Span,
    },
    ArrayLit { items: Vec<Expr>, span: Span },
    TupleLit { items: Vec<Expr>, span: Span },
    StructLit { name: String, fields: Vec<(String, Expr)>, span: Span },
    EnumLit { enum_name: String, variant: String, args: Vec<Expr>, span: Span },
    IfExpr { cond: Box<Expr>, then_branch: Vec<Stmt>, else_branch: Vec<Stmt>, span: Span },
    MatchExpr { subject: Box<Expr>, arms: Vec<MatchArm>, span: Span },
    Closure {
        params: Vec<String>,
        param_types: Vec<Option<TypeRef>>,
        body: Vec<Stmt>,
        span: Span,
    },
    AddrOf {
        name: String,
        mutable: bool,
        span: Span,
    },
    Deref {
        operand: Box<Expr>,
        span: Span,
    },
    Perform {
        effect: String,
        op: String,
        args: Vec<Expr>,
        span: Span,
    },
    Handle {
        body: Vec<Stmt>,
        arms: Vec<HandleArm>,
        span: Span,
    },
}

#[derive(Debug, Clone)]
pub struct HandleArm {
    pub effect: String,
    pub op: String,
    pub arg_names: Vec<String>,
    pub cont_name: String,
    pub body: Vec<Stmt>,
    pub span: Span,
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Int { span, .. }
            | Expr::Float { span, .. }
            | Expr::F128Lit { span, .. }
            | Expr::Bool { span, .. }
            | Expr::Str { span, .. }
            | Expr::Ident { span, .. }
            | Expr::Unary { span, .. }
            | Expr::Binary { span, .. }
            | Expr::Call { span, .. }
            | Expr::CallExpr { span, .. }
            | Expr::Field { span, .. }
            | Expr::Index { span, .. }
            | Expr::Slice { span, .. }
            | Expr::ArrayLit { span, .. }
            | Expr::TupleLit { span, .. }
            | Expr::StructLit { span, .. }
            | Expr::EnumLit { span, .. }
            | Expr::IfExpr { span, .. }
            | Expr::MatchExpr { span, .. }
            | Expr::Closure { span, .. }
            | Expr::AddrOf { span, .. }
            | Expr::Deref { span, .. }
            | Expr::Perform { span, .. }
            | Expr::Handle { span, .. } => *span,
        }
    }
}

#[derive(Debug, Clone)]
pub enum MatchPattern {
    Wildcard,
    Int(i64),
    Bool(bool),
    Str(String),
    Range {
        start: i64,
        end: i64,
        inclusive: bool,
    },
    Or(Vec<MatchPattern>),
    Tuple(Vec<MatchPattern>),
    EnumVariant {
        enum_name: Option<String>,
        variant: String,
        bindings: Vec<String>,
    },
}

#[derive(Debug, Clone)]
pub struct MatchArm {
    pub pattern: MatchPattern,
    pub guard: Option<Expr>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Let {
        name: String,
        mutable: bool,
        owned: bool,
        ty: Option<TypeRef>,
        value: Expr,
        span: Span,
    },
    LetTuple {
        names: Vec<(String, bool)>,
        value: Expr,
        span: Span,
    },
    Assign {
        name: String,
        value: Expr,
        span: Span,
    },
    FieldAssign {
        obj: String,
        field: String,
        value: Expr,
        span: Span,
    },
    IndexAssign {
        obj: String,
        index: Expr,
        value: Expr,
        span: Span,
    },
    DerefAssign {
        target: Expr,
        value: Expr,
        span: Span,
    },
    For {
        var: String,
        start: Expr,
        end: Expr,
        inclusive: bool,
        body: Vec<Stmt>,
        span: Span,
    },
    ForIn {
        var: String,
        var2: Option<String>,
        iter: Expr,
        body: Vec<Stmt>,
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
        decreases: Option<Expr>,
        body: Vec<Stmt>,
        span: Span,
    },
    Prove {
        expr: Expr,
        span: Span,
    },
    Loop {
        body: Vec<Stmt>,
        span: Span,
    },
    Match {
        subject: Expr,
        arms: Vec<MatchArm>,
        span: Span,
    },
    Defer {
        body: Vec<Stmt>,
        span: Span,
    },
    Region {
        body: Vec<Stmt>,
        span: Span,
    },
    Unsafe {
        body: Vec<Stmt>,
        span: Span,
    },
    Break { span: Span },
    Continue { span: Span },
    Return { value: Option<Expr>, span: Span },
    ExprStmt { expr: Expr, span: Span },
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub mutable: bool,
    pub ty: TypeRef,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct FnDecl {
    pub name: String,
    pub is_pub: bool,
    pub is_never_panics: bool,
    pub is_total: bool,
    pub params: Vec<Param>,
    pub ret_ty: Option<TypeRef>,
    pub requires: Vec<Expr>,
    pub ensures: Vec<Expr>,
    pub effects_mask: u32,
    pub has_effects_clause: bool,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct StructDecl {
    pub name: String,
    pub fields: Vec<(String, TypeRef)>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct EnumDecl {
    pub name: String,
    pub variants: Vec<(String, usize)>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct ConstDecl {
    pub name: String,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct Program {
    pub consts: Vec<ConstDecl>,
    pub structs: Vec<StructDecl>,
    pub enums: Vec<EnumDecl>,
    pub extern_fns: Vec<String>,
    pub functions: Vec<FnDecl>,
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub code: String,
    pub id: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub fix: String,
}
