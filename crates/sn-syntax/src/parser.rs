//! Synapse Lang (`.sn` v2.0) 재귀 하강 파서 (v1 완전 호환 + v2 계약/구조체/효과 지원)

use crate::ast::*;
use crate::config::MAX_PARSE_DEPTH;
use crate::lexer::{tokenize, ParseError};
use crate::token::{Span, Token, TokenKind};

pub fn parse_source(src: &str) -> Result<Program, ParseError> {
    let tokens = tokenize(src)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        depth: 0,
    };
    parser.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

fn parse_int_str(raw: &str, span: Span) -> Result<i64, ParseError> {
    if let Some(hex) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16)
            .map(|v| v as i64)
            .map_err(|_| ParseError::new(format!("64비트 범위를 초과한 16진수 리터럴: '{raw}'"), span))
    } else {
        raw.parse::<i64>()
            .map_err(|_| ParseError::new(format!("i64 범위를 초과한 정수 리터럴: '{raw}'"), span))
    }
}

impl Parser {
    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().expect("EOF 토큰 필수"))
    }

    fn peek_at(&self, offset: usize) -> &Token {
        self.tokens
            .get(self.pos + offset)
            .unwrap_or_else(|| self.tokens.last().expect("EOF 토큰 필수"))
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if tok.kind != TokenKind::Eof {
            self.pos += 1;
        }
        tok
    }

    fn check(&self, val: &str) -> bool {
        self.peek().kind != TokenKind::Eof && self.peek().value == val
    }

    fn expect(&mut self, val: &str) -> Result<Token, ParseError> {
        let tok = self.peek().clone();
        if tok.kind == TokenKind::Eof || tok.value != val {
            return Err(ParseError::new(
                format!("'{val}' 토큰이 필요하지만 '{}'가 발견되었습니다.", if tok.value.is_empty() { "EOF" } else { &tok.value }),
                tok.span,
            ));
        }
        Ok(self.advance())
    }

    fn expect_ident(&mut self, label: &str) -> Result<Token, ParseError> {
        let tok = self.peek().clone();
        if tok.kind != TokenKind::Ident && tok.kind != TokenKind::Keyword {
            return Err(ParseError::new(
                format!("{label} 식별자가 필요하지만 '{}'가 발견되었습니다.", if tok.value.is_empty() { "EOF" } else { &tok.value }),
                tok.span,
            ));
        }
        Ok(self.advance())
    }

    fn expect_str(&mut self, label: &str) -> Result<String, ParseError> {
        let tok = self.peek().clone();
        if tok.kind != TokenKind::Str {
            return Err(ParseError::new(
                format!("{label} 문자열 리터럴이 필요하지만 '{}'가 발견되었습니다.", if tok.value.is_empty() { "EOF" } else { &tok.value }),
                tok.span,
            ));
        }
        Ok(self.advance().value)
    }

    fn expect_int(&mut self, label: &str) -> Result<i64, ParseError> {
        let neg = if self.check("-") {
            self.advance();
            true
        } else {
            false
        };
        let tok = self.peek().clone();
        if tok.kind != TokenKind::Int {
            return Err(ParseError::new(
                format!("{label} 정수가 필요하지만 '{}'가 발견되었습니다.", if tok.value.is_empty() { "EOF" } else { &tok.value }),
                tok.span,
            ));
        }
        let raw = self.advance().value;
        let parsed = parse_int_str(&raw, tok.span)?;
        Ok(if neg { parsed.wrapping_neg() } else { parsed })
    }

    fn enter_depth(&mut self, span: Span) -> Result<(), ParseError> {
        self.depth += 1;
        if self.depth > MAX_PARSE_DEPTH {
            return Err(ParseError::new("문법 중첩 깊이 한도(128)를 초과했습니다.", span));
        }
        Ok(())
    }

    fn leave_depth(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn skip_balanced(&mut self, open: &str, close: &str) -> Result<(), ParseError> {
        let mut depth = 0usize;
        if self.check(open) {
            self.advance();
            depth = 1;
        }
        while depth > 0 && self.peek().kind != TokenKind::Eof {
            if self.check(open) {
                depth += 1;
            } else if self.check(close) {
                depth -= 1;
            }
            self.advance();
        }
        Ok(())
    }

    fn skip_generics(&mut self) -> Result<(), ParseError> {
        if self.check("<") {
            self.skip_balanced("<", ">")?;
        }
        Ok(())
    }

    fn skip_where_clause(&mut self) -> Result<(), ParseError> {
        if self.check("where") {
            self.advance();
            while self.peek().kind != TokenKind::Eof
                && !self.check("{")
                && !self.check(";")
                && !self.check("requires")
                && !self.check("ensures")
                && !self.check("effects")
            {
                self.advance();
            }
        }
        Ok(())
    }

    fn parse_program(&mut self) -> Result<Program, ParseError> {
        let mut prog = Program {
            uses: Vec::new(),
            policies: Vec::new(),
            structs: Vec::new(),
            functions: Vec::new(),
            invariants: Vec::new(),
            wires: Vec::new(),
        };

        while self.peek().kind != TokenKind::Eof {
            let mut is_total = false;
            let mut never_panics = false;
            while self.check("#") && self.peek_at(1).value == "[" {
                self.advance(); // '#'
                self.advance(); // '['
                if self.check("total") {
                    is_total = true;
                } else if self.check("never_panics") {
                    never_panics = true;
                }
                let mut d = 1usize;
                while d > 0 && self.peek().kind != TokenKind::Eof {
                    if self.check("[") {
                        d += 1;
                    } else if self.check("]") {
                        d -= 1;
                    }
                    self.advance();
                }
            }

            let is_pub = if self.check("pub") {
                self.advance();
                true
            } else {
                false
            };

            if self.check("use") {
                prog.uses.push(self.parse_use()?);
            } else if self.check("policy") {
                prog.policies.push(self.parse_policy()?);
            } else if self.check("struct") {
                prog.structs.push(self.parse_struct(is_pub)?);
            } else if self.check("const") && self.peek_at(1).value == "fn" {
                self.advance(); // const
                let mut f = self.parse_fn(is_pub, false)?;
                f.is_total = is_total;
                f.never_panics = never_panics;
                prog.functions.push(f);
            } else if self.check("eff") && self.peek_at(1).value == "fn" {
                self.advance(); // eff
                let mut f = self.parse_fn(is_pub, false)?;
                f.is_total = is_total;
                f.never_panics = never_panics;
                prog.functions.push(f);
            } else if self.check("const") || self.check("type") {
                // 최상위 `const NAME[: T] = expr;` / `type Alias = Target;`
                while self.peek().kind != TokenKind::Eof && !self.check(";") {
                    if self.check("{") {
                        self.skip_balanced("{", "}")?;
                    } else {
                        self.advance();
                    }
                }
                if self.check(";") {
                    self.advance();
                }
            } else if self.check("enum") || self.check("trait") || self.check("effect") {
                while self.peek().kind != TokenKind::Eof && !self.check("{") {
                    self.advance();
                }
                self.skip_balanced("{", "}")?;
            } else if self.check("impl") {
                self.advance();
                self.skip_generics()?;
                while self.peek().kind != TokenKind::Eof && !self.check("{") {
                    self.advance();
                }
                if self.check("{") {
                    self.advance();
                    while !self.check("}") && self.peek().kind != TokenKind::Eof {
                        let mpub = if self.check("pub") { self.advance(); true } else { false };
                        if self.check("fn") {
                            let f = self.parse_fn(mpub, false)?;
                            prog.functions.push(f);
                        } else if self.check("{") {
                            self.skip_balanced("{", "}")?;
                        } else {
                            self.advance();
                        }
                    }
                    self.expect("}")?;
                }
            } else if self.check("extern") {
                let ext_span = self.advance().span;
                if self.peek().kind == TokenKind::Str {
                    self.advance(); // "C"
                }
                let mut lib_name = "extern_c".to_string();
                if self.check("from") {
                    self.advance();
                    if self.peek().kind == TokenKind::Str {
                        lib_name = self.advance().value;
                    }
                }
                if self.check("{") {
                    self.advance();
                    while !self.check("}") && self.peek().kind != TokenKind::Eof {
                        let fpub = if self.check("pub") { self.advance(); true } else { false };
                        if self.check("fn") {
                            self.advance();
                            let fname = self.expect_ident("extern 함수 이름")?.value;
                            self.expect("(")?;
                            let mut params = Vec::new();
                            while !self.check(")") && self.peek().kind != TokenKind::Eof {
                                let p_tok = self.expect_ident("매개변수")?;
                                self.expect(":")?;
                                let ty = self.parse_type()?;
                                params.push(Param { name: p_tok.value, ty, span: p_tok.span });
                                if self.check(",") { self.advance(); } else { break; }
                            }
                            self.expect(")")?;
                            let ret_type = if self.check("->") {
                                self.advance();
                                self.parse_type()?
                            } else {
                                TypeExpr::Named("i64".to_string())
                            };
                            if self.check("as") {
                                self.advance();
                                if self.peek().kind == TokenKind::Str { self.advance(); }
                            }
                            if self.check(";") { self.advance(); }
                            prog.functions.push(FnDecl {
                                name: fname,
                                is_pub: fpub,
                                is_native: true,
                                is_total: false,
                                never_panics: false,
                                params,
                                ret_type,
                                transport: Transport::Ffi(lib_name.clone()),
                                effects: Some(vec!["ffi".to_string()]),
                                requires: Vec::new(),
                                ensures: Vec::new(),
                                body: Vec::new(),
                                span: ext_span,
                            });
                        } else {
                            self.advance();
                        }
                    }
                    self.expect("}")?;
                }
            } else if self.check("native") {
                self.advance();
                let mut f = self.parse_fn(is_pub, true)?;
                f.is_total = is_total;
                f.never_panics = never_panics;
                prog.functions.push(f);
            } else if self.check("fn") {
                let mut f = self.parse_fn(is_pub, false)?;
                f.is_total = is_total;
                f.never_panics = never_panics;
                prog.functions.push(f);
            } else if self.check("invariant") {
                prog.invariants.push(self.parse_invariant()?);
            } else if self.check("wire") {
                prog.wires.push(self.parse_wire()?);
            } else {
                let tok = self.peek().clone();
                return Err(ParseError::new(
                    format!("최상위 선언으로 허용되지 않는 토큰 '{}'입니다.", tok.value),
                    tok.span,
                ));
            }
        }
        Ok(prog)
    }

    fn parse_use(&mut self) -> Result<String, ParseError> {
        self.expect("use")?;
        let mut path = self.expect_ident("모듈명")?.value;
        while self.check(".") {
            self.advance();
            path.push('.');
            path.push_str(&self.expect_ident("하위 모듈명")?.value);
        }
        self.expect(";")?;
        Ok(path)
    }

    fn parse_ident_list(&mut self) -> Result<Vec<String>, ParseError> {
        let mut items = Vec::new();
        while !self.check(";") && !self.check("}") && self.peek().kind != TokenKind::Eof {
            items.push(self.expect_ident("항목")?.value);
            if self.check(",") {
                self.advance();
            } else {
                break;
            }
        }
        Ok(items)
    }

    fn parse_type(&mut self) -> Result<TypeExpr, ParseError> {
        if self.check("&") {
            self.advance();
            if self.peek().kind == TokenKind::Lifetime {
                self.advance();
            }
            let mutable = if self.check("mut") {
                self.advance();
                true
            } else {
                false
            };
            let inner = self.parse_type()?;
            return Ok(TypeExpr::Ref {
                mutable,
                inner: Box::new(inner),
            });
        }
        if self.check("dyn") {
            self.advance();
            let tr = self.expect_ident("dyn 트레이트")?.value;
            return Ok(TypeExpr::Named(format!("dyn_{tr}")));
        }
        if self.check("[") {
            self.skip_balanced("[", "]")?;
            return Ok(TypeExpr::Named("i64".to_string()));
        }
        let mut name = self.expect_ident("타입")?.value;
        while self.check("::") {
            self.advance();
            let sub = self.expect_ident("연관 타입")?.value;
            name.push_str("::");
            name.push_str(&sub);
        }
        if self.check("<") {
            self.advance();
            let mut args = Vec::new();
            while !self.check(">") && self.peek().kind != TokenKind::Eof {
                if self.peek().kind == TokenKind::Lifetime {
                    self.advance();
                } else {
                    args.push(self.parse_type()?);
                }
                if self.check(",") {
                    self.advance();
                } else {
                    break;
                }
            }
            self.expect(">")?;
            if args.is_empty() {
                Ok(TypeExpr::Named(name))
            } else {
                Ok(TypeExpr::Generic(name, args))
            }
        } else {
            Ok(TypeExpr::Named(name))
        }
    }

    fn parse_policy(&mut self) -> Result<PolicyDecl, ParseError> {
        let span = self.expect("policy")?.span;
        let name = self.expect_ident("정책 이름")?.value;
        self.expect("{")?;
        let mut taint_denies = Vec::new();
        let mut allowed_caps = Vec::new();
        let mut denied_caps = Vec::new();
        let mut quotas = Vec::new();

        while !self.check("}") && self.peek().kind != TokenKind::Eof {
            if self.check("taint") {
                self.advance();
                let lvl = self.expect_ident("taint 등급")?.value;
                self.expect("->")?;
                self.expect("deny")?;
                let caps = self.parse_ident_list()?;
                self.expect(";")?;
                taint_denies.push((lvl, caps));
            } else if self.check("allow") {
                self.advance();
                allowed_caps.extend(self.parse_ident_list()?);
                self.expect(";")?;
            } else if self.check("deny") {
                self.advance();
                denied_caps.extend(self.parse_ident_list()?);
                self.expect(";")?;
            } else if self.check("quota") {
                self.advance();
                let k = self.expect_ident("quota 키")?.value;
                self.expect("=")?;
                let v = self.expect_int("quota 값")?;
                self.expect(";")?;
                quotas.push((k, v));
            } else {
                let tok = self.peek().clone();
                return Err(ParseError::new(
                    format!("policy 블록 내부에서 알 수 없는 항목 '{}'입니다.", tok.value),
                    tok.span,
                ));
            }
        }
        self.expect("}")?;
        Ok(PolicyDecl {
            name,
            taint_denies,
            allowed_caps,
            denied_caps,
            quotas,
            span,
        })
    }

    fn parse_struct(&mut self, is_pub: bool) -> Result<StructDecl, ParseError> {
        let span = self.expect("struct")?.span;
        let name = self.expect_ident("구조체 이름")?.value;
        self.skip_generics()?;
        self.expect("{")?;
        let mut fields = Vec::new();
        let mut invariant = None;

        while !self.check("}") && self.peek().kind != TokenKind::Eof {
            if self.check("invariant") {
                self.advance();
                self.expect("{")?;
                invariant = Some(self.parse_expr()?);
                self.expect("}")?;
                if self.check(",") || self.check(";") {
                    self.advance();
                }
            } else {
                let fname = self.expect_ident("필드 이름")?.value;
                self.expect(":")?;
                let fty = self.parse_type()?;
                fields.push((fname, fty));
                if self.check(",") || self.check(";") {
                    self.advance();
                }
            }
        }
        self.expect("}")?;
        Ok(StructDecl {
            name,
            is_pub,
            fields,
            invariant,
            span,
        })
    }

    fn parse_fn(&mut self, is_pub: bool, is_native: bool) -> Result<FnDecl, ParseError> {
        let span = self.expect("fn")?.span;
        let name = self.expect_ident("함수 이름")?.value;
        self.skip_generics()?;
        self.expect("(")?;
        let mut params = Vec::new();
        while !self.check(")") && self.peek().kind != TokenKind::Eof {
            if self.check("mut") {
                self.advance();
            }
            let p_tok = self.expect_ident("매개변수")?;
            let ty = if self.check(":") {
                self.advance();
                self.parse_type()?
            } else {
                TypeExpr::Named("i64".to_string())
            };
            params.push(Param {
                name: p_tok.value,
                ty,
                span: p_tok.span,
            });
            if self.check(",") {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(")")?;

        let ret_type = if self.check("->") {
            self.advance();
            self.parse_type()?
        } else {
            TypeExpr::Named("void".to_string())
        };

        let mut transport = Transport::Normal;
        let mut effects: Option<Vec<String>> = None;
        let mut requires = Vec::new();
        let mut ensures = Vec::new();
        let mut body = Vec::new();

        if is_native {
            self.expect("via")?;
            if self.check("wasm") {
                self.advance();
                transport = Transport::Wasm;
                body = self.parse_block()?;
            } else if self.check("ffi") {
                self.advance();
                let lib = self.expect_str("FFI 라이브러리 이름")?;
                self.expect(";")?;
                transport = Transport::Ffi(lib);
            } else if self.check("bus") {
                self.advance();
                let topic = self.expect_str("Bus 토픽 이름")?;
                self.expect(";")?;
                transport = Transport::Bus(topic);
            } else {
                let tok = self.peek().clone();
                return Err(ParseError::new(
                    format!("native fn transport는 wasm/ffi/bus 중 하나여야 합니다: '{}'", tok.value),
                    tok.span,
                ));
            }
        } else {
            // v2~v7 계약·효과·where 절 파싱
            loop {
                if self.check("where") {
                    self.skip_where_clause()?;
                } else if self.check("requires") {
                    self.advance();
                    self.expect("{")?;
                    requires.push(self.parse_expr()?);
                    self.expect("}")?;
                } else if self.check("ensures") {
                    let e_span = self.advance().span;
                    self.expect("{")?;
                    let ok_binder = if self.check("ok") && self.peek_at(1).value == "(" {
                        self.advance();
                        self.expect("(")?;
                        let b = self.expect_ident("ok 바인더")?.value;
                        self.expect(")")?;
                        self.expect("=>")?;
                        Some(b)
                    } else {
                        None
                    };
                    let expr = self.parse_expr()?;
                    self.expect("}")?;
                    ensures.push(EnsuresClause {
                        ok_binder,
                        expr,
                        span: e_span,
                    });
                } else if self.check("effects") {
                    self.advance();
                    self.expect("{")?;
                    let effs = self.parse_ident_list()?;
                    self.expect("}")?;
                    effects = Some(effs);
                } else {
                    break;
                }
            }
            body = self.parse_block()?;
        }

        Ok(FnDecl {
            name,
            is_pub,
            is_native,
            is_total: false,
            never_panics: false,
            params,
            ret_type,
            transport,
            effects,
            requires,
            ensures,
            body,
            span,
        })
    }

    fn parse_invariant(&mut self) -> Result<InvariantDecl, ParseError> {
        let span = self.expect("invariant")?.span;
        let name = self.expect_ident("불변식 이름")?.value;
        self.expect("{")?;
        let mut cause = String::new();
        let mut require_expr: Option<Expr> = None;
        let mut effect = String::new();
        let mut severity = "critical".to_string();

        while !self.check("}") && self.peek().kind != TokenKind::Eof {
            if self.check("cause") {
                self.advance();
                cause = self.expect_str("cause")?;
                self.expect(";")?;
            } else if self.check("require") {
                self.advance();
                require_expr = Some(self.parse_expr()?);
                self.expect(";")?;
            } else if self.check("effect") {
                self.advance();
                effect = self.expect_str("effect")?;
                self.expect(";")?;
            } else if self.check("severity") {
                self.advance();
                severity = self.expect_ident("severity")?.value;
                self.expect(";")?;
            } else {
                let tok = self.peek().clone();
                return Err(ParseError::new(
                    format!("invariant 블록 내부의 알 수 없는 항목 '{}'입니다.", tok.value),
                    tok.span,
                ));
            }
        }
        self.expect("}")?;
        let req = require_expr.ok_or_else(|| {
            ParseError::new(format!("invariant '{name}'에 require 절이 누락되었습니다."), span)
        })?;
        Ok(InvariantDecl {
            name,
            cause,
            require_expr: req,
            effect,
            severity,
            span,
        })
    }

    fn parse_wire(&mut self) -> Result<WireDecl, ParseError> {
        let span = self.expect("wire")?.span;
        let name = self.expect_ident("wire 이름")?.value;
        self.expect("{")?;
        let mut from_topic = String::new();
        let mut taint_level = "trusted".to_string();
        let mut guard_policy = None;
        let mut sanitize_fn = None;
        let mut map_fn = None;
        let mut check_inv = None;
        let mut to_topic = String::new();
        let mut on_error = None;

        while !self.check("}") && self.peek().kind != TokenKind::Eof {
            if self.check("from") {
                self.advance();
                from_topic = self.expect_str("from 토픽")?;
                if self.check("as") {
                    self.advance();
                    taint_level = self.expect_ident("taint 등급")?.value;
                }
                self.expect(";")?;
            } else if self.check("guard") {
                self.advance();
                guard_policy = Some(self.expect_ident("정책 이름")?.value);
                self.expect(";")?;
            } else if self.check("sanitize") {
                self.advance();
                sanitize_fn = Some(self.expect_ident("sanitize 함수")?.value);
                self.expect(";")?;
            } else if self.check("map") {
                self.advance();
                map_fn = Some(self.expect_ident("map 함수")?.value);
                self.expect(";")?;
            } else if self.check("check") {
                self.advance();
                check_inv = Some(self.expect_ident("불변식 이름")?.value);
                self.expect(";")?;
            } else if self.check("to") {
                self.advance();
                to_topic = self.expect_str("to 토픽")?;
                self.expect(";")?;
            } else if self.check("on_error") {
                self.advance();
                on_error = Some(self.expect_str("on_error 토픽")?);
                self.expect(";")?;
            } else {
                let tok = self.peek().clone();
                return Err(ParseError::new(
                    format!("wire 블록 내부의 알 수 없는 항목 '{}'입니다.", tok.value),
                    tok.span,
                ));
            }
        }
        self.expect("}")?;
        Ok(WireDecl {
            name,
            from_topic,
            taint_level,
            guard_policy,
            sanitize_fn,
            map_fn,
            check_inv,
            to_topic,
            on_error,
            span,
        })
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, ParseError> {
        let brace = self.expect("{")?;
        self.enter_depth(brace.span)?;
        let mut stmts = Vec::new();
        while !self.check("}") && self.peek().kind != TokenKind::Eof {
            stmts.push(self.parse_stmt()?);
        }
        self.expect("}")?;
        self.leave_depth();
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, ParseError> {
        let span = self.peek().span;
        if self.check("owned") || self.check("let") {
            if self.check("owned") {
                self.advance();
            }
            if self.check("let") {
                self.advance();
            }
            if self.check("own") || self.check("owned") {
                self.advance();
            }
            let mutable = if self.check("mut") {
                self.advance();
                true
            } else {
                false
            };
            let name = self.expect_ident("변수 이름")?.value;
            let ty = if self.check(":") {
                self.advance();
                Some(self.parse_type()?)
            } else {
                None
            };
            self.expect("=")?;
            let value = self.parse_expr()?;
            self.expect(";")?;
            return Ok(Stmt::Let {
                name,
                mutable,
                ty,
                value,
                span,
            });
        }
        if self.check("prove") && self.peek_at(1).value == "{" {
            self.advance();
            self.expect("{")?;
            let expr = self.parse_expr()?;
            self.expect("}")?;
            if self.check(";") {
                self.advance();
            }
            return Ok(Stmt::Prove { expr, span });
        }
        if self.check("unsafe") && self.peek_at(1).value == "{" {
            self.advance();
            let body = self.parse_block()?;
            return Ok(Stmt::UnsafeBlock { body, span });
        }
        if self.check("break") {
            self.advance();
            self.expect(";")?;
            return Ok(Stmt::Break { span });
        }
        if self.check("continue") {
            self.advance();
            self.expect(";")?;
            return Ok(Stmt::Continue { span });
        }
        if self.check("defer") || self.check("island") || self.check("handle") || self.check("match") {
            self.advance();
            while self.peek().kind != TokenKind::Eof && !self.check("{") {
                self.advance();
            }
            self.skip_balanced("{", "}")?;
            if self.check("with") {
                self.advance();
                while self.peek().kind != TokenKind::Eof && !self.check("{") {
                    self.advance();
                }
                self.skip_balanced("{", "}")?;
            }
            if self.check(";") {
                self.advance();
            }
            return Ok(Stmt::ExprStmt {
                expr: Expr::Int { value: 0, span },
                span,
            });
        }
        if self.check("for") {
            self.advance();
            let var = self.expect_ident("for 루프 변수")?.value;
            self.expect("in")?;
            let start_e = self.parse_expr()?;
            let inclusive = if self.check("..=") {
                self.advance();
                true
            } else {
                self.expect("..")?;
                false
            };
            let end_e = self.parse_expr()?;
            let mut body = self.parse_block()?;
            body.push(Stmt::Assign {
                name: var.clone(),
                value: Expr::Binary {
                    op: BinOp::Add,
                    left: Box::new(Expr::Ident { name: var.clone(), span }),
                    right: Box::new(Expr::Int { value: 1, span }),
                    span,
                },
                span,
            });
            let cond = Expr::Binary {
                op: if inclusive { BinOp::Le } else { BinOp::Lt },
                left: Box::new(Expr::Ident { name: var.clone(), span }),
                right: Box::new(end_e),
                span,
            };
            return Ok(Stmt::If {
                cond: Expr::Bool { value: true, span },
                then_body: vec![
                    Stmt::Let {
                        name: var,
                        mutable: true,
                        ty: Some(TypeExpr::Named("i64".to_string())),
                        value: start_e,
                        span,
                    },
                    Stmt::While {
                        cond,
                        invariant: None,
                        body,
                        span,
                    },
                ],
                else_body: Vec::new(),
                span,
            });
        }
        if self.check("if") {
            self.advance();
            let cond = self.parse_expr()?;
            let then_body = self.parse_block()?;
            let else_body = if self.check("else") {
                self.advance();
                if self.check("if") {
                    vec![self.parse_stmt()?]
                } else {
                    self.parse_block()?
                }
            } else {
                Vec::new()
            };
            return Ok(Stmt::If {
                cond,
                then_body,
                else_body,
                span,
            });
        }
        if self.check("while") {
            self.advance();
            let cond = self.parse_expr()?;
            let mut invariant = None;
            let mut decreases_expr = None;
            loop {
                if self.check("invariant") {
                    self.advance();
                    self.expect("{")?;
                    invariant = Some(self.parse_expr()?);
                    self.expect("}")?;
                } else if self.check("decreases") {
                    self.advance();
                    self.expect("{")?;
                    decreases_expr = Some(self.parse_expr()?);
                    self.expect("}")?;
                } else {
                    break;
                }
            }
            let mut body = self.parse_block()?;
            if let Some(dec) = decreases_expr {
                body.insert(0, Stmt::Decreases { expr: dec, span });
            }
            return Ok(Stmt::While {
                cond,
                invariant,
                body,
                span,
            });
        }
        if self.check("return") {
            self.advance();
            let value = if self.check(";") {
                None
            } else {
                Some(self.parse_expr()?)
            };
            self.expect(";")?;
            return Ok(Stmt::Return { value, span });
        }

        // 대입문: ident = expr;
        if matches!(self.peek().kind, TokenKind::Ident) && self.peek_at(1).value == "=" {
            let name = self.advance().value;
            self.expect("=")?;
            let value = self.parse_expr()?;
            self.expect(";")?;
            return Ok(Stmt::Assign { name, value, span });
        }

        // 블록 마지막 식(세미콜론 생략 시 암묵적 return) 또는 일반 표현식 문장
        let expr = self.parse_expr()?;
        if self.check(";") {
            self.advance();
            Ok(Stmt::ExprStmt { expr, span })
        } else if self.check("}") {
            Ok(Stmt::Return {
                value: Some(expr),
                span,
            })
        } else {
            let tok = self.peek().clone();
            Err(ParseError::new(
                format!("문장 끝에 ';'가 필요하지만 '{}'가 발견되었습니다.", tok.value),
                tok.span,
            ))
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        let span = self.peek().span;
        self.enter_depth(span)?;
        let res = self.parse_or();
        self.leave_depth();
        res
    }

    fn parse_or(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_and()?;
        while self.check("||") {
            let op_tok = self.advance();
            let right = self.parse_and()?;
            left = Expr::Binary {
                op: BinOp::Or,
                left: Box::new(left),
                right: Box::new(right),
                span: op_tok.span,
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_eq()?;
        while self.check("&&") {
            let op_tok = self.advance();
            let right = self.parse_eq()?;
            left = Expr::Binary {
                op: BinOp::And,
                left: Box::new(left),
                right: Box::new(right),
                span: op_tok.span,
            };
        }
        Ok(left)
    }

    fn parse_eq(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_cmp()?;
        loop {
            let op = if self.check("==") {
                BinOp::Eq
            } else if self.check("!=") {
                BinOp::Ne
            } else {
                break;
            };
            let span = self.advance().span;
            let right = self.parse_cmp()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_cmp(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_add()?;
        loop {
            let op = if self.check("<") {
                BinOp::Lt
            } else if self.check("<=") {
                BinOp::Le
            } else if self.check(">") {
                BinOp::Gt
            } else if self.check(">=") {
                BinOp::Ge
            } else {
                break;
            };
            let span = self.advance().span;
            let right = self.parse_add()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_add(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_mul()?;
        loop {
            let op = if self.check("+") {
                BinOp::Add
            } else if self.check("-") {
                BinOp::Sub
            } else {
                break;
            };
            let span = self.advance().span;
            let right = self.parse_mul()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr, ParseError> {
        let mut left = self.parse_unary()?;
        loop {
            let op = if self.check("*") {
                BinOp::Mul
            } else if self.check("/") {
                BinOp::Div
            } else if self.check("%") {
                BinOp::Rem
            } else {
                break;
            };
            let span = self.advance().span;
            let right = self.parse_unary()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        if self.check("-") {
            let span = self.advance().span;
            let operand = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Neg,
                operand: Box::new(operand),
                span,
            });
        }
        if self.check("!") {
            let span = self.advance().span;
            let operand = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Not,
                operand: Box::new(operand),
                span,
            });
        }
        if self.check("&") {
            let span = self.advance().span;
            let mutable = if self.check("mut") {
                self.advance();
                true
            } else {
                false
            };
            let operand = self.parse_unary()?;
            return Ok(Expr::AddrOf {
                mutable,
                inner: Box::new(operand),
                span,
            });
        }
        if self.check("*") {
            let span = self.advance().span;
            let operand = self.parse_unary()?;
            return Ok(Expr::Deref {
                inner: Box::new(operand),
                span,
            });
        }
        if self.check("perform") {
            let span = self.advance().span;
            return self.parse_postfix().map(|e| match e {
                Expr::Call { callee, args, .. } => Expr::Call { callee: format!("perform_{callee}"), args, span },
                other => other,
            });
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.check(".") {
                let span = self.advance().span;
                let field = self.expect_ident("필드 이름")?.value;
                if self.check("(") {
                    self.advance();
                    let mut args = vec![expr];
                    while !self.check(")") && self.peek().kind != TokenKind::Eof {
                        args.push(self.parse_expr()?);
                        if self.check(",") { self.advance(); } else { break; }
                    }
                    self.expect(")")?;
                    expr = Expr::Call { callee: field, args, span };
                } else {
                    expr = Expr::Field {
                        obj: Box::new(expr),
                        field,
                        span,
                    };
                }
            } else if self.check("[") {
                let span = self.advance().span;
                let idx = self.parse_expr()?;
                self.expect("]")?;
                expr = Expr::Index {
                    obj: Box::new(expr),
                    index: Box::new(idx),
                    span,
                };
            } else if self.check("?") {
                let span = self.advance().span;
                expr = Expr::Try {
                    inner: Box::new(expr),
                    span,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Int => {
                self.advance();
                let value = parse_int_str(&tok.value, tok.span)?;
                Ok(Expr::Int {
                    value,
                    span: tok.span,
                })
            }
            TokenKind::Float => {
                self.advance();
                Ok(Expr::Float {
                    value: tok.value,
                    span: tok.span,
                })
            }
            TokenKind::Str => {
                self.advance();
                Ok(Expr::Str {
                    value: tok.value,
                    span: tok.span,
                })
            }
            TokenKind::Keyword if tok.value == "true" => {
                self.advance();
                Ok(Expr::Bool {
                    value: true,
                    span: tok.span,
                })
            }
            TokenKind::Keyword if tok.value == "false" => {
                self.advance();
                Ok(Expr::Bool {
                    value: false,
                    span: tok.span,
                })
            }
            TokenKind::Keyword if tok.value == "Ok" && self.peek_at(1).value == "(" => {
                self.advance();
                self.expect("(")?;
                let inner = self.parse_expr()?;
                self.expect(")")?;
                Ok(Expr::OkVal {
                    inner: Box::new(inner),
                    span: tok.span,
                })
            }
            TokenKind::Keyword if tok.value == "Err" && self.peek_at(1).value == "(" => {
                self.advance();
                self.expect("(")?;
                let inner = self.parse_expr()?;
                self.expect(")")?;
                Ok(Expr::ErrVal {
                    inner: Box::new(inner),
                    span: tok.span,
                })
            }
            TokenKind::Ident | TokenKind::Keyword => {
                let mut name = self.advance().value;
                while self.check("::") {
                    self.advance();
                    if self.check("<") {
                        self.skip_generics()?;
                    } else {
                        let sub = self.expect_ident("경로 항목")?.value;
                        name.push_str("::");
                        name.push_str(&sub);
                    }
                }
                if self.check("(") {
                    self.advance();
                    let mut args = Vec::new();
                    while !self.check(")") && self.peek().kind != TokenKind::Eof {
                        args.push(self.parse_expr()?);
                        if self.check(",") {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    self.expect(")")?;
                    Ok(Expr::Call {
                        callee: name,
                        args,
                        span: tok.span,
                    })
                } else if self.check("{")
                    && name.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false)
                {
                    // 구조체 리터럴: Name { field: expr, ... } (조건문 블록과 구분하기 위해 대문자 시작만 허용)
                    self.advance();
                    let mut fields = Vec::new();
                    while !self.check("}") && self.peek().kind != TokenKind::Eof {
                        let fname = self.expect_ident("필드 이름")?.value;
                        self.expect(":")?;
                        let fval = self.parse_expr()?;
                        fields.push((fname, fval));
                        if self.check(",") {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    self.expect("}")?;
                    Ok(Expr::StructInit {
                        name,
                        fields,
                        span: tok.span,
                    })
                } else {
                    Ok(Expr::Ident {
                        name,
                        span: tok.span,
                    })
                }
            }
            TokenKind::Punct if tok.value == "(" => {
                self.advance();
                let inner = self.parse_expr()?;
                self.expect(")")?;
                Ok(inner)
            }
            _ => Err(ParseError::new(
                format!(
                    "표현식이 필요하지만 '{}'가 발견되었습니다.",
                    if tok.value.is_empty() { "EOF" } else { &tok.value }
                ),
                tok.span,
            )),
        }
    }
}
