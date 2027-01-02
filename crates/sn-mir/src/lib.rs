//! Synapse Lang (`.sn` v2.0) 정형 중간 표현(SN-MIR) 및 결정론적 직렬화기 (외부 크레이트 0개)
//! - `snc`가 생성한 `.snmir`을 `sn-core`가 캐시 없이 처음부터 역직렬화·무결성 해시 대조·재검증한다.

pub mod config;
pub mod sha256;

use config::{MAX_MIR_LINES, MIR_FORMAT_VERSION, MIR_HASH_TAG, MIR_MAGIC_HEADER};
pub use sha256::{sha256_hex, sha256_raw};

/// 정적 타입 표현
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MirType {
    I32,
    I64,
    U64,
    F64,
    F32,
    Bool,
    Str,
    Void,
    Struct(String),
    Ref(Box<MirType>, bool),
    Tainted(Box<MirType>),
    Trusted(Box<MirType>),
    Secret(Box<MirType>),
    Result(Box<MirType>, Box<MirType>),
}

impl MirType {
    pub fn to_sig(&self) -> String {
        match self {
            MirType::I32 => "i32".to_string(),
            MirType::I64 => "i64".to_string(),
            MirType::U64 => "u64".to_string(),
            MirType::F64 => "f64".to_string(),
            MirType::F32 => "f32".to_string(),
            MirType::Bool => "bool".to_string(),
            MirType::Str => "Str".to_string(),
            MirType::Void => "void".to_string(),
            MirType::Struct(n) => n.clone(),
            MirType::Ref(inner, mutable) => {
                if *mutable {
                    format!("&mut {}", inner.to_sig())
                } else {
                    format!("&{}", inner.to_sig())
                }
            }
            MirType::Tainted(inner) => format!("Tainted<{}>", inner.to_sig()),
            MirType::Trusted(inner) => format!("Trusted<{}>", inner.to_sig()),
            MirType::Secret(inner) => format!("Secret<{}>", inner.to_sig()),
            MirType::Result(ok, err) => format!("Result<{},{}>", ok.to_sig(), err.to_sig()),
        }
    }

    pub fn parse_sig(raw: &str) -> Result<Self, String> {
        let s = raw.trim();
        match s {
            "i32" => Ok(MirType::I32),
            "i64" | "usize" | "isize" => Ok(MirType::I64),
            "u64" | "u32" | "u16" | "u8" => Ok(MirType::U64),
            "f64" => Ok(MirType::F64),
            "f32" => Ok(MirType::F32),
            "bool" => Ok(MirType::Bool),
            "Str" | "str" => Ok(MirType::Str),
            "void" => Ok(MirType::Void),
            _ if s.starts_with("&mut ") => Ok(MirType::Ref(
                Box::new(Self::parse_sig(&s[5..])?),
                true,
            )),
            _ if s.starts_with('&') => Ok(MirType::Ref(
                Box::new(Self::parse_sig(&s[1..])?),
                false,
            )),
            _ if s.starts_with("Tainted<") && s.ends_with('>') => {
                Ok(MirType::Tainted(Box::new(Self::parse_sig(&s[8..s.len() - 1])?)))
            }
            _ if s.starts_with("Trusted<") && s.ends_with('>') => {
                Ok(MirType::Trusted(Box::new(Self::parse_sig(&s[8..s.len() - 1])?)))
            }
            _ if s.starts_with("Secret<") && s.ends_with('>') => {
                Ok(MirType::Secret(Box::new(Self::parse_sig(&s[7..s.len() - 1])?)))
            }
            _ if s.starts_with("Result<") && s.ends_with('>') => {
                let inner = &s[7..s.len() - 1];
                let (ok_s, err_s) = split_top_level_comma(inner)
                    .ok_or_else(|| format!("잘못된 Result 타입 시그니처입니다: '{s}'"))?;
                Ok(MirType::Result(
                    Box::new(Self::parse_sig(ok_s)?),
                    Box::new(Self::parse_sig(err_s)?),
                ))
            }
            _ if !s.is_empty() => Ok(MirType::Struct(s.to_string())),
            _ => Err("빈 타입 시그니처는 허용되지 않습니다.".to_string()),
        }
    }

    /// Tainted / Trusted / Secret 래퍼를 벗겨낸 기본 수치/내부 타입을 반환한다.
    pub fn unwrap_security(&self) -> &MirType {
        match self {
            MirType::Tainted(i) | MirType::Trusted(i) | MirType::Secret(i) => i.unwrap_security(),
            other => other,
        }
    }

    pub fn is_tainted(&self) -> bool {
        matches!(self, MirType::Tainted(_))
    }

    pub fn is_secret(&self) -> bool {
        matches!(self, MirType::Secret(_))
    }

    pub fn is_int(&self) -> bool {
        matches!(self, MirType::I32 | MirType::I64 | MirType::U64)
    }

    pub fn is_float(&self) -> bool {
        matches!(self.unwrap_security(), MirType::F64 | MirType::F32)
    }
}

fn split_top_level_comma(s: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return Some((&s[..i], &s[i + 1..])),
            _ => {}
        }
    }
    None
}

/// Capability Effect 열거형
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EffectKind {
    Pure,
    FsRead,
    FsWrite,
    Net,
    Sql,
    Shell,
    Ffi,
    Bus,
    Io,
    Mem,
    Gc,
}

