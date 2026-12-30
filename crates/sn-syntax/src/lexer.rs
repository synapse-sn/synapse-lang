//! Synapse Lang 렉서 (외부 의존성 0개)

use crate::config::KEYWORDS;
use crate::token::{Span, Token, TokenKind};

#[derive(Debug, Clone)]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

impl ParseError {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span,
        }
    }
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}:{}] {}", self.span.line, self.span.col, self.message)
    }
}

impl std::error::Error for ParseError {}

/// 소스 문자열을 토큰 스트림으로 변환한다.
pub fn tokenize(src: &str) -> Result<Vec<Token>, ParseError> {
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;
    let mut tokens = Vec::new();

    while i < chars.len() {
        let ch = chars[i];
        // 공백
        if ch.is_whitespace() {
            if ch == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
            i += 1;
            continue;
        }
        // 한 줄 주석 //
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        // 블록 주석 /* ... */
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            let start = Span::new(line, col);
            i += 2;
            col += 2;
            let mut closed = false;
            while i + 1 < chars.len() {
                if chars[i] == '*' && chars[i + 1] == '/' {
                    i += 2;
                    col += 2;
                    closed = true;
                    break;
                }
                if chars[i] == '\n' {
                    line += 1;
                    col = 1;
                } else {
                    col += 1;
                }
                i += 1;
            }
            if !closed {
                return Err(ParseError::new("닫히지 않은 블록 주석(/* ... */)입니다.", start));
            }
            continue;
        }

        let start = Span::new(line, col);

        // 문자열 리터럴
        if ch == '"' {
            i += 1;
            col += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < chars.len() {
                let c = chars[i];
                if c == '"' {
                    i += 1;
                    col += 1;
                    closed = true;
                    break;
                }
                if c == '\\' {
                    i += 1;
                    col += 1;
                    if i >= chars.len() {
                        break;
                    }
                    let esc = chars[i];
                    match esc {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        'r' => s.push('\r'),
                        '"' => s.push('"'),
                        '\\' => s.push('\\'),
                        other => s.push(other),
                    }
                    i += 1;
                    col += 1;
                    continue;
                }
                if c == '\n' {
                    line += 1;
                    col = 1;
                } else {
                    col += 1;
                }
                s.push(c);
                i += 1;
            }
            if !closed {
                return Err(ParseError::new("닫히지 않은 문자열 리터럴입니다.", start));
            }
            tokens.push(Token {
                kind: TokenKind::Str,
                value: s,
                span: start,
            });
            continue;
        }

        // 16진수 정수 리터럴 (0x...)
        if ch == '0' && i + 1 < chars.len() && (chars[i + 1] == 'x' || chars[i + 1] == 'X') {
            let mut hex = String::from("0x");
            i += 2;
            col += 2;
            while i < chars.len() && chars[i].is_ascii_hexdigit() {
                hex.push(chars[i]);
                i += 1;
                col += 1;
            }
            if hex.len() <= 2 {
                return Err(ParseError::new("잘못된 16진수 리터럴입니다.", start));
            }
            tokens.push(Token {
                kind: TokenKind::Int,
                value: hex,
                span: start,
            });
            continue;
        }

        // ASCII 문자 리터럴 ('a', '\n', '\0') vs 명시적 수명 토큰 ('a, 'static)
        if ch == '\'' {
            let is_esc_char = i + 3 < chars.len() && chars[i + 1] == '\\' && chars[i + 3] == '\'';
            let is_plain_char = i + 2 < chars.len() && chars[i + 1] != '\\' && chars[i + 2] == '\'';
            if is_esc_char || is_plain_char {
                i += 1;
                col += 1;
                let code_ch = if chars[i] == '\\' {
                    i += 1;
                    col += 1;
                    let esc = match chars[i] {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        '\\' => '\\',
                        '\'' => '\'',
                        '0' => '\0',
                        other => other,
                    };
                    i += 1;
                    col += 1;
                    esc
                } else {
                    let c = chars[i];
                    i += 1;
                    col += 1;
                    c
                };
                i += 1;
                col += 1;
                tokens.push(Token {
                    kind: TokenKind::Int,
                    value: (code_ch as u32).to_string(),
                    span: start,
                });
                continue;
            }
            if i + 1 < chars.len() && (chars[i + 1].is_ascii_alphabetic() || chars[i + 1] == '_') {
                let mut lt = String::from("'");
                i += 1;
                col += 1;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    lt.push(chars[i]);
                    i += 1;
                    col += 1;
                }
                tokens.push(Token {
                    kind: TokenKind::Lifetime,
                    value: lt,
                    span: start,
                });
                continue;
            }
            return Err(ParseError::new("닫히지 않은 문자 리터럴입니다.", start));
        }

        // 정수 또는 부동소수점 리터럴 (`3.14`, `1.0e-5`, `0..10` 구분)
        if ch.is_ascii_digit() {
            let mut num = String::new();
            let mut is_float = false;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
                if chars[i] != '_' {
                    num.push(chars[i]);
                }
                i += 1;
                col += 1;
            }
            if i + 1 < chars.len() && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                is_float = true;
                num.push('.');
                i += 1;
                col += 1;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
                    if chars[i] != '_' {
                        num.push(chars[i]);
                    }
                    i += 1;
                    col += 1;
                }
            }
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                is_float = true;
                num.push(chars[i]);
                i += 1;
                col += 1;
                if i < chars.len() && (chars[i] == '+' || chars[i] == '-') {
                    num.push(chars[i]);
                    i += 1;
                    col += 1;
                }
                while i < chars.len() && chars[i].is_ascii_digit() {
                    num.push(chars[i]);
                    i += 1;
                    col += 1;
                }
            }
            tokens.push(Token {
                kind: if is_float { TokenKind::Float } else { TokenKind::Int },
                value: num,
                span: start,
            });
            continue;
        }

        // 식별자 또는 키워드
        if ch.is_ascii_alphabetic() || ch == '_' {
            let mut ident = String::new();
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                ident.push(chars[i]);
                i += 1;
                col += 1;
            }
            let kind = if KEYWORDS.contains(&ident.as_str()) {
                TokenKind::Keyword
            } else {
                TokenKind::Ident
            };
            tokens.push(Token {
                kind,
                value: ident,
                span: start,
            });
            continue;
        }

        // 3문자 연산자 (..=)
        if i + 2 < chars.len() && chars[i] == '.' && chars[i + 1] == '.' && chars[i + 2] == '=' {
            tokens.push(Token {
                kind: TokenKind::Op,
                value: "..=".to_string(),
                span: start,
            });
            i += 3;
            col += 3;
            continue;
        }

        // 2문자 연산자
        if i + 1 < chars.len() {
            let two: String = [ch, chars[i + 1]].iter().collect();
            if matches!(
                two.as_str(),
                "->" | "=>" | "==" | "!=" | "<=" | ">=" | "&&" | "||" | "::" | ".."
            ) {
                tokens.push(Token {
                    kind: TokenKind::Op,
                    value: two,
                    span: start,
                });
                i += 2;
                col += 2;
                continue;
            }
        }

        // 1문자 연산자
        if matches!(ch, '+' | '-' | '*' | '/' | '%' | '!' | '<' | '>' | '=' | '?' | '&' | '|') {
            tokens.push(Token {
                kind: TokenKind::Op,
                value: ch.to_string(),
                span: start,
            });
            i += 1;
            col += 1;
            continue;
        }

        // 구두점
        if matches!(ch, '{' | '}' | '(' | ')' | '[' | ']' | ',' | ';' | ':' | '.' | '#') {
            tokens.push(Token {
                kind: TokenKind::Punct,
                value: ch.to_string(),
                span: start,
            });
            i += 1;
            col += 1;
            continue;
        }

        return Err(ParseError::new(
            format!("지원하지 않는 문자 '{ch}'입니다."),
            start,
        ));
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        value: String::new(),
        span: Span::new(line, col),
    });
    Ok(tokens)
}
