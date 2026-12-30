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

/// v5.5.0 RAII `provide` / `scope` / `timeout` 설탕 문법을 코어 문법으로 전개한다 (줄 번호 보존 + 중첩 깊이 제한).
pub fn expand_v55_sugar(source: &str) -> Result<String, Diagnostic> {
    expand_v55_sugar_inner(source, 0)
}

fn expand_v55_sugar_inner(source: &str, depth: usize) -> Result<String, Diagnostic> {
    if depth > MAX_PARSE_DEPTH {
        return Err(Diagnostic {
            code: ERR_PARSE.to_string(),
            id: "E_PARSE_DEPTH".to_string(),
            line: 1,
            col: 1,
            message: format!(
                "`provide`/`scope` 전처리 중첩 깊이 한도({})를 초과했습니다.",
                MAX_PARSE_DEPTH
            ),
            fix: "과도하게 중첩된 `provide`/`scope` 블록을 분리하세요.".to_string(),
        });
    }
    if !source.contains("provide ") && !source.contains("scope ") && !source.contains("timeout(") {
        return Ok(source.to_string());
    }
    let bytes = source.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n + 128);
    let mut i = 0usize;

    while i < n {
        let ch = bytes[i];
        if ch == b'"' {
            let start = i;
            i += 1;
            while i < n && bytes[i] != b'"' {
                if bytes[i] == b'\\' && i + 1 < n {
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
        if ch == b'\'' {
            let start = i;
            if i + 2 < n && bytes[i + 1] != b'\\' && bytes[i + 2] == b'\'' {
                i += 3;
                out.push_str(&source[start..i]);
                continue;
            }
            if i + 3 < n && bytes[i + 1] == b'\\' && bytes[i + 3] == b'\'' {
                i += 4;
                out.push_str(&source[start..i]);
                continue;
            }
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
                i += 1;
            }
            if i + 1 < n {
                i += 2;
            }
            out.push_str(&source[start..i]);
            continue;
        }

        let prev_is_ident = i > 0 && is_ident_byte(bytes[i - 1]);
        if !prev_is_ident && source[i..].starts_with("provide") && i + 7 < n && bytes[i + 7].is_ascii_whitespace() {
            if let Some((expanded, next_i)) = try_expand_provide(source, bytes, i, depth)? {
                out.push_str(&expanded);
                i = next_i;
                continue;
            }
        }
        if !prev_is_ident && source[i..].starts_with("scope") && i + 5 < n && bytes[i + 5].is_ascii_whitespace() {
            if let Some((expanded, next_i)) = try_expand_scope(source, bytes, i, depth)? {
                out.push_str(&expanded);
                i = next_i;
                continue;
            }
        }
        if !prev_is_ident && source[i..].starts_with("timeout") {
            let mut k = i + 7;
            while k < n && bytes[k].is_ascii_whitespace() {
                k += 1;
            }
            if k < n && bytes[k] == b'(' {
                if let Some(paren_end) = skip_balanced(bytes, k, b'(', b')') {
                    let mut bstart = paren_end;
                    while bstart < n && bytes[bstart].is_ascii_whitespace() {
                        bstart += 1;
                    }
                    if bstart < n && bytes[bstart] == b'{' {
                        if let Some(bend) = skip_balanced(bytes, bstart, b'{', b'}') {
                            let inner = source[bstart + 1..bend - 1].trim();
                            let nl_before = source[i..bstart + 1].bytes().filter(|&b| b == b'\n').count();
                            for _ in 0..nl_before {
                                out.push('\n');
                            }
                            // 다중 문장 블록이면 `if true { ... } else { 0 }` 식 블록으로 안전하게 전개
                            if inner.contains(';') {
                                out.push_str("if true { ");
                                out.push_str(inner);
                                out.push_str(" } else { 0 }");
                            } else {
                                out.push('(');
                                out.push_str(inner);
                                out.push(')');
                            }
                            i = bend;
                            continue;
                        }
                    }
                }
            }
        }

        if let Some(c) = source[i..].chars().next() {
            out.push(c);
            i += c.len_utf8();
        } else {
            break;
        }
    }
    Ok(out)
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn read_ident<'a>(source: &'a str, bytes: &[u8], mut i: usize) -> Option<(&'a str, usize)> {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let start = i;
    while i < bytes.len() && is_ident_byte(bytes[i]) {
        i += 1;
    }
    if i > start {
        Some((&source[start..i], i))
    } else {
        None
    }
}

fn try_expand_scope(
    source: &str,
    bytes: &[u8],
    start: usize,
    depth: usize,
) -> Result<Option<(String, usize)>, Diagnostic> {
    let Some((name, mut p)) = read_ident(source, bytes, start + 5) else {
        return Ok(None);
    };
    while p < bytes.len() && bytes[p].is_ascii_whitespace() {
        p += 1;
    }
    if p >= bytes.len() || bytes[p] != b'{' {
        return Ok(None);
    }
    let Some(body_end) = skip_balanced(bytes, p, b'{', b'}') else {
        return Ok(None);
    };
    let body = expand_v55_sugar_inner(&source[p + 1..body_end - 1], depth + 1)?;
    let nl_hdr = source[start..p + 1].bytes().filter(|&b| b == b'\n').count();
    let mut res = String::new();
    res.push_str("if true { let ");
    res.push_str(name);
    res.push_str(" = fut_scope_new(); defer { fut_scope_free(");
    res.push_str(name);
    res.push_str("); }");
    for _ in 0..nl_hdr {
        res.push('\n');
    }
    res.push_str(&body);
    res.push('}');
    Ok(Some((res, body_end)))
}

fn try_expand_provide(
    source: &str,
    bytes: &[u8],
    start: usize,
    depth: usize,
) -> Result<Option<(String, usize)>, Diagnostic> {
    let Some((name, mut p)) = read_ident(source, bytes, start + 7) else {
        return Ok(None);
    };
    let mut parent: Option<&str> = None;
    let save = p;
    if let Some((kw, after_kw)) = read_ident(source, bytes, p) {
        if kw == "from" {
            let Some((par, after_par)) = read_ident(source, bytes, after_kw) else {
                return Ok(None);
            };
            parent = Some(par);
            p = after_par;
        } else {
            p = save;
        }
    }
    while p < bytes.len() && bytes[p].is_ascii_whitespace() {
        p += 1;
    }
    if p >= bytes.len() || bytes[p] != b'{' {
        return Ok(None);
    }
    let Some(spec_end) = skip_balanced(bytes, p, b'{', b'}') else {
        return Ok(None);
    };
    let spec_str = &source[p + 1..spec_end - 1];
    let mut bstart = spec_end;
    while bstart < bytes.len() && bytes[bstart].is_ascii_whitespace() {
        bstart += 1;
    }
    if bstart >= bytes.len() || bytes[bstart] != b'{' {
        return Ok(None);
    }
    let Some(body_end) = skip_balanced(bytes, bstart, b'{', b'}') else {
        return Ok(None);
    };
    let body = expand_v55_sugar_inner(&source[bstart + 1..body_end - 1], depth + 1)?;
    let nl_hdr = source[start..bstart + 1].bytes().filter(|&b| b == b'\n').count();

    let mut res = String::new();
    res.push_str("if true { let ");
    res.push_str(name);
    if let Some(par) = parent {
        res.push_str(" = prov_derive(");
        res.push_str(par);
        res.push_str("); ");
    } else {
        res.push_str(" = prov_new(); ");
    }
    for item in split_args(spec_str) {
        let t = item.trim();
        if let Some(arg) = strip_call(t, "MemFs") {
            res.push_str("prov_set_fs(");
            res.push_str(name);
            res.push_str(", ");
            res.push_str(arg.trim());
            res.push_str("); ");
        } else if let Some(arg) = strip_call(t, "MockClockAt") {
            res.push_str("prov_set_clock_at(");
            res.push_str(name);
            res.push_str(", ");
            res.push_str(arg.trim());
            res.push_str("); ");
        }
    }
    res.push_str("defer { prov_free(");
    res.push_str(name);
    res.push_str("); }");
    for _ in 0..nl_hdr {
        res.push('\n');
    }
    res.push_str(&body);
    res.push('}');
    Ok(Some((res, body_end)))
}