impl EffectKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EffectKind::Pure => "pure",
            EffectKind::FsRead => "fs_read",
            EffectKind::FsWrite => "fs_write",
            EffectKind::Net => "net",
            EffectKind::Sql => "sql",
            EffectKind::Shell => "shell",
            EffectKind::Ffi => "ffi",
            EffectKind::Bus => "bus",
            EffectKind::Io => "io",
            EffectKind::Mem => "mem",
            EffectKind::Gc => "gc",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s.trim() {
            "pure" => Some(EffectKind::Pure),
            "fs_read" => Some(EffectKind::FsRead),
            "fs_write" => Some(EffectKind::FsWrite),
            "net" => Some(EffectKind::Net),
            "sql" => Some(EffectKind::Sql),
            "shell" => Some(EffectKind::Shell),
            "ffi" => Some(EffectKind::Ffi),
            "bus" => Some(EffectKind::Bus),
            "io" => Some(EffectKind::Io),
            "mem" => Some(EffectKind::Mem),
            "gc" => Some(EffectKind::Gc),
            _ => None,
        }
    }
}

/// 단항 연산자
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MirUnaryOp {
    Neg,
    Not,
}

impl MirUnaryOp {
    pub fn as_str(&self) -> &'static str {
        match self {
            MirUnaryOp::Neg => "-",
            MirUnaryOp::Not => "!",
        }
    }
}

/// 이항 연산자
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MirBinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    FAdd,
    FSub,
    FMul,
    FDiv,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

impl MirBinOp {
    pub fn as_str(&self) -> &'static str {
        match self {
            MirBinOp::Add => "+",
            MirBinOp::Sub => "-",
            MirBinOp::Mul => "*",
            MirBinOp::Div => "/",
            MirBinOp::Rem => "%",
            MirBinOp::FAdd => "f+",
            MirBinOp::FSub => "f-",
            MirBinOp::FMul => "f*",
            MirBinOp::FDiv => "f/",
            MirBinOp::Eq => "==",
            MirBinOp::Ne => "!=",
            MirBinOp::Lt => "<",
            MirBinOp::Le => "<=",
            MirBinOp::Gt => ">",
            MirBinOp::Ge => ">=",
            MirBinOp::And => "&&",
            MirBinOp::Or => "||",
        }
    }

    pub fn from_str_op(s: &str) -> Option<Self> {
        match s {
            "+" => Some(MirBinOp::Add),
            "-" => Some(MirBinOp::Sub),
            "*" => Some(MirBinOp::Mul),
            "/" => Some(MirBinOp::Div),
            "%" => Some(MirBinOp::Rem),
            "f+" => Some(MirBinOp::FAdd),
            "f-" => Some(MirBinOp::FSub),
            "f*" => Some(MirBinOp::FMul),
            "f/" => Some(MirBinOp::FDiv),
            "==" => Some(MirBinOp::Eq),
            "!=" => Some(MirBinOp::Ne),
            "<" => Some(MirBinOp::Lt),
            "<=" => Some(MirBinOp::Le),
            ">" => Some(MirBinOp::Gt),
            ">=" => Some(MirBinOp::Ge),
            "&&" => Some(MirBinOp::And),
            "||" => Some(MirBinOp::Or),
            _ => None,
        }
    }
}

/// SN-MIR 표현식 (전위 S-식 직렬화로 모호성 0%)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MirExpr {
    Int(i64),
    Float(u64),
    Bool(bool),
    Str(String),
    Var(String),
    Field(Box<MirExpr>, String),
    Unary(MirUnaryOp, Box<MirExpr>),
    Binary(MirBinOp, Box<MirExpr>, Box<MirExpr>),
    Call(String, Vec<MirExpr>),
    StructInit(String, Vec<(String, MirExpr)>),
    OkVal(Box<MirExpr>),
    ErrVal(Box<MirExpr>),
    Try(Box<MirExpr>),
}

/// SN-MIR 문장
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MirStmt {
    Let {
        name: String,
        mutable: bool,
        ty: Option<MirType>,
        value: MirExpr,
    },
    Assign {
        name: String,
        value: MirExpr,
    },
    If {
        cond: MirExpr,
        then_body: Vec<MirStmt>,
        else_body: Vec<MirStmt>,
    },
    While {
        cond: MirExpr,
        invariant: Option<MirExpr>,
        body: Vec<MirStmt>,
    },
    Prove(MirExpr),
    Decreases(MirExpr),
    UnsafeBlock(Vec<MirStmt>),
    Break,
    Continue,
    Return(Option<MirExpr>),
    ExprStmt(MirExpr),
}

