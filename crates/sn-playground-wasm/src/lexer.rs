//! Synapse Lang 렉서 (0-Dep)

use crate::ast::{Diagnostic, Span};
use crate::config::ERR_LEX;

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Int(i64),
    Float(f64),
    F128Lit(String),
    Str(String),
    Ident(String),
    // Keywords
    Pub,
    Fn,
    Let,
    Mut,
    Own,
    Const,
    Struct,
    Enum,
    Impl,
    Use,
    Extern,
    If,
    Else,
    While,
    For,
    In,
    Loop,
    Match,
    Break,
    Continue,
    Return,
    Defer,
    Region,
    Unsafe,
    Effect,
    Eff,
    Perform,
    Handle,
    With,
    Requires,
    Ensures,
    Invariant,
    Decreases,
    Prove,
    Effects,
    Attr(String),
    True,
    False,
    As,
    From,
    // Delimiters & Punctuation
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Colon,
    ColonColon,
    Semi,
    Dot,
    DotDot,
    DotDotEq,
    Arrow,
    FatArrow,
    At,
    // Operators
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    EqEq,
    Bang,
    BangEq,
    Lt,
    Le,
    Gt,
    Ge,
    Amp,
    AmpAmp,
    Pipe,
    PipePipe,
    Caret,
    Shl,
    Shr,
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub fn tokenize(src: &str) -> Result<Vec<Token>, Diagnostic> {
    let bytes = src.as_bytes();
    let n = bytes.len();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;
    let mut tokens = Vec::with_capacity(n / 4 + 16);

    while i < n {
        let b = bytes[i];
        if b == b' ' || b == b'\t' || b == b'\r' {
            i += 1;
            col += 1;
            continue;
        }
        if b == b'\n' {
            i += 1;
            line += 1;
            col = 1;
            continue;
        }
        if b == b'/' && i + 1 < n && bytes[i + 1] == b'/' {
            while i < n && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < n && bytes[i + 1] == b'*' {
            i += 2;
            col += 2;
            while i + 1 < n && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    line += 1;
                    col = 1;
                } else {
                    col += 1;
                }
                i += 1;
            }
            if i + 1 < n {
                i += 2;
                col += 2;
            }
            continue;
        }

        let span = Span { line, col };

        // String literal
        if b == b'"' {
            i += 1;
            col += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < n {
                let c = bytes[i];
                if c == b'"' {
                    i += 1;
                    col += 1;
                    closed = true;
                    break;
                }
                if c == b'\\' && i + 1 < n {
                    let esc = bytes[i + 1];
                    match esc {
                        b'n' => s.push('\n'),
                        b'r' => s.push('\r'),
                        b't' => s.push('\t'),
                        b'\\' => s.push('\\'),
                        b'"' => s.push('"'),
                        b'0' => s.push('\0'),
                        other => s.push(other as char),
                    }
                    i += 2;
                    col += 2;
                } else {
                    let ch = src[i..].chars().next().unwrap_or('\0');
                    if ch == '\n' {
                        line += 1;
                        col = 1;
                    } else {
                        col += 1;
                    }
                    s.push(ch);
                    i += ch.len_utf8();
                }
            }
            if !closed {
                return Err(Diagnostic {
                    code: ERR_LEX.to_string(),
                    id: "E_LEX_UNTERMINATED_STR".to_string(),
                    line: span.line,
                    col: span.col,
                    message: "종료되지 않은 문자열 리터럴입니다.".to_string(),
                    fix: "문자열 끝에 닫는 따옴표(\")를 추가하세요.".to_string(),
                });
            }
            tokens.push(Token { kind: TokenKind::Str(s), span });
            continue;
        }

        // Char literal -> i64 ASCII / scalar
        if b == b'\'' {
            i += 1;
            col += 1;
            let val: i64 = if i < n && bytes[i] == b'\\' && i + 1 < n {
                let esc = bytes[i + 1];
                i += 2;
                col += 2;
                match esc {
                    b'n' => 10,
                    b'r' => 13,
                    b't' => 9,
                    b'0' => 0,
                    b'\\' => b'\\' as i64,
                    b'\'' => b'\'' as i64,
                    other => other as i64,
                }
            } else if i < n {
                let ch = src[i..].chars().next().unwrap_or('\0');
                i += ch.len_utf8();
                col += 1;
                ch as i64
            } else {
                0
            };
            if i < n && bytes[i] == b'\'' {
                i += 1;
                col += 1;
            }
            tokens.push(Token { kind: TokenKind::Int(val), span });
            continue;
        }

        // Numbers (hex, bin, oct, float, scientific, _f128)
        if b.is_ascii_digit() {
            let start = i;
            if b == b'0' && i + 1 < n && matches!(bytes[i + 1], b'x' | b'X' | b'b' | b'B' | b'o' | b'O') {
                let radix = match bytes[i + 1] {
                    b'x' | b'X' => 16,
                    b'b' | b'B' => 2,
                    _ => 8,
                };
                i += 2;
                col += 2;
                while i < n && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'_') {
                    if radix == 2 && !matches!(bytes[i], b'0' | b'1' | b'_') { break; }
                    if radix == 8 && !(bytes[i] >= b'0' && bytes[i] <= b'7' || bytes[i] == b'_') { break; }
                    i += 1;
                    col += 1;
                }
                let cleaned = src[start + 2..i].replace('_', "");
                let val = u64::from_str_radix(&cleaned, radix)
                    .map(|u| u as i64)
                    .unwrap_or(0);
                tokens.push(Token { kind: TokenKind::Int(val), span });
            } else {
                let mut is_float = false;
                while i < n && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                    col += 1;
                }
                if i + 1 < n && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                    is_float = true;
                    i += 1;
                    col += 1;
                    while i < n && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                        i += 1;
                        col += 1;
                    }
                }
                if i < n && (bytes[i] == b'e' || bytes[i] == b'E') {
                    let save_i = i;
                    let save_col = col;
                    i += 1;
                    col += 1;
                    if i < n && (bytes[i] == b'+' || bytes[i] == b'-') {
                        i += 1;
                        col += 1;
                    }
                    let exp_start = i;
                    while i < n && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                        i += 1;
                        col += 1;
                    }
                    if i > exp_start {
                        is_float = true;
                    } else {
                        i = save_i;
                        col = save_col;
                    }
                }
                let num_end = i;
                let mut is_f128 = false;
                // Optional type suffix (`_f128`, `f128`, `_f64`, `_i64`, etc.)
                if i < n && src[i..].starts_with("f128") && (i + 4 >= n || !(bytes[i + 4].is_ascii_alphanumeric() || bytes[i + 4] == b'_')) {
                    is_f128 = true;
                    i += 4;
                    col += 4;
                } else if i < n && (bytes[i] == b'f' || bytes[i] == b'i' || bytes[i] == b'u') {
                    let s_start = i;
                    while i < n && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                        i += 1;
                        col += 1;
                    }
                    let suf = &src[s_start..i];
                    if suf == "f128" {
                        is_f128 = true;
                    } else if suf == "f64" || suf == "f32" {
                        is_float = true;
                    } else if !matches!(suf, "i64" | "i32" | "i16" | "i8" | "u64" | "u32" | "u16" | "u8" | "usize" | "isize") {
                        col -= i - s_start;
                        i = s_start;
                    }
                }
                let cleaned = src[start..num_end].replace('_', "");
                if is_f128 {
                    tokens.push(Token { kind: TokenKind::F128Lit(cleaned), span });
                } else if is_float {
                    let val: f64 = cleaned.parse().unwrap_or(0.0);
                    tokens.push(Token { kind: TokenKind::Float(val), span });
                } else {
                    let val: i64 = cleaned.parse().unwrap_or(0);
                    tokens.push(Token { kind: TokenKind::Int(val), span });
                }
            }
            continue;
        }

        // Identifiers & Keywords
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < n && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            let word = &src[start..i];
            let kind = match word {
                "pub" => TokenKind::Pub,
                "fn" => TokenKind::Fn,
                "let" => TokenKind::Let,
                "mut" => TokenKind::Mut,
                "own" => TokenKind::Own,
                "const" => TokenKind::Const,
                "struct" => TokenKind::Struct,
                "enum" => TokenKind::Enum,
                "impl" => TokenKind::Impl,
                "use" => TokenKind::Use,
                "extern" => TokenKind::Extern,
                "if" => TokenKind::If,
                "else" => TokenKind::Else,
                "while" => TokenKind::While,
                "for" => TokenKind::For,
                "in" => TokenKind::In,
                "loop" => TokenKind::Loop,
                "match" => TokenKind::Match,
                "break" => TokenKind::Break,
                "continue" => TokenKind::Continue,
                "return" => TokenKind::Return,
                "defer" => TokenKind::Defer,
                "region" => TokenKind::Region,
                "unsafe" => TokenKind::Unsafe,
                "effect" => TokenKind::Effect,
                "eff" => TokenKind::Eff,
                "perform" => TokenKind::Perform,
                "handle" => TokenKind::Handle,
                "with" => TokenKind::With,
                "requires" => TokenKind::Requires,
                "ensures" => TokenKind::Ensures,
                "invariant" => TokenKind::Invariant,
                "decreases" => TokenKind::Decreases,
                "prove" => TokenKind::Prove,
                "effects" => TokenKind::Effects,
                "true" => TokenKind::True,
                "false" => TokenKind::False,
                "as" => TokenKind::As,
                "from" => TokenKind::From,
                _ => TokenKind::Ident(word.to_string()),
            };
            tokens.push(Token { kind, span });
            continue;
        }

        // Three-char, two-char & single-char operators
        let next = if i + 1 < n { bytes[i + 1] } else { 0 };
        if b == b'.' && next == b'.' && i + 2 < n && bytes[i + 2] == b'=' {
            tokens.push(Token { kind: TokenKind::DotDotEq, span });
            i += 3;
            col += 3;
            continue;
        }
        let two = match (b, next) {
            (b'.', b'.') => Some(TokenKind::DotDot),
            (b':', b':') => Some(TokenKind::ColonColon),
            (b'-', b'>') => Some(TokenKind::Arrow),
            (b'=', b'>') => Some(TokenKind::FatArrow),
            (b'=', b'=') => Some(TokenKind::EqEq),
            (b'!', b'=') => Some(TokenKind::BangEq),
            (b'<', b'=') => Some(TokenKind::Le),
            (b'>', b'=') => Some(TokenKind::Ge),
            (b'&', b'&') => Some(TokenKind::AmpAmp),
            (b'|', b'|') => Some(TokenKind::PipePipe),
            (b'<', b'<') => Some(TokenKind::Shl),
            (b'>', b'>') => Some(TokenKind::Shr),
            _ => None,
        };
        if let Some(kind) = two {
            tokens.push(Token { kind, span });
            i += 2;
            col += 2;
            continue;
        }

        let one = match b {
            b'(' => TokenKind::LParen,
            b')' => TokenKind::RParen,
            b'{' => TokenKind::LBrace,
            b'}' => TokenKind::RBrace,
            b'[' => TokenKind::LBracket,
            b']' => TokenKind::RBracket,
            b',' => TokenKind::Comma,
            b':' => TokenKind::Colon,
            b';' => TokenKind::Semi,
            b'.' => TokenKind::Dot,
            b'@' => TokenKind::At,
            b'+' => TokenKind::Plus,
            b'-' => TokenKind::Minus,
            b'*' => TokenKind::Star,
            b'/' => TokenKind::Slash,
            b'%' => TokenKind::Percent,
            b'=' => TokenKind::Eq,
            b'!' => TokenKind::Bang,
            b'<' => TokenKind::Lt,
            b'>' => TokenKind::Gt,
            b'&' => TokenKind::Amp,
            b'|' => TokenKind::Pipe,
            b'^' => TokenKind::Caret,
            b'#' => {
                // Preserve `#[never_panics]` / `#[total]` attributes; skip others
                if next == b'[' {
                    let content_start = i + 2;
                    i += 2;
                    col += 2;
                    let mut depth = 1i32;
                    while i < n && depth > 0 {
                        if bytes[i] == b'[' { depth += 1; }
                        else if bytes[i] == b']' { depth -= 1; }
                        else if bytes[i] == b'\n' { line += 1; col = 0; }
                        i += 1;
                        col += 1;
                    }
                    let content_end = i.saturating_sub(1);
                    if content_end > content_start {
                        let attr_txt = src[content_start..content_end].trim();
                        if attr_txt == "never_panics" || attr_txt == "total" {
                            tokens.push(Token {
                                kind: TokenKind::Attr(attr_txt.to_string()),
                                span,
                            });
                        }
                    }
                    continue;
                }
                return Err(Diagnostic {
                    code: ERR_LEX.to_string(),
                    id: "E_LEX_UNEXPECTED_CHAR".to_string(),
                    line,
                    col,
                    message: "예기치 않은 문자 '#'입니다.".to_string(),
                    fix: "속성은 `#[cfg(...)]` 형식으로 작성하세요.".to_string(),
                });
            }
            _ => {
                let ch = src[i..].chars().next().unwrap_or('?');
                return Err(Diagnostic {
                    code: ERR_LEX.to_string(),
                    id: "E_LEX_UNEXPECTED_CHAR".to_string(),
                    line,
                    col,
                    message: format!("예기치 않은 문자 '{}'입니다.", ch),
                    fix: "유효한 Synapse 문법 토큰인지 확인하세요.".to_string(),
                });
            }
        };
        tokens.push(Token { kind: one, span });
        i += 1;
        col += 1;
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span { line, col },
    });
    Ok(tokens)
}
