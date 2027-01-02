//! Synapse Lang 재귀 하강 파서 (0-Dep)

use crate::ast::*;
use crate::config::*;
use crate::lexer::{Token, TokenKind};

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
    pending_gt: bool,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0, depth: 0, pending_gt: false }
    }

    fn expect_gt(&mut self) -> Result<(), Diagnostic> {
        if self.pending_gt {
            self.pending_gt = false;
            return Ok(());
        }
        if self.eat(&TokenKind::Gt) {
            return Ok(());
        }
        if self.eat(&TokenKind::Shr) {
            self.pending_gt = true;
            return Ok(());
        }
        let t = self.peek().clone();
        Err(self.err(
            t.span,
            format!("제네릭 타입 닫는 '>'가 필요하지만 '{:?}'가 왔습니다.", t.kind),
            "제네릭 타입 인자 목록을 '>'로 닫으세요.",
        ))
    }

    fn enter_depth(&mut self, span: Span) -> Result<(), Diagnostic> {
        if self.depth >= MAX_PARSE_DEPTH {
            return Err(self.err(
                span,
                format!("구문 중첩 깊이가 안전 상한({})을 초과했습니다.", MAX_PARSE_DEPTH),
                "과도하게 중첩된 괄호·블록·단항식을 분리하세요.",
            ));
        }
        self.depth += 1;
        Ok(())
    }

    fn leave_depth(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn peek_at(&self, offset: usize) -> &Token {
        self.tokens
            .get(self.pos + offset)
            .unwrap_or_else(|| self.tokens.last().unwrap())
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn check(&self, kind: &TokenKind) -> bool {
        std::mem::discriminant(&self.peek().kind) == std::mem::discriminant(kind)
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        if self.check(kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn err(&self, span: Span, msg: impl Into<String>, fix: impl Into<String>) -> Diagnostic {
        Diagnostic {
            code: ERR_PARSE.to_string(),
            id: "E_PARSE_SYNTAX".to_string(),
            line: span.line,
            col: span.col,
            message: msg.into(),
            fix: fix.into(),
        }
    }

    fn expect(&mut self, kind: &TokenKind, expected_label: &str) -> Result<Token, Diagnostic> {
        if self.check(kind) {
            Ok(self.advance())
        } else {
            let t = self.peek().clone();
            Err(self.err(
                t.span,
                format!("'{}' 토큰이 필요하지만 '{:?}'을(를) 만났습니다.", expected_label, t.kind),
                format!("해당 위치에 '{}'를 추가하거나 주변 구문을 확인하세요.", expected_label),
            ))
        }
    }

    fn expect_member_ident(&mut self) -> Result<(String, Span), Diagnostic> {
        let t = self.peek().clone();
        match t.kind {
            TokenKind::Ident(s) => {
                self.advance();
                Ok((s, t.span))
            }
            TokenKind::From => {
                self.advance();
                Ok(("from".to_string(), t.span))
            }
            _ => Err(self.err(
                t.span,
                format!("식별자가 필요하지만 '{:?}'을(를) 만났습니다.", t.kind),
                "유효한 식별자 이름을 입력하세요.",
            )),
        }
    }

    fn expect_ident(&mut self) -> Result<(String, Span), Diagnostic> {
        let t = self.peek().clone();
        if let TokenKind::Ident(name) = t.kind {
            self.advance();
            Ok((name, t.span))
        } else {
            Err(self.err(
                t.span,
                format!("식별자가 필요하지만 '{:?}'을(를) 만났습니다.", t.kind),
                "유효한 식별자 이름을 입력하세요.",
            ))
        }
    }

    pub fn parse_program(&mut self) -> Result<Program, Diagnostic> {
        let mut prog = Program {
            consts: Vec::new(),
            structs: Vec::new(),
            enums: Vec::new(),
            extern_fns: Vec::new(),
            functions: Vec::new(),
        };

        while !self.check(&TokenKind::Eof) {
            // Collect `#[never_panics]` / `#[total]` and skip `@fbip`, `@acyclic`, etc.
            let mut is_never_panics = false;
            let mut is_total = false;
            loop {
                if self.eat(&TokenKind::At) {
                    let _ = self.expect_ident()?;
                } else if let TokenKind::Attr(ref a) = self.peek().kind.clone() {
                    if a == "never_panics" {
                        is_never_panics = true;
                    } else if a == "total" {
                        is_total = true;
                        is_never_panics = true;
                    }
                    self.advance();
                } else {
                    break;
                }
            }

            if self.eat(&TokenKind::Use) {
                while !self.check(&TokenKind::Semi) && !self.check(&TokenKind::Eof) {
                    self.advance();
                }
                self.eat(&TokenKind::Semi);
                continue;
            }

            let is_pub = self.eat(&TokenKind::Pub);

            if self.eat(&TokenKind::Effect) {
                let _ = self.expect_ident()?;
                self.expect(&TokenKind::LBrace, "{")?;
                let mut depth = 1i32;
                while depth > 0 && !self.check(&TokenKind::Eof) {
                    if self.eat(&TokenKind::LBrace) { depth += 1; }
                    else if self.eat(&TokenKind::RBrace) { depth -= 1; }
                    else { self.advance(); }
                }
                continue;
            }

            if self.eat(&TokenKind::Const) {
                if self.eat(&TokenKind::Fn) {
                    let mut f = self.parse_fn(is_pub)?;
                    f.is_never_panics = is_never_panics;
                    f.is_total = is_total;
                    prog.functions.push(f);
                    continue;
                }
                let (name, span) = self.expect_ident()?;
                if self.eat(&TokenKind::Colon) {
                    let _ = self.parse_type()?;
                }
                self.expect(&TokenKind::Eq, "=")?;
                let value = self.parse_expr()?;
                self.expect(&TokenKind::Semi, ";")?;
                prog.consts.push(ConstDecl { name, value, span });
                continue;
            }

            if self.eat(&TokenKind::Eff) {
                self.expect(&TokenKind::Fn, "fn")?;
                let mut f = self.parse_fn(is_pub)?;
                f.is_never_panics = is_never_panics;
                f.is_total = is_total;
                prog.functions.push(f);
                continue;
            }

            if self.eat(&TokenKind::Struct) {
                prog.structs.push(self.parse_struct()?);
                continue;
            }

            if self.eat(&TokenKind::Enum) {
                prog.enums.push(self.parse_enum()?);
                continue;
            }

            if self.eat(&TokenKind::Impl) {
                if self.eat(&TokenKind::Lt) {
                    let mut gd = 1i32;
                    while gd > 0 && !self.check(&TokenKind::Eof) {
                        if self.eat(&TokenKind::Lt) { gd += 1; }
                        else if self.eat(&TokenKind::Gt) { gd -= 1; }
                        else { self.advance(); }
                    }
                }
                let (type_name, _) = self.expect_ident()?;
                if self.eat(&TokenKind::Lt) {
                    let mut gd = 1i32;
                    while gd > 0 && !self.check(&TokenKind::Eof) {
                        if self.eat(&TokenKind::Lt) { gd += 1; }
                        else if self.eat(&TokenKind::Gt) { gd -= 1; }
                        else { self.advance(); }
                    }
                }
                self.expect(&TokenKind::LBrace, "{")?;
                while !self.check(&TokenKind::RBrace) && !self.check(&TokenKind::Eof) {
                    let mut m_np = false;
                    let mut m_tot = false;
                    loop {
                        if self.eat(&TokenKind::At) {
                            let _ = self.expect_ident()?;
                        } else if let TokenKind::Attr(ref a) = self.peek().kind.clone() {
                            if a == "never_panics" { m_np = true; }
                            else if a == "total" { m_tot = true; m_np = true; }
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    let m_pub = self.eat(&TokenKind::Pub);
                    let _ = self.eat(&TokenKind::Const);
                    self.expect(&TokenKind::Fn, "fn")?;
                    let mut f = self.parse_fn(m_pub)?;
                    f.is_never_panics = m_np;
                    f.is_total = m_tot;
                    if let Some(p0) = f.params.first_mut() {
                        if p0.name == "self" {
                            if p0.ty.name == "&mut Self" {
                                p0.ty.name = format!("&mut {}", type_name);
                            } else if p0.ty.name == "&Self" {
                                p0.ty.name = format!("&{}", type_name);
                            } else if p0.ty.name == "Self" || p0.ty.name == "i64" {
                                p0.ty.name = type_name.clone();
                            }
                        }
                    }
                    f.name = format!("{}::{}", type_name, f.name);
                    prog.functions.push(f);
                }
                self.expect(&TokenKind::RBrace, "}")?;
                continue;
            }

            if self.eat(&TokenKind::Extern) {
                // `extern "C" [from "..."] { fn ...; }`
                if matches!(self.peek().kind, TokenKind::Str(_)) {
                    self.advance();
                }
                if self.eat(&TokenKind::From) && matches!(self.peek().kind, TokenKind::Str(_)) {
                    self.advance();
                }
                if self.eat(&TokenKind::LBrace) {
                    while !self.check(&TokenKind::RBrace) && !self.check(&TokenKind::Eof) {
                        if self.eat(&TokenKind::Fn) {
                            let (fname, _) = self.expect_ident()?;
                            prog.extern_fns.push(fname);
                        }
                        while !self.check(&TokenKind::Semi)
                            && !self.check(&TokenKind::RBrace)
                            && !self.check(&TokenKind::Eof)
                        {
                            self.advance();
                        }
                        self.eat(&TokenKind::Semi);
                    }
                    self.expect(&TokenKind::RBrace, "}")?;
                    continue;
                }
                // `pub extern "C" fn ...`
                if self.eat(&TokenKind::Fn) {
                    prog.functions.push(self.parse_fn(is_pub)?);
                    continue;
                }
            }

            if self.eat(&TokenKind::Fn) {
                let mut f = self.parse_fn(is_pub)?;
                f.is_never_panics = is_never_panics;
                f.is_total = is_total;
                prog.functions.push(f);
                continue;
            }

            let t = self.peek().clone();
            return Err(self.err(
                t.span,
                format!("최상위 선언 위치에서 예기치 않은 토큰 '{:?}'입니다.", t.kind),
                "`fn`, `pub fn`, `struct`, `enum`, `const`, `use` 선언으로 시작하세요.",
            ));
        }

        Ok(prog)
    }

    fn parse_struct(&mut self) -> Result<StructDecl, Diagnostic> {
        let (name, span) = self.expect_ident()?;
        if self.eat(&TokenKind::Lt) {
            let mut gd = 1i32;
            while gd > 0 && !self.check(&TokenKind::Eof) {
                if self.eat(&TokenKind::Lt) { gd += 1; }
                else if self.eat(&TokenKind::Gt) { gd -= 1; }
                else { self.advance(); }
            }
        }
        self.expect(&TokenKind::LBrace, "{")?;
        let mut fields = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.check(&TokenKind::Eof) {
            let _ = self.eat(&TokenKind::Pub);
            let (fname, _) = self.expect_ident()?;
            self.expect(&TokenKind::Colon, ":")?;
            let ty = self.parse_type()?;
            fields.push((fname, ty));
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RBrace, "}")?;
        Ok(StructDecl { name, fields, span })
    }

    fn parse_enum(&mut self) -> Result<EnumDecl, Diagnostic> {
        let (name, span) = self.expect_ident()?;
        if self.eat(&TokenKind::Lt) {
            let mut gd = 1i32;
            while gd > 0 && !self.check(&TokenKind::Eof) {
                if self.eat(&TokenKind::Lt) { gd += 1; }
                else if self.eat(&TokenKind::Gt) { gd -= 1; }
                else { self.advance(); }
            }
        }
        self.expect(&TokenKind::LBrace, "{")?;
        let mut variants = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.check(&TokenKind::Eof) {
            let (vname, _) = self.expect_ident()?;
            let mut arity = 0usize;
            if self.eat(&TokenKind::LParen) {
                while !self.check(&TokenKind::RParen) && !self.check(&TokenKind::Eof) {
                    let _ = self.parse_type()?;
                    arity += 1;
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RParen, ")")?;
            }
            variants.push((vname, arity));
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RBrace, "}")?;
        Ok(EnumDecl { name, variants, span })
    }

    fn parse_type(&mut self) -> Result<TypeRef, Diagnostic> {
        let span = self.peek().span;
        self.enter_depth(span)?;
        let res = self.parse_type_inner();
        self.leave_depth();
        res
    }

    fn parse_type_inner(&mut self) -> Result<TypeRef, Diagnostic> {
        if self.eat(&TokenKind::Amp) {
            let is_mut = self.eat(&TokenKind::Mut);
            let inner = self.parse_type()?;
            let prefix = if is_mut { "&mut " } else { "&" };
            return Ok(TypeRef {
                name: format!("{}{}", prefix, inner.name),
                security: inner.security,
            });
        }
        if self.eat(&TokenKind::LParen) {
            let mut parts = Vec::new();
            let mut sec = SecurityTag::Plain;
            while !self.check(&TokenKind::RParen) && !self.check(&TokenKind::Eof) {
                let t = self.parse_type()?;
                if t.security == SecurityTag::Secret {
                    sec = SecurityTag::Secret;
                } else if t.security == SecurityTag::Tainted && sec != SecurityTag::Secret {
                    sec = SecurityTag::Tainted;
                }
                parts.push(t.name);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RParen, ")")?;
            return Ok(TypeRef {
                name: format!("({})", parts.join(", ")),
                security: sec,
            });
        }
        if self.eat(&TokenKind::LBracket) {
            let elem = self.parse_type()?;
            let mut size_str = String::new();
            if self.eat(&TokenKind::Semi) {
                if let TokenKind::Int(n) = self.peek().kind {
                    size_str = format!("; {}", n);
                    self.advance();
                } else {
                    let _ = self.parse_expr()?;
                }
            }
            self.expect(&TokenKind::RBracket, "]")?;
            return Ok(TypeRef {
                name: format!("[{}{}]", elem.name, size_str),
                security: elem.security,
            });
        }
        let (base, _) = self.expect_ident()?;
        let mut security = SecurityTag::Plain;
        let mut name = base.clone();

        if matches!(base.as_str(), "Fn" | "FnMut" | "FnOnce") && self.eat(&TokenKind::LParen) {
            while !self.check(&TokenKind::RParen) && !self.check(&TokenKind::Eof) {
                let _ = self.parse_type()?;
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RParen, ")")?;
            if self.eat(&TokenKind::Arrow) {
                let _ = self.parse_type()?;
            }
            return Ok(TypeRef { name: base, security: SecurityTag::Plain });
        }
        if self.eat(&TokenKind::Lt) {
            let inner = self.parse_type()?;
            while self.eat(&TokenKind::Comma) {
                let _ = self.parse_type()?;
            }
            self.expect_gt()?;
            match base.as_str() {
                "Tainted" => {
                    security = SecurityTag::Tainted;
                    name = inner.name;
                }
                "Secret" => {
                    security = SecurityTag::Secret;
                    name = inner.name;
                }
                "Trusted" => {
                    security = SecurityTag::Trusted;
                    name = inner.name;
                }
                _ => {
                    name = format!("{}<{}>", base, inner.name);
                }
            }
        }
        Ok(TypeRef { name, security })
    }

    fn parse_fn(&mut self, is_pub: bool) -> Result<FnDecl, Diagnostic> {
        let (name, span) = self.expect_ident()?;
        // Optional generic params `<T>`
        if self.eat(&TokenKind::Lt) {
            while !self.check(&TokenKind::Gt) && !self.check(&TokenKind::Eof) {
                self.advance();
            }
            self.eat(&TokenKind::Gt);
        }
        self.expect(&TokenKind::LParen, "(")?;
        let mut params = Vec::new();
        while !self.check(&TokenKind::RParen) && !self.check(&TokenKind::Eof) {
            let is_ref = self.eat(&TokenKind::Amp);
            let is_mut = self.eat(&TokenKind::Mut);
            let (pname, pspan) = self.expect_ident()?;
            let ty = if self.eat(&TokenKind::Colon) {
                self.parse_type()?
            } else if pname == "self" {
                let tname = if is_ref && is_mut {
                    "&mut Self"
                } else if is_ref {
                    "&Self"
                } else {
                    "Self"
                };
                TypeRef { name: tname.to_string(), security: SecurityTag::Plain }
            } else {
                TypeRef { name: "i64".to_string(), security: SecurityTag::Plain }
            };
            let mutable = is_mut || ty.name.starts_with("&mut ");
            params.push(Param { name: pname, mutable, ty, span: pspan });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, ")")?;

        let ret_ty = if self.eat(&TokenKind::Arrow) {
            Some(self.parse_type()?)
        } else {
            None
        };

        let mut requires = Vec::new();
        let mut ensures = Vec::new();
        let mut effects_mask = EFF_PURE;
        let mut has_effects_clause = false;

        loop {
            if self.eat(&TokenKind::Requires) {
                self.expect(&TokenKind::LBrace, "{")?;
                requires.push(self.parse_expr()?);
                self.expect(&TokenKind::RBrace, "}")?;
            } else if self.eat(&TokenKind::Ensures) {
                self.expect(&TokenKind::LBrace, "{")?;
                ensures.push(self.parse_expr()?);
                self.expect(&TokenKind::RBrace, "}")?;
            } else if self.eat(&TokenKind::Effects) {
                has_effects_clause = true;
                self.expect(&TokenKind::LBrace, "{")?;
                while !self.check(&TokenKind::RBrace) && !self.check(&TokenKind::Eof) {
                    let (eff, _) = self.expect_ident()?;
                    effects_mask |= match eff.as_str() {
                        "pure" => EFF_PURE,
                        "io" => EFF_IO,
                        "mem" => EFF_MEM,
                        "gc" => EFF_GC,
                        "ffi" => EFF_FFI,
                        "fs" | "fs_read" | "fs_write" => EFF_FS,
                        "net" => EFF_NET,
                        "shell" => EFF_SHELL,
                        _ => 0,
                    };
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RBrace, "}")?;
            } else {
                break;
            }
        }

        let body = self.parse_block()?;
        Ok(FnDecl {
            name,
            is_pub,
            is_never_panics: false,
            is_total: false,
            params,
            ret_ty,
            requires,
            ensures,
            effects_mask,
            has_effects_clause,
            body,
            span,
        })
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        let span = self.peek().span;
        self.enter_depth(span)?;
        let res = self.parse_block_inner();
        self.leave_depth();
        res
    }

    fn parse_block_inner(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        self.expect(&TokenKind::LBrace, "{")?;
        let mut stmts = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.check(&TokenKind::Eof) {
            stmts.push(self.parse_stmt()?);
        }
        self.expect(&TokenKind::RBrace, "}")?;
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let span = self.peek().span;

        if self.eat(&TokenKind::Let) {
            let owned = self.eat(&TokenKind::Own);
            let mutable = self.eat(&TokenKind::Mut);
            let owned = owned || self.eat(&TokenKind::Own);
            if self.eat(&TokenKind::LParen) {
                let mut names = Vec::new();
                while !self.check(&TokenKind::RParen) && !self.check(&TokenKind::Eof) {
                    let elem_mut = self.eat(&TokenKind::Mut) || mutable;
                    let (n, _) = self.expect_ident()?;
                    names.push((n, elem_mut));
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RParen, ")")?;
                if self.eat(&TokenKind::Colon) {
                    let _ = self.parse_type()?;
                }
                self.expect(&TokenKind::Eq, "=")?;
                let value = self.parse_expr()?;
                self.expect(&TokenKind::Semi, ";")?;
                return Ok(Stmt::LetTuple { names, value, span });
            }
            let (name, _) = self.expect_ident()?;
            let ty = if self.eat(&TokenKind::Colon) {
                Some(self.parse_type()?)
            } else {
                None
            };
            self.expect(&TokenKind::Eq, "=")?;
            let value = self.parse_expr()?;
            self.expect(&TokenKind::Semi, ";")?;
            return Ok(Stmt::Let { name, mutable, owned, ty, value, span });
        }

        if self.eat(&TokenKind::If) {
            return self.parse_if_stmt(span);
        }

        if self.eat(&TokenKind::For) {
            if self.eat(&TokenKind::LParen) {
                let (v1, _) = self.expect_ident()?;
                self.expect(&TokenKind::Comma, ",")?;
                let (v2, _) = self.expect_ident()?;
                self.expect(&TokenKind::RParen, ")")?;
                self.expect(&TokenKind::In, "in")?;
                let iter = self.parse_expr()?;
                let body = self.parse_block()?;
                return Ok(Stmt::ForIn { var: v1, var2: Some(v2), iter, body, span });
            }
            let (var, _) = self.expect_ident()?;
            self.expect(&TokenKind::In, "in")?;
            let start = self.parse_expr()?;
            if self.eat(&TokenKind::DotDotEq) {
                let end = self.parse_expr()?;
                let body = self.parse_block()?;
                return Ok(Stmt::For { var, start, end, inclusive: true, body, span });
            } else if self.eat(&TokenKind::DotDot) {
                let end = self.parse_expr()?;
                let body = self.parse_block()?;
                return Ok(Stmt::For { var, start, end, inclusive: false, body, span });
            } else {
                let body = self.parse_block()?;
                return Ok(Stmt::ForIn { var, var2: None, iter: start, body, span });
            }
        }

        if self.eat(&TokenKind::While) {
            let cond = self.parse_expr()?;
            let mut invariant = None;
            let mut decreases = None;
            loop {
                if self.eat(&TokenKind::Invariant) {
                    self.expect(&TokenKind::LBrace, "{")?;
                    invariant = Some(self.parse_expr()?);
                    self.expect(&TokenKind::RBrace, "}")?;
                } else if self.eat(&TokenKind::Decreases) {
                    self.expect(&TokenKind::LBrace, "{")?;
                    decreases = Some(self.parse_expr()?);
                    self.expect(&TokenKind::RBrace, "}")?;
                } else {
                    break;
                }
            }
            let body = self.parse_block()?;
            return Ok(Stmt::While { cond, invariant, decreases, body, span });
        }

        if self.eat(&TokenKind::Prove) {
            self.expect(&TokenKind::LBrace, "{")?;
            let expr = self.parse_expr()?;
            self.expect(&TokenKind::RBrace, "}")?;
            self.eat(&TokenKind::Semi);
            return Ok(Stmt::Prove { expr, span });
        }

        if self.eat(&TokenKind::Loop) {
            let body = self.parse_block()?;
            return Ok(Stmt::Loop { body, span });
        }

        if self.eat(&TokenKind::Match) {
            let subject = self.parse_expr()?;
            let arms = self.parse_match_arms()?;
            return Ok(Stmt::Match { subject, arms, span });
        }

        if self.eat(&TokenKind::Defer) {
            let body = if self.check(&TokenKind::LBrace) {
                self.parse_block()?
            } else {
                let expr = self.parse_expr()?;
                self.expect(&TokenKind::Semi, ";")?;
                vec![Stmt::ExprStmt { expr, span }]
            };
            return Ok(Stmt::Defer { body, span });
        }

        if self.eat(&TokenKind::Region) {
            let body = self.parse_block()?;
            return Ok(Stmt::Region { body, span });
        }

        if self.eat(&TokenKind::Unsafe) {
            let body = self.parse_block()?;
            return Ok(Stmt::Unsafe { body, span });
        }

        if self.eat(&TokenKind::Break) {
            self.expect(&TokenKind::Semi, ";")?;
            return Ok(Stmt::Break { span });
        }

        if self.eat(&TokenKind::Continue) {
            self.expect(&TokenKind::Semi, ";")?;
            return Ok(Stmt::Continue { span });
        }

        if self.eat(&TokenKind::Return) {
            if self.eat(&TokenKind::Semi) {
                return Ok(Stmt::Return { value: None, span });
            }
            let value = self.parse_expr()?;
            self.expect(&TokenKind::Semi, ";")?;
            return Ok(Stmt::Return { value: Some(value), span });
        }

        // Deref assignment: `*expr = value;`
        if self.check(&TokenKind::Star) {
            let save = self.pos;
            self.advance();
            if let Ok(target) = self.parse_unary() {
                if self.eat(&TokenKind::Eq) {
                    let value = self.parse_expr()?;
                    self.expect(&TokenKind::Semi, ";")?;
                    return Ok(Stmt::DerefAssign { target, value, span });
                }
            }
            self.pos = save;
        }

        // Assignment lookahead: `ident = expr;`, `ident.field = expr;`, `ident[idx] = expr;`
        if let TokenKind::Ident(name) = self.peek().kind.clone() {
            if matches!(self.peek_at(1).kind, TokenKind::Eq) {
                self.advance();
                self.advance();
                let value = self.parse_expr()?;
                self.expect(&TokenKind::Semi, ";")?;
                return Ok(Stmt::Assign { name, value, span });
            }
            if matches!(self.peek_at(1).kind, TokenKind::Dot)
                && matches!(self.peek_at(2).kind, TokenKind::Ident(_) | TokenKind::Int(_))
                && matches!(self.peek_at(3).kind, TokenKind::Eq)
            {
                self.advance();
                self.advance();
                let field = match self.peek().kind.clone() {
                    TokenKind::Int(idx) => {
                        self.advance();
                        idx.to_string()
                    }
                    _ => self.expect_ident()?.0,
                };
                self.advance();
                let value = self.parse_expr()?;
                self.expect(&TokenKind::Semi, ";")?;
                return Ok(Stmt::FieldAssign { obj: name, field, value, span });
            }
            if matches!(self.peek_at(1).kind, TokenKind::LBracket) {
                let save = self.pos;
                self.advance();
                self.advance();
                if let Ok(index) = self.parse_expr() {
                    if self.eat(&TokenKind::RBracket) && self.eat(&TokenKind::Eq) {
                        let value = self.parse_expr()?;
                        self.expect(&TokenKind::Semi, ";")?;
                        return Ok(Stmt::IndexAssign { obj: name, index, value, span });
                    }
                }
                self.pos = save;
            }
        }

        let expr = self.parse_expr()?;
        // Trailing expression without `;` allowed right before `}` (for if-expr/closure blocks)
        if !self.check(&TokenKind::RBrace) {
            self.expect(&TokenKind::Semi, ";")?;
        }
        Ok(Stmt::ExprStmt { expr, span })
    }

    /// 문장 `if / else if / else` 체인을 O(1) 스택 프레임으로 반복 파싱하면서 `MAX_PARSE_DEPTH` 상한을 강제한다.
    fn parse_if_stmt(&mut self, first_span: Span) -> Result<Stmt, Diagnostic> {
        let mut entered = 0usize;
        let res = self.parse_if_stmt_inner(first_span, &mut entered);
        self.depth = self.depth.saturating_sub(entered);
        res
    }

    fn parse_if_stmt_inner(
        &mut self,
        first_span: Span,
        entered: &mut usize,
    ) -> Result<Stmt, Diagnostic> {
        let mut branches: Vec<(Expr, Vec<Stmt>, Span)> = Vec::new();
        let mut cur_span = first_span;

        loop {
            let cond = self.parse_expr()?;
            let then_body = self.parse_block()?;
            branches.push((cond, then_body, cur_span));

            if self.eat(&TokenKind::Else) {
                if self.eat(&TokenKind::If) {
                    cur_span = self.peek().span;
                    self.enter_depth(cur_span)?;
                    *entered += 1;
                    continue;
                }
                let mut else_body = self.parse_block()?;
                while let Some((c, t, sp)) = branches.pop() {
                    else_body = vec![Stmt::If {
                        cond: c,
                        then_body: t,
                        else_body,
                        span: sp,
                    }];
                }
                return Ok(else_body.pop().unwrap());
            }

            let mut else_body = Vec::new();
            while let Some((c, t, sp)) = branches.pop() {
                else_body = vec![Stmt::If {
                    cond: c,
                    then_body: t,
                    else_body,
                    span: sp,
                }];
            }
            return Ok(else_body.pop().unwrap());
        }
    }

    /// 표현식 `if / else if / else` 체인을 O(1) 스택 프레임으로 반복 파싱하면서 `MAX_PARSE_DEPTH` 상한을 강제한다.
    fn parse_if_expr(&mut self, first_span: Span) -> Result<Expr, Diagnostic> {
        let mut entered = 0usize;
        let res = self.parse_if_expr_inner(first_span, &mut entered);
        self.depth = self.depth.saturating_sub(entered);
        res
    }

    fn parse_if_expr_inner(
        &mut self,
        first_span: Span,
        entered: &mut usize,
    ) -> Result<Expr, Diagnostic> {
        let mut branches: Vec<(Expr, Vec<Stmt>, Span)> = Vec::new();
        let mut cur_span = first_span;

        loop {
            let cond = self.parse_expr()?;
            let then_branch = self.parse_block()?;
            branches.push((cond, then_branch, cur_span));

            if self.eat(&TokenKind::Else) {
                if self.eat(&TokenKind::If) {
                    cur_span = self.peek().span;
                    self.enter_depth(cur_span)?;
                    *entered += 1;
                    continue;
                }
                let mut else_branch = self.parse_block()?;
                while let Some((c, t, sp)) = branches.pop() {
                    let e = Expr::IfExpr {
                        cond: Box::new(c),
                        then_branch: t,
                        else_branch,
                        span: sp,
                    };
                    if branches.is_empty() {
                        return Ok(e);
                    }
                    else_branch = vec![Stmt::ExprStmt { expr: e, span: sp }];
                }
                unreachable!();
            }

            let mut else_branch = Vec::new();
            while let Some((c, t, sp)) = branches.pop() {
                let e = Expr::IfExpr {
                    cond: Box::new(c),
                    then_branch: t,
                    else_branch,
                    span: sp,
                };
                if branches.is_empty() {
                    return Ok(e);
                }
                else_branch = vec![Stmt::ExprStmt { expr: e, span: sp }];
            }
            unreachable!();
        }
    }

    fn parse_match_arms(&mut self) -> Result<Vec<MatchArm>, Diagnostic> {
        self.expect(&TokenKind::LBrace, "{")?;
        let mut arms = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.check(&TokenKind::Eof) {
            let arm_span = self.peek().span;
            let pattern = self.parse_match_pattern()?;
            let guard = if self.eat(&TokenKind::If) {
                Some(self.parse_expr()?)
            } else {
                None
            };
            self.expect(&TokenKind::FatArrow, "=>")?;
            let body = if self.check(&TokenKind::LBrace) {
                self.parse_block()?
            } else {
                let expr = self.parse_expr()?;
                vec![Stmt::ExprStmt { expr, span: arm_span }]
            };
            self.eat(&TokenKind::Comma);
            arms.push(MatchArm { pattern, guard, body, span: arm_span });
        }
        self.expect(&TokenKind::RBrace, "}")?;
        Ok(arms)
    }

    fn parse_match_pattern(&mut self) -> Result<MatchPattern, Diagnostic> {
        let first = self.parse_match_atom()?;
        if !self.check(&TokenKind::Pipe) {
            return Ok(first);
        }
        let mut alts = vec![first];
        while self.eat(&TokenKind::Pipe) {
            alts.push(self.parse_match_atom()?);
        }
        Ok(MatchPattern::Or(alts))
    }

    fn parse_match_atom(&mut self) -> Result<MatchPattern, Diagnostic> {
        if let TokenKind::Int(v) = self.peek().kind {
            self.advance();
            return self.maybe_range_pattern(v);
        }
        if self.eat(&TokenKind::Minus) {
            if let TokenKind::Int(v) = self.peek().kind {
                self.advance();
                return self.maybe_range_pattern(-v);
            }
        }
        if self.eat(&TokenKind::True) {
            return Ok(MatchPattern::Bool(true));
        }
        if self.eat(&TokenKind::False) {
            return Ok(MatchPattern::Bool(false));
        }
        if let TokenKind::Str(s) = self.peek().kind.clone() {
            self.advance();
            return Ok(MatchPattern::Str(s));
        }
        if self.eat(&TokenKind::LParen) {
            let mut pats = Vec::new();
            while !self.check(&TokenKind::RParen) && !self.check(&TokenKind::Eof) {
                pats.push(self.parse_match_pattern()?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RParen, ")")?;
            return Ok(MatchPattern::Tuple(pats));
        }
        let (first, _) = self.expect_ident()?;
        if first == "_" {
            return Ok(MatchPattern::Wildcard);
        }
        let (enum_name, variant) = if self.eat(&TokenKind::ColonColon) {
            let (v, _) = self.expect_ident()?;
            (Some(first), v)
        } else {
            (None, first)
        };
        let mut bindings = Vec::new();
        if self.eat(&TokenKind::LParen) {
            while !self.check(&TokenKind::RParen) && !self.check(&TokenKind::Eof) {
                let (b, _) = self.expect_ident()?;
                bindings.push(b);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RParen, ")")?;
        }
        Ok(MatchPattern::EnumVariant { enum_name, variant, bindings })
    }

    fn maybe_range_pattern(&mut self, start: i64) -> Result<MatchPattern, Diagnostic> {
        let inclusive = if self.eat(&TokenKind::DotDotEq) {
            Some(true)
        } else if self.eat(&TokenKind::DotDot) {
            Some(false)
        } else {
            None
        };
        if let Some(inc) = inclusive {
            let neg = self.eat(&TokenKind::Minus);
            if let TokenKind::Int(e) = self.peek().kind {
                self.advance();
                let end = if neg { -e } else { e };
                return Ok(MatchPattern::Range { start, end, inclusive: inc });
            }
            let t = self.peek().clone();
            return Err(self.err(
                t.span,
                "범위 패턴 끝값에는 정수 리터럴이 필요합니다.".to_string(),
                "예: `1..=10 => ...` 형태로 작성하세요.",
            ));
        }
        Ok(MatchPattern::Int(start))
    }

    fn parse_expr(&mut self) -> Result<Expr, Diagnostic> {
        let span = self.peek().span;
        self.enter_depth(span)?;
        let res = self.parse_or();
        self.leave_depth();
        res
    }

    fn parse_or(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_and()?;
        let mut chain = 0usize;
        while self.eat(&TokenKind::PipePipe) {
            let span = left.span();
            self.enter_depth(span)?;
            chain += 1;
            let right = match self.parse_and() {
                Ok(r) => r,
                Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
            };
            left = Expr::Binary { op: BinOp::Or, left: Box::new(left), right: Box::new(right), span };
        }
        for _ in 0..chain { self.leave_depth(); }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_bitor()?;
        let mut chain = 0usize;
        while self.eat(&TokenKind::AmpAmp) {
            let span = left.span();
            self.enter_depth(span)?;
            chain += 1;
            let right = match self.parse_bitor() {
                Ok(r) => r,
                Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
            };
            left = Expr::Binary { op: BinOp::And, left: Box::new(left), right: Box::new(right), span };
        }
        for _ in 0..chain { self.leave_depth(); }
        Ok(left)
    }

    fn parse_bitor(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_bitxor()?;
        let mut chain = 0usize;
        while self.eat(&TokenKind::Pipe) {
            let span = left.span();
            self.enter_depth(span)?;
            chain += 1;
            let right = match self.parse_bitxor() {
                Ok(r) => r,
                Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
            };
            left = Expr::Binary { op: BinOp::BitOr, left: Box::new(left), right: Box::new(right), span };
        }
        for _ in 0..chain { self.leave_depth(); }
        Ok(left)
    }

    fn parse_bitxor(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_bitand()?;
        let mut chain = 0usize;
        while self.eat(&TokenKind::Caret) {
            let span = left.span();
            self.enter_depth(span)?;
            chain += 1;
            let right = match self.parse_bitand() {
                Ok(r) => r,
                Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
            };
            left = Expr::Binary { op: BinOp::BitXor, left: Box::new(left), right: Box::new(right), span };
        }
        for _ in 0..chain { self.leave_depth(); }
        Ok(left)
    }

    fn parse_bitand(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_eq()?;
        let mut chain = 0usize;
        while self.eat(&TokenKind::Amp) {
            let span = left.span();
            self.enter_depth(span)?;
            chain += 1;
            let right = match self.parse_eq() {
                Ok(r) => r,
                Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
            };
            left = Expr::Binary { op: BinOp::BitAnd, left: Box::new(left), right: Box::new(right), span };
        }
        for _ in 0..chain { self.leave_depth(); }
        Ok(left)
    }

    fn parse_eq(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_cmp()?;
        let mut chain = 0usize;
        loop {
            let op = if self.eat(&TokenKind::EqEq) {
                BinOp::Eq
            } else if self.eat(&TokenKind::BangEq) {
                BinOp::Ne
            } else {
                break;
            };
            let span = left.span();
            self.enter_depth(span)?;
            chain += 1;
            let right = match self.parse_cmp() {
                Ok(r) => r,
                Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
            };
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right), span };
        }
        for _ in 0..chain { self.leave_depth(); }
        Ok(left)
    }

    fn parse_cmp(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_shift()?;
        let mut chain = 0usize;
        loop {
            let op = if self.eat(&TokenKind::Lt) {
                BinOp::Lt
            } else if self.eat(&TokenKind::Le) {
                BinOp::Le
            } else if self.eat(&TokenKind::Gt) {
                BinOp::Gt
            } else if self.eat(&TokenKind::Ge) {
                BinOp::Ge
            } else {
                break;
            };
            let span = left.span();
            self.enter_depth(span)?;
            chain += 1;
            let right = match self.parse_shift() {
                Ok(r) => r,
                Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
            };
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right), span };
        }
        for _ in 0..chain { self.leave_depth(); }
        Ok(left)
    }

    fn parse_shift(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_add()?;
        let mut chain = 0usize;
        loop {
            let op = if self.eat(&TokenKind::Shl) {
                BinOp::Shl
            } else if self.eat(&TokenKind::Shr) {
                BinOp::Shr
            } else {
                break;
            };
            let span = left.span();
            self.enter_depth(span)?;
            chain += 1;
            let right = match self.parse_add() {
                Ok(r) => r,
                Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
            };
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right), span };
        }
        for _ in 0..chain { self.leave_depth(); }
        Ok(left)
    }

    fn parse_add(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_mul()?;
        let mut chain = 0usize;
        loop {
            let op = if self.eat(&TokenKind::Plus) {
                BinOp::Add
            } else if self.eat(&TokenKind::Minus) {
                BinOp::Sub
            } else {
                break;
            };
            let span = left.span();
            self.enter_depth(span)?;
            chain += 1;
            let right = match self.parse_mul() {
                Ok(r) => r,
                Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
            };
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right), span };
        }
        for _ in 0..chain { self.leave_depth(); }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_unary()?;
        let mut chain = 0usize;
        loop {
            let op = if self.eat(&TokenKind::Star) {
                BinOp::Mul
            } else if self.eat(&TokenKind::Slash) {
                BinOp::Div
            } else if self.eat(&TokenKind::Percent) {
                BinOp::Rem
            } else {
                break;
            };
            let span = left.span();
            self.enter_depth(span)?;
            chain += 1;
            let right = match self.parse_unary() {
                Ok(r) => r,
                Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
            };
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right), span };
        }
        for _ in 0..chain { self.leave_depth(); }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, Diagnostic> {
        let span = self.peek().span;
        if self.eat(&TokenKind::Minus) {
            self.enter_depth(span)?;
            let res = self.parse_unary();
            self.leave_depth();
            let operand = res?;
            return Ok(Expr::Unary { op: UnaryOp::Neg, operand: Box::new(operand), span });
        }
        if self.eat(&TokenKind::Bang) {
            self.enter_depth(span)?;
            let res = self.parse_unary();
            self.leave_depth();
            let operand = res?;
            return Ok(Expr::Unary { op: UnaryOp::Not, operand: Box::new(operand), span });
        }
        if self.eat(&TokenKind::Amp) {
            let mutable = self.eat(&TokenKind::Mut);
            let (name, _) = self.expect_ident()?;
            return Ok(Expr::AddrOf { name, mutable, span });
        }
        if self.eat(&TokenKind::Star) {
            self.enter_depth(span)?;
            let res = self.parse_unary();
            self.leave_depth();
            let operand = res?;
            return Ok(Expr::Deref { operand: Box::new(operand), span });
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_primary()?;
        let mut chain = 0usize;
        loop {
            let span = expr.span();
            if self.eat(&TokenKind::Dot) {
                self.enter_depth(span)?;
                chain += 1;
                let field = match self.peek().kind.clone() {
                    TokenKind::Int(idx) => {
                        self.advance();
                        idx.to_string()
                    }
                    _ => match self.expect_member_ident() {
                        Ok((v, _)) => v,
                        Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
                    },
                };
                expr = Expr::Field { obj: Box::new(expr), field, span };
            } else if self.eat(&TokenKind::LBracket) {
                self.enter_depth(span)?;
                chain += 1;
                // Slice `[a..b]`, `[a..=b]`, `[..b]`, `[a..]`, `[..]` vs Index `[idx]`
                let res_expr = if self.check(&TokenKind::DotDot) || self.check(&TokenKind::DotDotEq) {
                    let inclusive = self.eat(&TokenKind::DotDotEq);
                    if !inclusive { self.advance(); }
                    let end = if self.check(&TokenKind::RBracket) {
                        None
                    } else {
                        match self.parse_expr() {
                            Ok(v) => Some(Box::new(v)),
                            Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
                        }
                    };
                    Expr::Slice { obj: Box::new(expr), start: None, end, inclusive, span }
                } else {
                    let first = match self.parse_expr() {
                        Ok(v) => v,
                        Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
                    };
                    if self.check(&TokenKind::DotDot) || self.check(&TokenKind::DotDotEq) {
                        let inclusive = self.eat(&TokenKind::DotDotEq);
                        if !inclusive { self.advance(); }
                        let end = if self.check(&TokenKind::RBracket) {
                            None
                        } else {
                            match self.parse_expr() {
                                Ok(v) => Some(Box::new(v)),
                                Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
                            }
                        };
                        Expr::Slice {
                            obj: Box::new(expr),
                            start: Some(Box::new(first)),
                            end,
                            inclusive,
                            span,
                        }
                    } else {
                        Expr::Index { obj: Box::new(expr), index: Box::new(first), span }
                    }
                };
                if let Err(e) = self.expect(&TokenKind::RBracket, "]") {
                    for _ in 0..chain { self.leave_depth(); }
                    return Err(e);
                }
                expr = res_expr;
            } else if matches!(self.peek().kind, TokenKind::ColonColon)
                && matches!(self.peek_at(1).kind, TokenKind::Lt)
            {
                self.advance();
                self.advance();
                let mut gd = 1i32;
                while gd > 0 && !self.check(&TokenKind::Eof) {
                    if self.eat(&TokenKind::Lt) { gd += 1; }
                    else if self.eat(&TokenKind::Gt) { gd -= 1; }
                    else { self.advance(); }
                }
            } else if self.eat(&TokenKind::LParen) {
                self.enter_depth(span)?;
                chain += 1;
                let args = match self.parse_arg_list() {
                    Ok(v) => v,
                    Err(e) => { for _ in 0..chain { self.leave_depth(); } return Err(e); }
                };
                expr = match expr {
                    Expr::Ident { name, .. } => Expr::Call { callee: name, args, span },
                    other => Expr::CallExpr { callee: Box::new(other), args, span },
                };
            } else {
                break;
            }
        }
        for _ in 0..chain { self.leave_depth(); }
        Ok(expr)
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Expr>, Diagnostic> {
        let mut args = Vec::new();
        while !self.check(&TokenKind::RParen) && !self.check(&TokenKind::Eof) {
            args.push(self.parse_expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, ")")?;
        Ok(args)
    }

    fn parse_primary(&mut self) -> Result<Expr, Diagnostic> {
        let t = self.peek().clone();
        match t.kind {
            TokenKind::Int(value) => {
                self.advance();
                Ok(Expr::Int { value, span: t.span })
            }
            TokenKind::Float(value) => {
                self.advance();
                Ok(Expr::Float { value, span: t.span })
            }
            TokenKind::F128Lit(raw) => {
                self.advance();
                Ok(Expr::F128Lit { raw, span: t.span })
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr::Bool { value: true, span: t.span })
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr::Bool { value: false, span: t.span })
            }
            TokenKind::Str(value) => {
                self.advance();
                Ok(Expr::Str { value, span: t.span })
            }
            TokenKind::LParen => {
                self.advance();
                if self.eat(&TokenKind::RParen) {
                    return Ok(Expr::TupleLit { items: Vec::new(), span: t.span });
                }
                let first = self.parse_expr()?;
                if self.eat(&TokenKind::Comma) {
                    let mut items = vec![first];
                    while !self.check(&TokenKind::RParen) && !self.check(&TokenKind::Eof) {
                        items.push(self.parse_expr()?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RParen, ")")?;
                    return Ok(Expr::TupleLit { items, span: t.span });
                }
                self.expect(&TokenKind::RParen, ")")?;
                Ok(first)
            }
            TokenKind::LBracket => {
                self.advance();
                let mut items = Vec::new();
                while !self.check(&TokenKind::RBracket) && !self.check(&TokenKind::Eof) {
                    items.push(self.parse_expr()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RBracket, "]")?;
                Ok(Expr::ArrayLit { items, span: t.span })
            }
            TokenKind::If => {
                self.advance();
                self.parse_if_expr(t.span)
            }
            TokenKind::Match => {
                self.advance();
                let subject = self.parse_expr()?;
                let arms = self.parse_match_arms()?;
                Ok(Expr::MatchExpr { subject: Box::new(subject), arms, span: t.span })
            }
            TokenKind::Perform => {
                self.advance();
                let (effect, _) = self.expect_ident()?;
                self.expect(&TokenKind::ColonColon, "::")?;
                let (op, _) = self.expect_ident()?;
                self.expect(&TokenKind::LParen, "(")?;
                let args = self.parse_arg_list()?;
                Ok(Expr::Perform { effect, op, args, span: t.span })
            }
            TokenKind::Handle => {
                self.advance();
                let body = self.parse_block()?;
                self.expect(&TokenKind::With, "with")?;
                self.expect(&TokenKind::LBrace, "{")?;
                let mut arms = Vec::new();
                while !self.check(&TokenKind::RBrace) && !self.check(&TokenKind::Eof) {
                    let arm_span = self.peek().span;
                    let (effect, _) = self.expect_ident()?;
                    self.expect(&TokenKind::ColonColon, "::")?;
                    let (op, _) = self.expect_ident()?;
                    self.expect(&TokenKind::LParen, "(")?;
                    let mut all_params = Vec::new();
                    while !self.check(&TokenKind::RParen) && !self.check(&TokenKind::Eof) {
                        let (pn, _) = self.expect_ident()?;
                        all_params.push(pn);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RParen, ")")?;
                    let cont_name = all_params.pop().unwrap_or_else(|| "k".to_string());
                    self.expect(&TokenKind::FatArrow, "=>")?;
                    let arm_body = if self.check(&TokenKind::LBrace) {
                        self.parse_block()?
                    } else {
                        let e = self.parse_expr()?;
                        vec![Stmt::ExprStmt { expr: e, span: arm_span }]
                    };
                    self.eat(&TokenKind::Comma);
                    arms.push(HandleArm {
                        effect,
                        op,
                        arg_names: all_params,
                        cont_name,
                        body: arm_body,
                        span: arm_span,
                    });
                }
                self.expect(&TokenKind::RBrace, "}")?;
                Ok(Expr::Handle { body, arms, span: t.span })
            }
            TokenKind::Pipe | TokenKind::PipePipe => {
                let mut params = Vec::new();
                let mut param_types = Vec::new();
                if self.eat(&TokenKind::PipePipe) {
                    // 0-param closure `|| expr`
                } else {
                    self.advance();
                    while !self.check(&TokenKind::Pipe) && !self.check(&TokenKind::Eof) {
                        let (pname, _) = self.expect_ident()?;
                        let pty = if self.eat(&TokenKind::Colon) {
                            Some(self.parse_type()?)
                        } else {
                            None
                        };
                        params.push(pname);
                        param_types.push(pty);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    self.expect(&TokenKind::Pipe, "|")?;
                }
                let body = if self.check(&TokenKind::LBrace) {
                    self.parse_block()?
                } else {
                    let e = self.parse_expr()?;
                    vec![Stmt::Return { value: Some(e), span: t.span }]
                };
                Ok(Expr::Closure { params, param_types, body, span: t.span })
            }
            TokenKind::Ident(name) => {
                self.advance();
                if name == "move" && matches!(self.peek().kind, TokenKind::Pipe | TokenKind::PipePipe) {
                    return self.parse_primary();
                }
                if matches!(self.peek().kind, TokenKind::ColonColon)
                    && matches!(self.peek_at(1).kind, TokenKind::Lt)
                {
                    self.advance();
                    self.advance();
                    let mut gd = 1i32;
                    while gd > 0 && !self.check(&TokenKind::Eof) {
                        if self.eat(&TokenKind::Lt) { gd += 1; }
                        else if self.eat(&TokenKind::Gt) { gd -= 1; }
                        else { self.advance(); }
                    }
                }
                if self.eat(&TokenKind::ColonColon) {
                    let (variant, _) = self.expect_member_ident()?;
                    let args = if self.eat(&TokenKind::LParen) {
                        self.parse_arg_list()?
                    } else {
                        Vec::new()
                    };
                    return Ok(Expr::EnumLit {
                        enum_name: name,
                        variant,
                        args,
                        span: t.span,
                    });
                }
                // Struct literal `TypeName { field: expr, ... }` (only uppercase type names to avoid `if x { ... }` ambiguity!)
                if name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                    && self.check(&TokenKind::LBrace)
                    && (matches!(self.peek_at(1).kind, TokenKind::RBrace)
                        || (matches!(self.peek_at(1).kind, TokenKind::Ident(_))
                            && matches!(self.peek_at(2).kind, TokenKind::Colon)))
                {
                    self.advance();
                    let mut fields = Vec::new();
                    while !self.check(&TokenKind::RBrace) && !self.check(&TokenKind::Eof) {
                        let (fname, _) = self.expect_ident()?;
                        self.expect(&TokenKind::Colon, ":")?;
                        let val = self.parse_expr()?;
                        fields.push((fname, val));
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RBrace, "}")?;
                    return Ok(Expr::StructLit { name, fields, span: t.span });
                }
                Ok(Expr::Ident { name, span: t.span })
            }
            _ => Err(self.err(
                t.span,
                format!("표현식 위치에서 예기치 않은 토큰 '{:?}'입니다.", t.kind),
                "값, 식별자, 함수 호출 또는 괄호 표현식을 입력하세요.",
            )),
        }
    }
}
