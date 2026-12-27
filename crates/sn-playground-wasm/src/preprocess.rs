//! `#[cfg(...)]` 조건부 컴파일 전처리기 (줄 번호 100% 보존)
//! 브라우저 WASM 샌드박스 환경: `vm = true`, `engine = "vm"`, `target_os = "wasm"`, `target_arch = "wasm32"`

use crate::ast::Diagnostic;
use crate::config::{ERR_PARSE, MAX_PARSE_DEPTH};

pub fn expand_cfg(source: &str) -> Result<String, Diagnostic> {
    if !source.contains("#[cfg(") {
        return Ok(source.to_string());
    }

    let bytes = source.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut i = 0usize;
    let mut line = 1usize;

    while i < n {
        let ch = bytes[i];
        if ch == b'"' {
            let start = i;
            i += 1;
            while i < n && bytes[i] != b'"' {
                if bytes[i] == b'\n' {
                    line += 1;
                }
                if bytes[i] == b'\\' && i + 1 < n {
                    if bytes[i + 1] == b'\n' {
                        line += 1;
                    }
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if i < n {
                i += 1;
            }
            out.push_str(&source[start..i]);
            continue;
        }
        if ch == b'/' && i + 1 < n && bytes[i + 1] == b'/' {
            let start = i;
            while i < n && bytes[i] != b'\n' {
                i += 1;
            }
            out.push_str(&source[start..i]);
            continue;
        }
        if ch == b'/' && i + 1 < n && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < n && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            if i + 1 < n {
                i += 2;
            }
            out.push_str(&source[start..i]);
            continue;
        }
        if source[i..].starts_with("#[cfg(") {
            if let Some(br_end) = skip_balanced(bytes, i + 1, b'[', b']') {
                let inner = source[i + 6..br_end.saturating_sub(1)].trim();
                let pred = inner.strip_suffix(')').unwrap_or(inner).trim();
                let active = eval_pred(pred, 0, line)?;

                for &b in &bytes[i..br_end] {
                    if b == b'\n' {
                        out.push('\n');
                        line += 1;
                    }
                }
                if active {
                    i = br_end;
                } else {
                    let item_end = skip_item(source, bytes, br_end);
                    for &b in &bytes[br_end..item_end] {
                        if b == b'\n' {
                            out.push('\n');
                            line += 1;
                        }
                    }
                    i = item_end;
                }
                continue;
            }
        }
        if let Some(c) = source[i..].chars().next() {
            if c == '\n' {
                line += 1;
            }
            out.push(c);
            i += c.len_utf8();
        } else {
            break;
        }
    }

    Ok(out)
}

fn eval_pred(raw: &str, depth: usize, line: usize) -> Result<bool, Diagnostic> {
    if depth >= MAX_PARSE_DEPTH {
        return Err(Diagnostic {
            code: ERR_PARSE.to_string(),
            id: "E_CFG_DEPTH_EXCEEDED".to_string(),
            line,
            col: 1,
            message: format!(
                "`#[cfg(...)]` 조건식 중첩 깊이가 안전 상한({})을 초과했습니다.",
                MAX_PARSE_DEPTH
            ),
            fix: "과도하게 중첩된 `not(...)`/`all(...)`/`any(...)` 조건식을 단순화하세요.".to_string(),
        });
    }
    let s = raw.trim();
    if let Some(inner) = strip_call(s, "not") {
        return Ok(!eval_pred(inner, depth + 1, line)?);
    }
    if let Some(inner) = strip_call(s, "all") {
        for arg in split_args(inner) {
            if !eval_pred(arg, depth + 1, line)? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    if let Some(inner) = strip_call(s, "any") {
        for arg in split_args(inner) {
            if eval_pred(arg, depth + 1, line)? {
                return Ok(true);
            }
        }
        return Ok(false);
    }
    if s == "vm" {
        return Ok(true);
    }
    if s == "aot" {
        return Ok(false);
    }
    if let Some((k, v)) = s.split_once('=') {
        let key = k.trim();
        let val = v.trim().trim_matches('"');
        return Ok(match key {
            "engine" => val == "vm",
            "target_os" => val == "wasm" || val == "wasi",
            "target_arch" => val == "wasm32",
            "target_env" => val == "wasm",
            _ => false,
        });
    }
    Ok(false)
}

fn strip_call<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(name)?.trim_start();
    if rest.starts_with('(') && rest.ends_with(')') {
        Some(&rest[1..rest.len() - 1])
    } else {
        None
    }
}

fn split_args(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut start = 0usize;
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'(' => depth += 1,
                b')' => depth -= 1,
                b',' if depth == 0 => {
                    parts.push(s[start..i].trim());
                    start = i + 1;
                }
                _ => {}
            }
        }
        i += 1;
    }
    if start <= s.len() {
        let tail = s[start..].trim();
        if !tail.is_empty() {
            parts.push(tail);
        }
    }
    parts
}

fn skip_balanced(bytes: &[u8], start: usize, open: u8, close: u8) -> Option<usize> {
    let mut i = start;
    let mut depth = 0i32;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if i < bytes.len() {
                i += 1;
            }
            continue;
        }
        if b == open {
            depth += 1;
        } else if b == close {
            depth -= 1;
            if depth == 0 {
                return Some(i + 1);
            }
        }
        i += 1;
    }
    None
}

fn skip_item(source: &str, bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    while i + 1 < bytes.len() && bytes[i] == b'#' && bytes[i + 1] == b'[' {
        i = skip_balanced(bytes, i + 1, b'[', b']').unwrap_or(bytes.len());
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
    }
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if i < bytes.len() {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b';' {
            return i + 1;
        }
        if b == b'{' {
            let end_b = skip_balanced(bytes, i, b'{', b'}').unwrap_or(bytes.len());
            let mut nxt = end_b;
            while nxt < bytes.len() && bytes[nxt].is_ascii_whitespace() {
                nxt += 1;
            }
            let tail = &source[nxt..];
            if tail.starts_with('{')
                || tail.starts_with("requires")
                || tail.starts_with("ensures")
                || tail.starts_with("effects")
            {
                i = end_b;
                continue;
            }
            return end_b;
        }
        i += 1;
    }
    bytes.len()
}