/// 계약 절 종류
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MirContractKind {
    Requires,
    Ensures { ok_binder: Option<String> },
    StructInvariant,
    NamedInvariant,
    Total,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirContractClause {
    pub kind: MirContractKind,
    pub expr: MirExpr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirParam {
    pub name: String,
    pub ty: MirType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MirTransport {
    Normal,
    Wasm,
    Ffi(String),
    Bus(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirFunction {
    pub name: String,
    pub is_pub: bool,
    pub params: Vec<MirParam>,
    pub ret_type: MirType,
    pub effects: Vec<EffectKind>,
    pub requires: Vec<MirExpr>,
    pub ensures: Vec<MirContractClause>,
    pub body: Vec<MirStmt>,
    pub transport: MirTransport,
    pub interface_sha256: String,
    pub body_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirStruct {
    pub name: String,
    pub is_pub: bool,
    pub fields: Vec<(String, MirType)>,
    pub invariant: Option<MirExpr>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirPolicy {
    pub name: String,
    pub taint_denies: Vec<(String, Vec<String>)>,
    pub allowed_caps: Vec<String>,
    pub denied_caps: Vec<String>,
    pub quotas: Vec<(String, i64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirInvariant {
    pub name: String,
    pub cause: String,
    pub require_expr: MirExpr,
    pub effect: String,
    pub severity: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirWire {
    pub name: String,
    pub from_topic: String,
    pub taint_level: String,
    pub guard_policy: Option<String>,
    pub sanitize_fn: Option<String>,
    pub map_fn: Option<String>,
    pub check_inv: Option<String>,
    pub to_topic: String,
    pub on_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssumptionKind {
    FfiAxiom,
    RuntimeGuard,
    UnprovedClause,
    UnsafeBlock,
}

impl AssumptionKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            AssumptionKind::FfiAxiom => "FfiAxiom",
            AssumptionKind::RuntimeGuard => "RuntimeGuard",
            AssumptionKind::UnprovedClause => "UnprovedClause",
            AssumptionKind::UnsafeBlock => "UnsafeBlock",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "FfiAxiom" => Some(AssumptionKind::FfiAxiom),
            "RuntimeGuard" => Some(AssumptionKind::RuntimeGuard),
            "UnprovedClause" => Some(AssumptionKind::UnprovedClause),
            "UnsafeBlock" => Some(AssumptionKind::UnsafeBlock),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirAssumption {
    pub kind: AssumptionKind,
    pub subject: String,
    pub detail: String,
}

/// SN-MIR 모듈 최상위 단위
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirModule {
    pub name: String,
    pub uses: Vec<String>,
    pub policies: Vec<MirPolicy>,
    pub structs: Vec<MirStruct>,
    pub functions: Vec<MirFunction>,
    pub invariants: Vec<MirInvariant>,
    pub wires: Vec<MirWire>,
    pub assumptions: Vec<MirAssumption>,
    pub interface_sha256: String,
    pub body_sha256: String,
    pub module_sha256: String,
}

/// TSV 안전 이스케이프
pub fn escape_tsv(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

/// TSV 안전 언이스케이프
pub fn unescape_tsv(s: &str) -> Result<String, String> {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                _ => return Err(format!("잘못된 TSV 이스케이프 시퀀스입니다: '{s}'")),
            }
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

/// JSON 문자열 이스케이프 (외부 serde 없이 출력용)
pub fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            other => out.push(other),
        }
    }
    out
}

/// 표현식을 결정론적 접두 표기(Prefix Polish Notation)로 인코딩
pub fn encode_expr(expr: &MirExpr) -> String {
    match expr {
        MirExpr::Int(v) => format!("I:{v}"),
        MirExpr::Float(bits) => format!("D:{bits}"),
        MirExpr::Bool(b) => format!("B:{}", if *b { 1 } else { 0 }),
        MirExpr::Str(s) => format!("S:{}", escape_hex_bytes(s.as_bytes())),
        MirExpr::Var(n) => format!("V:{}", escape_hex_bytes(n.as_bytes())),
        MirExpr::Field(obj, f) => format!("F({},{} )", encode_expr(obj), escape_hex_bytes(f.as_bytes())).replace(" )", ")"),
        MirExpr::Unary(op, inner) => format!("U({},{})", op.as_str(), encode_expr(inner)),
        MirExpr::Binary(op, l, r) => format!("O({},{},{})", op.as_str(), encode_expr(l), encode_expr(r)),
        MirExpr::Call(name, args) => {
            let arg_s: Vec<String> = args.iter().map(encode_expr).collect();
            format!("C({},[{}])", escape_hex_bytes(name.as_bytes()), arg_s.join(";"))
        }
        MirExpr::StructInit(name, fields) => {
            let fs: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{}={}", escape_hex_bytes(k.as_bytes()), encode_expr(v)))
                .collect();
            format!("R({},[{}])", escape_hex_bytes(name.as_bytes()), fs.join(";"))
        }
        MirExpr::OkVal(inner) => format!("OK({})", encode_expr(inner)),
        MirExpr::ErrVal(inner) => format!("ER({})", encode_expr(inner)),
        MirExpr::Try(inner) => format!("TR({})", encode_expr(inner)),
    }
}

fn escape_hex_bytes(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn decode_hex_string(hex: &str) -> Result<String, String> {
    if !hex.len().is_multiple_of(2) {
        return Err(format!("16진수 문자열 길이가 홀수입니다: '{hex}'"));
    }
    let bytes_in = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes_in.len() / 2);
    let hex_val = |b: u8| -> Result<u8, String> {
        match b {
            b'0'..=b'9' => Ok(b - b'0'),
            b'a'..=b'f' => Ok(b - b'a' + 10),
            b'A'..=b'F' => Ok(b - b'A' + 10),
            _ => Err(format!("잘못된 16진수 문자입니다: '{}'", b as char)),
        }
    };
    let mut i = 0;
    while i < bytes_in.len() {
        out.push((hex_val(bytes_in[i])? << 4) | hex_val(bytes_in[i + 1])?);
        i += 2;
    }
    String::from_utf8(out).map_err(|e| format!("UTF-8 디코딩 실패: {e}"))
}

struct ExprCursor<'a> {
    s: &'a str,
    pos: usize,
    depth: usize,
}

impl<'a> ExprCursor<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.pos..]
    }

    fn eat(&mut self, expected: &str) -> Result<(), String> {
        if self.rest().starts_with(expected) {
            self.pos += expected.len();
            Ok(())
        } else {
            Err(format!("MIR 표현식 파싱 오류: '{expected}' 필요 (위치 {})", self.pos))
        }
    }

    fn read_until_any(&mut self, delims: &[char]) -> &'a str {
        let start = self.pos;
        for (off, ch) in self.rest().char_indices() {
            if delims.contains(&ch) {
                self.pos = start + off;
                return &self.s[start..self.pos];
            }
        }
        self.pos = self.s.len();
        &self.s[start..self.pos]
    }

    fn parse_expr(&mut self) -> Result<MirExpr, String> {
        self.depth += 1;
        if self.depth > config::MAX_MIR_EXPR_DEPTH {
            return Err("MIR 표현식 최대 중첩 깊이를 초과했습니다.".to_string());
        }
        let r = self.rest();
        let res = if r.starts_with("I:") {
            self.pos += 2;
            let num = self.read_until_any(&[',', ';', ')', ']']);
            let v = num.parse::<i64>().map_err(|_| format!("잘못된 정수 MIR 리터럴: '{num}'"))?;
            Ok(MirExpr::Int(v))
        } else if r.starts_with("D:") {
            self.pos += 2;
            let num = self.read_until_any(&[',', ';', ')', ']']);
            let bits = num.parse::<u64>().map_err(|_| format!("잘못된 실수 비트 MIR 리터럴: '{num}'"))?;
            Ok(MirExpr::Float(bits))
        } else if r.starts_with("B:") {
            self.pos += 2;
            let b = self.read_until_any(&[',', ';', ')', ']']);
            match b {
                "1" => Ok(MirExpr::Bool(true)),
                "0" => Ok(MirExpr::Bool(false)),
                _ => Err(format!("잘못된 불리언 MIR 리터럴: '{b}'")),
            }
        } else if r.starts_with("S:") {
            self.pos += 2;
            let h = self.read_until_any(&[',', ';', ')', ']']);
            Ok(MirExpr::Str(decode_hex_string(h)?))
        } else if r.starts_with("V:") {
            self.pos += 2;
            let h = self.read_until_any(&[',', ';', ')', ']']);
            Ok(MirExpr::Var(decode_hex_string(h)?))
        } else if r.starts_with("F(") {
            self.pos += 2;
            let obj = self.parse_expr()?;
            self.eat(",")?;
            let h = self.read_until_any(&[')']);
            self.eat(")")?;
            Ok(MirExpr::Field(Box::new(obj), decode_hex_string(h)?))
        } else if r.starts_with("U(") {
            self.pos += 2;
            let op_s = self.read_until_any(&[',']);
            let op = match op_s {
                "-" => MirUnaryOp::Neg,
                "!" => MirUnaryOp::Not,
                _ => return Err(format!("잘못된 단항 연산자: '{op_s}'")),
            };
            self.eat(",")?;
            let inner = self.parse_expr()?;
            self.eat(")")?;
            Ok(MirExpr::Unary(op, Box::new(inner)))
        } else if r.starts_with("O(") {
            self.pos += 2;
            let op_s = self.read_until_any(&[',']);
            let op = MirBinOp::from_str_op(op_s)
                .ok_or_else(|| format!("잘못된 이항 연산자: '{op_s}'"))?;
            self.eat(",")?;
            let l = self.parse_expr()?;
            self.eat(",")?;
            let rhs = self.parse_expr()?;
            self.eat(")")?;
            Ok(MirExpr::Binary(op, Box::new(l), Box::new(rhs)))
        } else if r.starts_with("C(") {
            self.pos += 2;
            let name_hex = self.read_until_any(&[',']);
            let name = decode_hex_string(name_hex)?;
            self.eat(",[")?;
            let mut args = Vec::new();
            while !self.rest().starts_with(']') {
                args.push(self.parse_expr()?);
                if self.rest().starts_with(';') {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            self.eat("])")?;
            Ok(MirExpr::Call(name, args))
        } else if r.starts_with("R(") {
            self.pos += 2;
            let name_hex = self.read_until_any(&[',']);
            let name = decode_hex_string(name_hex)?;
            self.eat(",[")?;
            let mut fields = Vec::new();
            while !self.rest().starts_with(']') {
                let k_hex = self.read_until_any(&['=']);
                let k = decode_hex_string(k_hex)?;
                self.eat("=")?;
                let v = self.parse_expr()?;
                fields.push((k, v));
                if self.rest().starts_with(';') {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            self.eat("])")?;
            Ok(MirExpr::StructInit(name, fields))
        } else if r.starts_with("OK(") {
            self.pos += 3;
            let inner = self.parse_expr()?;
            self.eat(")")?;
            Ok(MirExpr::OkVal(Box::new(inner)))
        } else if r.starts_with("ER(") {
            self.pos += 3;
            let inner = self.parse_expr()?;
            self.eat(")")?;
            Ok(MirExpr::ErrVal(Box::new(inner)))
        } else if r.starts_with("TR(") {
            self.pos += 3;
            let inner = self.parse_expr()?;
            self.eat(")")?;
            Ok(MirExpr::Try(Box::new(inner)))
        } else {
            Err(format!("알 수 없는 MIR 표현식 토큰입니다 (위치 {}): '{}'", self.pos, &r[..r.len().min(16)]))
        };
        self.depth -= 1;
        res
    }
}

pub fn decode_expr(raw: &str) -> Result<MirExpr, String> {
    let mut c = ExprCursor {
        s: raw,
        pos: 0,
        depth: 0,
    };
    let expr = c.parse_expr()?;
    if c.pos != raw.len() {
        return Err(format!("MIR 표현식 뒤쪽 잔여 데이터가 있습니다: '{}'", c.rest()));
    }
    Ok(expr)
}

fn encode_stmts(stmts: &[MirStmt], out: &mut Vec<String>) {
    for st in stmts {
        match st {
            MirStmt::Let { name, mutable, ty, value } => {
                let ty_s = ty.as_ref().map(MirType::to_sig).unwrap_or_default();
                out.push(format!(
                    "STM\tLET\t{}\t{}\t{}\t{}",
                    escape_tsv(name),
                    if *mutable { 1 } else { 0 },
                    escape_tsv(&ty_s),
                    encode_expr(value)
                ));
            }
            MirStmt::Assign { name, value } => {
                out.push(format!("STM\tASG\t{}\t{}", escape_tsv(name), encode_expr(value)));
            }
            MirStmt::If { cond, then_body, else_body } => {
                out.push(format!("STM\tIF\t{}", encode_expr(cond)));
                encode_stmts(then_body, out);
                out.push("STM\tELSE".to_string());
                encode_stmts(else_body, out);
                out.push("STM\tENDIF".to_string());
            }
            MirStmt::While { cond, invariant, body } => {
                let inv_s = invariant.as_ref().map(encode_expr).unwrap_or_default();
                out.push(format!("STM\tWHL\t{}\t{}", encode_expr(cond), inv_s));
                encode_stmts(body, out);
                out.push("STM\tENDWHL".to_string());
            }
            MirStmt::Prove(e) => {
                out.push(format!("STM\tPRV\t{}", encode_expr(e)));
            }
            MirStmt::Decreases(e) => {
                out.push(format!("STM\tDEC\t{}", encode_expr(e)));
            }
            MirStmt::UnsafeBlock(body) => {
                out.push("STM\tUNS".to_string());
                encode_stmts(body, out);
                out.push("STM\tENDUNS".to_string());
            }
            MirStmt::Break => {
                out.push("STM\tBRK".to_string());
            }
            MirStmt::Continue => {
                out.push("STM\tCNT".to_string());
            }
            MirStmt::Return(val) => {
                let vs = val.as_ref().map(encode_expr).unwrap_or_default();
                out.push(format!("STM\tRET\t{vs}"));
            }
            MirStmt::ExprStmt(e) => {
                out.push(format!("STM\tEXP\t{}", encode_expr(e)));
            }
        }
    }
}

fn decode_stmts(lines: &[&str], idx: &mut usize, stop_tags: &[&str]) -> Result<Vec<MirStmt>, String> {
    let mut out = Vec::new();
    while *idx < lines.len() {
        let line = lines[*idx];
        if !line.starts_with("STM\t") {
            break;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        let kind = parts.get(1).copied().unwrap_or("");
        if stop_tags.contains(&kind) {
            return Ok(out);
        }
        *idx += 1;
        match kind {
            "LET" if parts.len() >= 6 => {
                let name = unescape_tsv(parts[2])?;
                let mutable = parts[3] == "1";
                let ty = if parts[4].is_empty() {
                    None
                } else {
                    Some(MirType::parse_sig(&unescape_tsv(parts[4])?)?)
                };
                let value = decode_expr(parts[5])?;
                out.push(MirStmt::Let { name, mutable, ty, value });
            }
            "ASG" if parts.len() >= 4 => {
                out.push(MirStmt::Assign {
                    name: unescape_tsv(parts[2])?,
                    value: decode_expr(parts[3])?,
                });
            }
            "IF" if parts.len() >= 3 => {
                let cond = decode_expr(parts[2])?;
                let then_body = decode_stmts(lines, idx, &["ELSE", "ENDIF"])?;
                let mut else_body = Vec::new();
                if *idx < lines.len() && lines[*idx] == "STM\tELSE" {
                    *idx += 1;
                    else_body = decode_stmts(lines, idx, &["ENDIF"])?;
                }
                if *idx >= lines.len() || lines[*idx] != "STM\tENDIF" {
                    return Err("MIR IF 블록의 STM\\tENDIF 종결자가 누락되었습니다.".to_string());
                }
                *idx += 1;
                out.push(MirStmt::If { cond, then_body, else_body });
            }
            "WHL" if parts.len() >= 4 => {
                let cond = decode_expr(parts[2])?;
                let invariant = if parts[3].is_empty() {
                    None
                } else {
                    Some(decode_expr(parts[3])?)
                };
                let body = decode_stmts(lines, idx, &["ENDWHL"])?;
                if *idx >= lines.len() || lines[*idx] != "STM\tENDWHL" {
                    return Err("MIR WHILE 블록의 STM\\tENDWHL 종결자가 누락되었습니다.".to_string());
                }
                *idx += 1;
                out.push(MirStmt::While { cond, invariant, body });
            }
            "PRV" if parts.len() >= 3 => {
                out.push(MirStmt::Prove(decode_expr(parts[2])?));
            }
            "DEC" if parts.len() >= 3 => {
                out.push(MirStmt::Decreases(decode_expr(parts[2])?));
            }
            "UNS" => {
                let body = decode_stmts(lines, idx, &["ENDUNS"])?;
                if *idx >= lines.len() || lines[*idx] != "STM\tENDUNS" {
                    return Err("MIR UNSAFE 블록의 STM\\tENDUNS 종결자가 누락되었습니다.".to_string());
                }
                *idx += 1;
                out.push(MirStmt::UnsafeBlock(body));
            }
            "BRK" => out.push(MirStmt::Break),
            "CNT" => out.push(MirStmt::Continue),
            "RET" => {
                let raw = parts.get(2).copied().unwrap_or("");
                let val = if raw.is_empty() { None } else { Some(decode_expr(raw)?) };
                out.push(MirStmt::Return(val));
            }
            "EXP" if parts.len() >= 3 => {
                out.push(MirStmt::ExprStmt(decode_expr(parts[2])?));
            }
            _ => return Err(format!("알 수 없는 MIR 문장 레코드입니다: '{line}'")),
        }
    }
    Ok(out)
}

/// 모듈 본문 레코드(HASH 라인 제외)의 결정론적 직렬화 및 무결성 해시 계산
pub fn serialize_mir_body(module: &MirModule) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("{MIR_MAGIC_HEADER}\t{MIR_FORMAT_VERSION}\t{}", escape_tsv(&module.name)));
    lines.push(format!(
        "MOD\t{}\t{}",
        escape_tsv(&module.interface_sha256),
        escape_tsv(&module.body_sha256)
    ));

    for u in &module.uses {
        lines.push(format!("USE\t{}", escape_tsv(u)));
    }
    for p in &module.policies {
        let taint_s: Vec<String> = p
            .taint_denies
            .iter()
            .map(|(lvl, caps)| format!("{}:{}", escape_hex_bytes(lvl.as_bytes()), caps.iter().map(|c| escape_hex_bytes(c.as_bytes())).collect::<Vec<_>>().join(",")))
            .collect();
        let allow_s: Vec<String> = p.allowed_caps.iter().map(|c| escape_hex_bytes(c.as_bytes())).collect();
        let deny_s: Vec<String> = p.denied_caps.iter().map(|c| escape_hex_bytes(c.as_bytes())).collect();
        let quota_s: Vec<String> = p.quotas.iter().map(|(k, v)| format!("{}={v}", escape_hex_bytes(k.as_bytes()))).collect();
        lines.push(format!(
            "POL\t{}\t{}\t{}\t{}\t{}",
            escape_tsv(&p.name),
            taint_s.join(";"),
            allow_s.join(","),
            deny_s.join(","),
            quota_s.join(";")
        ));
    }
    for s in &module.structs {
        let fields_s: Vec<String> = s
            .fields
            .iter()
            .map(|(n, t)| format!("{}:{}", escape_hex_bytes(n.as_bytes()), escape_hex_bytes(t.to_sig().as_bytes())))
            .collect();
        let inv_s = s.invariant.as_ref().map(encode_expr).unwrap_or_default();
        lines.push(format!(
            "STR\t{}\t{}\t{}\t{}",
            escape_tsv(&s.name),
            if s.is_pub { 1 } else { 0 },
            fields_s.join(";"),
            inv_s
        ));
    }
    for inv in &module.invariants {
        lines.push(format!(
            "INV\t{}\t{}\t{}\t{}\t{}",
            escape_tsv(&inv.name),
            escape_tsv(&inv.cause),
            encode_expr(&inv.require_expr),
            escape_tsv(&inv.effect),
            escape_tsv(&inv.severity)
        ));
    }
    for f in &module.functions {
        let (tr_kind, tr_ref) = match &f.transport {
            MirTransport::Normal => ("normal", ""),
            MirTransport::Wasm => ("wasm", ""),
            MirTransport::Ffi(lib) => ("ffi", lib.as_str()),
            MirTransport::Bus(t) => ("bus", t.as_str()),
        };
        let eff_s: Vec<&str> = f.effects.iter().map(EffectKind::as_str).collect();
        lines.push(format!(
            "FN\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            escape_tsv(&f.name),
            if f.is_pub { 1 } else { 0 },
            escape_tsv(&f.ret_type.to_sig()),
            tr_kind,
            escape_tsv(tr_ref),
            eff_s.join(","),
            escape_tsv(&f.interface_sha256),
            escape_tsv(&f.body_sha256),
        ));
        for p in &f.params {
            lines.push(format!("PAR\t{}\t{}", escape_tsv(&p.name), escape_tsv(&p.ty.to_sig())));
        }
        for r in &f.requires {
            lines.push(format!("REQ\t{}", encode_expr(r)));
        }
        for e in &f.ensures {
            match &e.kind {
                MirContractKind::Total => {
                    lines.push("TOT".to_string());
                }
                MirContractKind::Ensures { ok_binder } => {
                    let binder = ok_binder.as_deref().unwrap_or("");
                    lines.push(format!("ENS\t{}\t{}", escape_tsv(binder), encode_expr(&e.expr)));
                }
                _ => {
                    lines.push(format!("ENS\t\t{}", encode_expr(&e.expr)));
                }
            }
        }
        encode_stmts(&f.body, &mut lines);
        lines.push("ENDFN".to_string());
    }
    for w in &module.wires {
        lines.push(format!(
            "WIR\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            escape_tsv(&w.name),
            escape_tsv(&w.from_topic),
            escape_tsv(&w.taint_level),
            escape_tsv(w.guard_policy.as_deref().unwrap_or("")),
            escape_tsv(w.sanitize_fn.as_deref().unwrap_or("")),
            escape_tsv(w.map_fn.as_deref().unwrap_or("")),
            escape_tsv(w.check_inv.as_deref().unwrap_or("")),
            escape_tsv(&w.to_topic),
            escape_tsv(w.on_error.as_deref().unwrap_or("")),
        ));
    }
    for a in &module.assumptions {
        lines.push(format!(
            "ASM\t{}\t{}\t{}",
            a.kind.as_str(),
            escape_tsv(&a.subject),
            escape_tsv(&a.detail)
        ));
    }

    lines.join("\n")
}

/// 모듈 해시를 최신 계산값으로 확정하고 `.snmir` 전체 텍스트를 생성한다.
pub fn serialize_mir(module: &MirModule) -> (String, String) {
    let body = serialize_mir_body(module);
    let hash = sha256_hex(body.as_bytes());
    let full = format!("{body}\n{MIR_HASH_TAG}\t{hash}\n");
    (full, hash)
}

/// `.snmir` 텍스트를 캐시 없이 처음부터 역직렬화하고 `module_sha256` 무결성을 검증한다.
pub fn deserialize_mir(text: &str) -> Result<MirModule, String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
    if lines.is_empty() {
        return Err("빈 SN-MIR 파일입니다.".to_string());
    }
    if lines.len() > MAX_MIR_LINES {
        return Err(format!("SN-MIR 최대 라인 수({})를 초과했습니다.", MAX_MIR_LINES));
    }

    let last = lines[lines.len() - 1];
    let Some(expected_hash) = last.strip_prefix(&format!("{MIR_HASH_TAG}\t")) else {
        return Err("SN-MIR 파일 끝의 HASH 무결성 레코드가 누락되었습니다.".to_string());
    };
    let body_lines = &lines[..lines.len() - 1];
    let body_joined = body_lines.join("\n");
    let actual_hash = sha256_hex(body_joined.as_bytes());
    if actual_hash != expected_hash {
        return Err(format!(
            "SN-MIR 무결성 해시 불일치! 기대={expected_hash}, 실제={actual_hash}"
        ));
    }

    let header_parts: Vec<&str> = body_lines[0].split('\t').collect();
    if header_parts.len() != 3 || header_parts[0] != MIR_MAGIC_HEADER {
        return Err("유효한 SN-MIR 매직 헤더가 아닙니다.".to_string());
    }
    let ver = header_parts[1]
        .parse::<u32>()
        .map_err(|_| "SN-MIR 버전 필드가 정수가 아닙니다.".to_string())?;
    if ver != 1 && ver != MIR_FORMAT_VERSION {
        return Err(format!("지원하지 않는 SN-MIR 포맷 버전입니다: {ver}"));
    }

    let mut module = MirModule {
        name: unescape_tsv(header_parts[2])?,
        uses: Vec::new(),
        policies: Vec::new(),
        structs: Vec::new(),
        functions: Vec::new(),
        invariants: Vec::new(),
        wires: Vec::new(),
        assumptions: Vec::new(),
        interface_sha256: String::new(),
        body_sha256: String::new(),
        module_sha256: actual_hash,
    };

    let mut idx = 1usize;
    while idx < body_lines.len() {
        let line = body_lines[idx];
        let parts: Vec<&str> = line.split('\t').collect();
        match parts[0] {
            "MOD" if parts.len() >= 3 => {
                module.interface_sha256 = unescape_tsv(parts[1])?;
                module.body_sha256 = unescape_tsv(parts[2])?;
                idx += 1;
            }
            "USE" if parts.len() >= 2 => {
                module.uses.push(unescape_tsv(parts[1])?);
                idx += 1;
            }
            "POL" if parts.len() >= 6 => {
                let mut taint_denies = Vec::new();
                if !parts[2].is_empty() {
                    for seg in parts[2].split(';') {
                        if let Some((lvl_h, caps_h)) = seg.split_once(':') {
                            let lvl = decode_hex_string(lvl_h)?;
                            let caps = if caps_h.is_empty() {
                                Vec::new()
                            } else {
                                caps_h.split(',').map(decode_hex_string).collect::<Result<Vec<_>, _>>()?
                            };
                            taint_denies.push((lvl, caps));
                        }
                    }
                }
                let allowed_caps = if parts[3].is_empty() {
                    Vec::new()
                } else {
                    parts[3].split(',').map(decode_hex_string).collect::<Result<Vec<_>, _>>()?
                };
                let denied_caps = if parts[4].is_empty() {
                    Vec::new()
                } else {
                    parts[4].split(',').map(decode_hex_string).collect::<Result<Vec<_>, _>>()?
                };
                let mut quotas = Vec::new();
                if !parts[5].is_empty() {
                    for seg in parts[5].split(';') {
                        if let Some((k_h, v_s)) = seg.split_once('=') {
                            let v = v_s.parse::<i64>().map_err(|_| format!("잘못된 quota 값: '{v_s}'"))?;
                            quotas.push((decode_hex_string(k_h)?, v));
                        }
                    }
                }
                module.policies.push(MirPolicy {
                    name: unescape_tsv(parts[1])?,
                    taint_denies,
                    allowed_caps,
                    denied_caps,
                    quotas,
                });
                idx += 1;
            }
            "STR" if parts.len() >= 5 => {
                let mut fields = Vec::new();
                if !parts[3].is_empty() {
                    for seg in parts[3].split(';') {
                        if let Some((n_h, t_h)) = seg.split_once(':') {
                            let ty = MirType::parse_sig(&decode_hex_string(t_h)?)?;
                            fields.push((decode_hex_string(n_h)?, ty));
                        }
                    }
                }
                let invariant = if parts[4].is_empty() {
                    None
                } else {
                    Some(decode_expr(parts[4])?)
                };
                module.structs.push(MirStruct {
                    name: unescape_tsv(parts[1])?,
                    is_pub: parts[2] == "1",
                    fields,
                    invariant,
                });
                idx += 1;
            }
            "INV" if parts.len() >= 6 => {
                module.invariants.push(MirInvariant {
                    name: unescape_tsv(parts[1])?,
                    cause: unescape_tsv(parts[2])?,
                    require_expr: decode_expr(parts[3])?,
                    effect: unescape_tsv(parts[4])?,
                    severity: unescape_tsv(parts[5])?,
                });
                idx += 1;
            }
            "FN" if parts.len() >= 9 => {
                let name = unescape_tsv(parts[1])?;
                let is_pub = parts[2] == "1";
                let ret_type = MirType::parse_sig(&unescape_tsv(parts[3])?)?;
                let tr_ref = unescape_tsv(parts[5])?;
                let transport = match parts[4] {
                    "normal" => MirTransport::Normal,
                    "wasm" => MirTransport::Wasm,
                    "ffi" => MirTransport::Ffi(tr_ref),
                    "bus" => MirTransport::Bus(tr_ref),
                    other => return Err(format!("알 수 없는 함수 transport: '{other}'")),
                };
                let mut effects = Vec::new();
                if !parts[6].is_empty() {
                    for e in parts[6].split(',') {
                        effects.push(
                            EffectKind::from_name(e)
                                .ok_or_else(|| format!("알 수 없는 effect: '{e}'"))?,
                        );
                    }
                }
                let interface_sha256 = unescape_tsv(parts[7])?;
                let body_sha256 = unescape_tsv(parts[8])?;
                idx += 1;

                let mut params = Vec::new();
                let mut requires = Vec::new();
                let mut ensures = Vec::new();
                let mut body = Vec::new();
                let mut closed = false;
                while idx < body_lines.len() {
                    let sub = body_lines[idx];
                    if sub == "ENDFN" {
                        idx += 1;
                        closed = true;
                        break;
                    }
                    let sp: Vec<&str> = sub.split('\t').collect();
                    match sp[0] {
                        "PAR" if sp.len() >= 3 => {
                            params.push(MirParam {
                                name: unescape_tsv(sp[1])?,
                                ty: MirType::parse_sig(&unescape_tsv(sp[2])?)?,
                            });
                            idx += 1;
                        }
                        "REQ" if sp.len() >= 2 => {
                            requires.push(decode_expr(sp[1])?);
                            idx += 1;
                        }
                        "TOT" => {
                            ensures.push(MirContractClause {
                                kind: MirContractKind::Total,
                                expr: MirExpr::Bool(true),
                            });
                            idx += 1;
                        }
                        "ENS" if sp.len() >= 3 => {
                            let binder = unescape_tsv(sp[1])?;
                            ensures.push(MirContractClause {
                                kind: MirContractKind::Ensures {
                                    ok_binder: if binder.is_empty() { None } else { Some(binder) },
                                },
                                expr: decode_expr(sp[2])?,
                            });
                            idx += 1;
                        }
                        "STM" => {
                            let mut stmts = decode_stmts(body_lines, &mut idx, &[])?;
                            body.append(&mut stmts);
                        }
                        _ => return Err(format!("함수 '{name}' 내부의 잘못된 MIR 라인: '{sub}'")),
                    }
                }
                if !closed {
                    return Err(format!("함수 '{name}'의 ENDFN 종결자가 누락되었습니다."));
                }
                module.functions.push(MirFunction {
                    name,
                    is_pub,
                    params,
                    ret_type,
                    effects,
                    requires,
                    ensures,
                    body,
                    transport,
                    interface_sha256,
                    body_sha256,
                });
            }
            "WIR" if parts.len() >= 10 => {
                let opt = |s: &str| -> Result<Option<String>, String> {
                    let u = unescape_tsv(s)?;
                    Ok(if u.is_empty() { None } else { Some(u) })
                };
                module.wires.push(MirWire {
                    name: unescape_tsv(parts[1])?,
                    from_topic: unescape_tsv(parts[2])?,
                    taint_level: unescape_tsv(parts[3])?,
                    guard_policy: opt(parts[4])?,
                    sanitize_fn: opt(parts[5])?,
                    map_fn: opt(parts[6])?,
                    check_inv: opt(parts[7])?,
                    to_topic: unescape_tsv(parts[8])?,
                    on_error: opt(parts[9])?,
                });
                idx += 1;
            }
            "ASM" if parts.len() >= 4 => {
                let kind = AssumptionKind::from_name(parts[1])
                    .ok_or_else(|| format!("알 수 없는 AssumptionKind: '{}'", parts[1]))?;
                module.assumptions.push(MirAssumption {
                    kind,
                    subject: unescape_tsv(parts[2])?,
                    detail: unescape_tsv(parts[3])?,
                });
                idx += 1;
            }
            _ => return Err(format!("알 수 없는 SN-MIR 레코드입니다: '{line}'")),
        }
    }

    Ok(module)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mir_roundtrip_and_tamper_detection() {
        let m = MirModule {
            name: "demo".to_string(),
            uses: vec!["score.core".to_string()],
            policies: vec![MirPolicy {
                name: "edge".to_string(),
                taint_denies: vec![("untrusted".to_string(), vec!["shell".to_string()])],
                allowed_caps: vec!["bus_emit".to_string()],
                denied_caps: vec![],
                quotas: vec![("timeout_ms".to_string(), 200)],
            }],
            structs: vec![MirStruct {
                name: "Clip".to_string(),
                is_pub: true,
                fields: vec![("score".to_string(), MirType::I32)],
                invariant: Some(MirExpr::Binary(
                    MirBinOp::Ge,
                    Box::new(MirExpr::Var("score".to_string())),
                    Box::new(MirExpr::Int(0)),
                )),
            }],
            functions: vec![MirFunction {
                name: "clamp_it".to_string(),
                is_pub: true,
                params: vec![MirParam { name: "x".to_string(), ty: MirType::I32 }],
                ret_type: MirType::I32,
                effects: vec![EffectKind::Pure],
                requires: vec![MirExpr::Binary(
                    MirBinOp::Ge,
                    Box::new(MirExpr::Var("x".to_string())),
                    Box::new(MirExpr::Int(0)),
                )],
                ensures: vec![MirContractClause {
                    kind: MirContractKind::Ensures { ok_binder: None },
                    expr: MirExpr::Binary(
                        MirBinOp::Ge,
                        Box::new(MirExpr::Var("result".to_string())),
                        Box::new(MirExpr::Int(0)),
                    ),
                }],
                body: vec![MirStmt::Return(Some(MirExpr::Var("x".to_string())))],
                transport: MirTransport::Wasm,
                interface_sha256: "if_hash".to_string(),
                body_sha256: "bd_hash".to_string(),
            }],
            invariants: vec![],
            wires: vec![],
            assumptions: vec![MirAssumption {
                kind: AssumptionKind::FfiAxiom,
                subject: "ext_fn".to_string(),
                detail: "테스트\t줄바꿈\n포함".to_string(),
            }],
            interface_sha256: "mod_if".to_string(),
            body_sha256: "mod_bd".to_string(),
            module_sha256: String::new(),
        };

        let (text, hash) = serialize_mir(&m);
        let decoded = deserialize_mir(&text).expect("라운드트립 성공해야 함");
        assert_eq!(decoded.module_sha256, hash);
        assert_eq!(decoded.assumptions[0].detail, "테스트\t줄바꿈\n포함");
        assert_eq!(decoded.functions[0].name, "clamp_it");

        // 1바이트 변조 시 즉시 거부
        let tampered = text.replace("clamp_it", "tampered");
        assert!(deserialize_mir(&tampered).is_err());

        // v1 헤더 하위 호환 역직렬화 확인
        let v1_body = text
            .lines()
            .take(text.lines().count() - 1)
            .collect::<Vec<_>>()
            .join("\n")
            .replacen("SNMIR\t2\t", "SNMIR\t1\t", 1);
        let v1_hash = sha256_hex(v1_body.as_bytes());
        let v1_text = format!("{v1_body}\nHASH\t{v1_hash}\n");
        let v1_dec = deserialize_mir(&v1_text).expect("v1 SNMIR 하위 호환 파싱 성공");
        assert_eq!(v1_dec.name, "demo");
    }
}
