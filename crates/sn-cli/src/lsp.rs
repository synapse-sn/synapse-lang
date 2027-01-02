//! Synapse Lang (`.sn` v2.0) 0-Dep stdio LSP 서버 (`snc lsp`)
//! - JSON-RPC 2.0 `Content-Length` 프레이밍
//! - 지원 메서드: `initialize`, `initialized`, `shutdown`, `exit`,
//!   `textDocument/didOpen`, `textDocument/didChange`, `textDocument/didClose`,
//!   `textDocument/hover`, `textDocument/definition`, `textDocument/completion`

use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufRead, BufReader, Write};
use std::process::ExitCode;

use sn_mir::escape_json;
use sn_syntax::{parse_source, Program};
use sn_typeck::check_and_lower;
use sn_verify::verify_module;

/// LSP DoS 방어 상수 (프레임 최대 16 MiB, JSON 중첩 최대 128, 열린 문서 최대 256)
const MAX_LSP_FRAME_BYTES: usize = 16 * 1024 * 1024;
const MAX_JSON_DEPTH: usize = 128;
const MAX_OPEN_DOCS: usize = 256;

#[derive(Debug, Clone)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(BTreeMap<String, Json>),
}

impl Json {
    fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_u64(&self) -> Option<u64> {
        match self {
            Json::Num(n) if *n >= 0.0 => Some(*n as u64),
            _ => None,
        }
    }

    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(m) => m.get(key),
            _ => None,
        }
    }

    fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    fn to_json_string(&self) -> String {
        match self {
            Json::Null => "null".to_string(),
            Json::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Json::Num(n) => {
                if n.fract() == 0.0 && *n >= (i64::MIN as f64) && *n <= (i64::MAX as f64) {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            }
            Json::Str(s) => format!("\"{}\"", escape_json(s)),
            Json::Arr(a) => {
                let inner: Vec<String> = a.iter().map(Json::to_json_string).collect();
                format!("[{}]", inner.join(","))
            }
            Json::Obj(m) => {
                let inner: Vec<String> = m
                    .iter()
                    .map(|(k, v)| format!("\"{}\":{}", escape_json(k), v.to_json_string()))
                    .collect();
                format!("{{{}}}", inner.join(","))
            }
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
            depth: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        self.skip_ws();
        let Some(&b) = self.bytes.get(self.pos) else {
            return Err("예상치 못한 JSON 끝입니다.".to_string());
        };
        match b {
            b'n' => {
                self.expect_bytes(b"null")?;
                Ok(Json::Null)
            }
            b't' => {
                self.expect_bytes(b"true")?;
                Ok(Json::Bool(true))
            }
            b'f' => {
                self.expect_bytes(b"false")?;
                Ok(Json::Bool(false))
            }
            b'"' => Ok(Json::Str(self.parse_string()?)),
            b'[' => self.parse_array(),
            b'{' => self.parse_object(),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err(format!("지원하지 않는 JSON 문자: '{}'", b as char)),
        }
    }

    fn expect_bytes(&mut self, expected: &[u8]) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(expected) {
            self.pos += expected.len();
            Ok(())
        } else {
            Err("JSON 리터럴 구문 오류입니다.".to_string())
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1; // '"'
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Ok(out);
            }
            if b == b'\\' {
                let Some(&esc) = self.bytes.get(self.pos) else {
                    return Err("불완전한 이스케이프 시퀀스입니다.".to_string());
                };
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        if self.pos + 4 > self.bytes.len() {
                            return Err("잘못된 \\u 이스케이프입니다.".to_string());
                        }
                        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                            .map_err(|_| "유효하지 않은 UTF-8 \\u 시퀀스입니다.".to_string())?;
                        let code = u32::from_str_radix(hex, 16)
                            .map_err(|_| "잘못된 16진 \\u 값입니다.".to_string())?;
                        self.pos += 4;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    _ => out.push(esc as char),
                }
            } else if b < 0x80 {
                out.push(b as char);
            } else {
                // 멀티바이트 UTF-8 구간을 그대로 복원
                let start = self.pos - 1;
                while self.pos < self.bytes.len() && (self.bytes[self.pos] & 0xC0) == 0x80 {
                    self.pos += 1;
                }
                let s = std::str::from_utf8(&self.bytes[start..self.pos])
                    .map_err(|_| "잘못된 UTF-8 바이트입니다.".to_string())?;
                out.push_str(s);
            }
        }
        Err("닫히지 않은 JSON 문자열입니다.".to_string())
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_digit() || b == b'.' || b == b'e' || b == b'E' || b == b'+' || b == b'-' {
                self.pos += 1;
            } else {
                break;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "잘못된 숫자 토큰입니다.".to_string())?;
        let n = s
            .parse::<f64>()
            .map_err(|_| format!("숫자 파싱 실패: {s}"))?;
        Ok(Json::Num(n))
    }

    fn parse_array(&mut self) -> Result<Json, String> {
        if self.depth >= MAX_JSON_DEPTH {
            return Err(format!("JSON 중첩 깊이 제한({MAX_JSON_DEPTH})을 초과했습니다."));
        }
        self.depth += 1;
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&b']') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.bytes.get(self.pos) {
                Some(&b',') => self.pos += 1,
                Some(&b']') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(Json::Arr(items));
                }
                _ => return Err("JSON 배열 구분자(',') 또는 ']'가 필요합니다.".to_string()),
            }
        }
    }

    fn parse_object(&mut self) -> Result<Json, String> {
        if self.depth >= MAX_JSON_DEPTH {
            return Err(format!("JSON 중첩 깊이 제한({MAX_JSON_DEPTH})을 초과했습니다."));
        }
        self.depth += 1;
        self.pos += 1; // '{'
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&b'}') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(Json::Obj(map));
        }
        loop {
            self.skip_ws();
            if self.bytes.get(self.pos) != Some(&b'"') {
                return Err("JSON 객체 키 문자열이 필요합니다.".to_string());
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.bytes.get(self.pos) != Some(&b':') {
                return Err("JSON 객체 ':' 구분자가 필요합니다.".to_string());
            }
            self.pos += 1;
            let val = self.parse_value()?;
            map.insert(key, val);
            self.skip_ws();
            match self.bytes.get(self.pos) {
                Some(&b',') => self.pos += 1,
                Some(&b'}') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(Json::Obj(map));
                }
                _ => return Err("JSON 객체 구분자(',') 또는 '}'가 필요합니다.".to_string()),
            }
        }
    }
}

fn parse_json(text: &str) -> Result<Json, String> {
    JsonParser::new(text).parse_value()
}

fn module_name_from_uri(uri: &str) -> String {
    let base = uri.rsplit('/').next().unwrap_or("buffer");
    base.strip_suffix(".sn").unwrap_or(base).to_string()
}

fn parse_line_col_prefix(msg: &str) -> (usize, usize) {
    // `[12:4] ...` 형태에서 1-based line/col 추출 시도
    if let Some(open) = msg.find('[') {
        if let Some(close) = msg[open + 1..].find(']') {
            let inner = &msg[open + 1..open + 1 + close];
            if let Some((l, c)) = inner.split_once(':') {
                if let (Ok(line), Ok(col)) = (l.trim().parse::<usize>(), c.trim().parse::<usize>()) {
                    return (line.saturating_sub(1), col.saturating_sub(1));
                }
            }
        }
    }
    (0, 0)
}

fn make_diagnostic(line: usize, col: usize, severity: u64, message: &str) -> String {
    format!(
        "{{\"range\":{{\"start\":{{\"line\":{line},\"character\":{col}}},\"end\":{{\"line\":{line},\"character\":{}}}}},\"severity\":{severity},\"source\":\"snc-lsp\",\"message\":\"{}\"}}",
        col + 1,
        escape_json(message)
    )
}

fn analyze_document(uri: &str, text: &str) -> (Vec<String>, Option<Program>) {
    let mut diags = Vec::new();
    let prog = match parse_source(text) {
        Ok(p) => p,
        Err(e) => {
            let msg = e.to_string();
            let (l, c) = parse_line_col_prefix(&msg);
            diags.push(make_diagnostic(l, c, 1, &msg));
            return (diags, None);
        }
    };
    let mod_name = module_name_from_uri(uri);
    match check_and_lower(&mod_name, text, &prog) {
        Ok(module) => {
            let verdict = verify_module(&module, false);
            for iss in verdict.issues {
                let sev = if iss.severity == "error" { 1 } else { 2 };
                let (line, col) = prog
                    .functions
                    .iter()
                    .find(|f| f.name == iss.fn_name)
                    .map(|f| (f.span.line.saturating_sub(1), f.span.col.saturating_sub(1)))
                    .unwrap_or((0, 0));
                let msg = format!("[{}] {}", iss.fn_name, iss.message);
                diags.push(make_diagnostic(line, col, sev, &msg));
            }
        }
        Err(errs) => {
            for e in errs {
                let line = e.span.line.saturating_sub(1);
                let col = e.span.col.saturating_sub(1);
                let msg = format!("[{}] {}", e.code, e.message);
                diags.push(make_diagnostic(line, col, 1, &msg));
            }
        }
    }
    (diags, Some(prog))
}

fn word_at_position(text: &str, line_idx: usize, char_idx: usize) -> Option<String> {
    let line = text.lines().nth(line_idx)?;
    let chars: Vec<char> = line.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let is_ident = |ch: char| ch.is_ascii_alphanumeric() || ch == '_';
    let mut idx = char_idx.min(chars.len().saturating_sub(1));
    if !is_ident(chars[idx]) && idx > 0 && is_ident(chars[idx - 1]) {
        idx -= 1;
    }
    if !is_ident(chars[idx]) {
        return None;
    }
    let mut start = idx;
    while start > 0 && is_ident(chars[start - 1]) {
        start -= 1;
    }
    let mut end = idx + 1;
    while end < chars.len() && is_ident(chars[end]) {
        end += 1;
    }
    Some(chars[start..end].iter().collect())
}

const LSP_KEYWORDS: &[&str] = &[
    "use", "pub", "fn", "struct", "policy", "wire", "invariant", "let", "mut", "if", "else",
    "while", "return", "requires", "ensures", "effects", "true", "false", "Ok", "Err",
    "i32", "i64", "bool", "str", "Tainted", "Secret", "Result",
];

const LSP_BUILTINS: &[(&str, &str)] = &[
    ("print_i64", "fn print_i64(v: i64) -> i32 effects { io } — 64비트 정수 출력"),
    ("print_i32", "fn print_i32(v: i32) -> i32 effects { io } — 32비트 정수 출력"),
    ("clamp", "fn clamp(x: i32, lo: i32, hi: i32) -> i32 effects { pure } — 범위 제한"),
    ("abs", "fn abs(x: i32) -> i32 effects { pure } — 절댓값"),
    ("min", "fn min(a: i32, b: i32) -> i32 effects { pure } — 최솟값"),
    ("max", "fn max(a: i32, b: i32) -> i32 effects { pure } — 최댓값"),
    ("sanitize_i32", "fn sanitize_i32(x: Tainted<i32>, lo: i32, hi: i32) -> Result<i32, str> — 오염 입력 검증"),
    ("mem_alloc", "fn mem_alloc(size: i64) -> i64 — 0 초기화 힙 메모리 할당"),
    ("mem_free", "fn mem_free(ptr: i64) -> i64 — 힙 메모리 해제 (null 안전)"),
    ("mem_get_u8", "fn mem_get_u8(base: i64, off: i64) -> i64 — 바이트 읽기"),
    ("mem_set_u8", "fn mem_set_u8(base: i64, off: i64, v: i64) -> i64 — 바이트 쓰기"),
    ("mem_get_i64", "fn mem_get_i64(base: i64, idx: i64) -> i64 — 8바이트 슬롯 읽기"),
    ("mem_set_i64", "fn mem_set_i64(base: i64, idx: i64, v: i64) -> i64 — 8바이트 슬롯 쓰기"),
    ("f64_from_i64", "fn f64_from_i64(v: i64) -> i64 — 정수 -> IEEE-754 f64 비트"),
    ("f64_to_i64", "fn f64_to_i64(bits: i64) -> i64 — f64 비트 -> 정수 절삭"),
    ("f64_sqrt", "fn f64_sqrt(bits: i64) -> i64 — SSE2 제곱근"),
    ("f64_add", "fn f64_add(a: i64, b: i64) -> i64 — SSE2 덧셈"),
    ("f64_sub", "fn f64_sub(a: i64, b: i64) -> i64 — SSE2 뺄셈"),
    ("f64_mul", "fn f64_mul(a: i64, b: i64) -> i64 — SSE2 곱셈"),
    ("f64_div", "fn f64_div(a: i64, b: i64) -> i64 — SSE2 나눗셈"),
    ("f64_lt", "fn f64_lt(a: i64, b: i64) -> i64 — NaN 안전 비교 (a < b)"),
    ("f64_eq", "fn f64_eq(a: i64, b: i64) -> i64 — NaN 안전 비교 (a == b)"),
    ("bit_and", "fn bit_and(a: i64, b: i64) -> i64 — 비트 AND"),
    ("bit_or", "fn bit_or(a: i64, b: i64) -> i64 — 비트 OR"),
    ("bit_xor", "fn bit_xor(a: i64, b: i64) -> i64 — 비트 XOR"),
    ("shl", "fn shl(a: i64, b: i64) -> i64 — 왼쪽 시프트"),
    ("shr", "fn shr(a: i64, b: i64) -> i64 — 오른쪽 논리 시프트"),
];

fn hover_for_symbol(word: &str, prog: Option<&Program>) -> Option<String> {
    if let Some(p) = prog {
        for f in &p.functions {
            if f.name == word {
                let vis = if f.is_pub { "pub " } else { "" };
                let params: Vec<String> = f
                    .params
                    .iter()
                    .map(|pr| format!("{}: {}", pr.name, pr.ty.to_sig()))
                    .collect();
                let effs = f
                    .effects
                    .as_ref()
                    .map(|e| format!(" effects {{ {} }}", e.join(", ")))
                    .unwrap_or_default();
                let mut md = format!(
                    "```synapse\n{vis}fn {}({}) -> {}{effs}\n```",
                    f.name,
                    params.join(", "),
                    f.ret_type.to_sig()
                );
                if !f.requires.is_empty() || !f.ensures.is_empty() {
                    md.push_str(&format!(
                        "\n계약: `requires` {}개 · `ensures` {}개",
                        f.requires.len(),
                        f.ensures.len()
                    ));
                }
                return Some(md);
            }
        }
        for s in &p.structs {
            if s.name == word {
                let vis = if s.is_pub { "pub " } else { "" };
                let fields: Vec<String> = s
                    .fields
                    .iter()
                    .map(|(n, t)| format!("{n}: {}", t.to_sig()))
                    .collect();
                return Some(format!(
                    "```synapse\n{vis}struct {} {{ {} }}\n```",
                    s.name,
                    fields.join(", ")
                ));
            }
        }
        for pol in &p.policies {
            if pol.name == word {
                return Some(format!(
                    "```synapse\npolicy {} (caps={} · quotas={})\n```",
                    pol.name,
                    pol.allowed_caps.len(),
                    pol.quotas.len()
                ));
            }
        }
    }
    for (name, desc) in LSP_BUILTINS {
        if *name == word {
            return Some(format!("**내장 함수**\n\n`{desc}`"));
        }
    }
    None
}

fn definition_for_symbol(uri: &str, word: &str, prog: Option<&Program>) -> Option<String> {
    let p = prog?;
    let (line, col) = p
        .functions
        .iter()
        .find(|f| f.name == word)
        .map(|f| (f.span.line, f.span.col))
        .or_else(|| {
            p.structs
                .iter()
                .find(|s| s.name == word)
                .map(|s| (s.span.line, s.span.col))
        })
        .or_else(|| {
            p.policies
                .iter()
                .find(|pol| pol.name == word)
                .map(|pol| (pol.span.line, pol.span.col))
        })?;
    let l0 = line.saturating_sub(1);
    let c0 = col.saturating_sub(1);
    let c1 = c0 + word.len();
    Some(format!(
        "{{\"uri\":\"{}\",\"range\":{{\"start\":{{\"line\":{l0},\"character\":{c0}}},\"end\":{{\"line\":{l0},\"character\":{c1}}}}}}}",
        escape_json(uri)
    ))
}

fn completion_items_json(prog: Option<&Program>) -> String {
    let mut items = Vec::new();
    for kw in LSP_KEYWORDS {
        items.push(format!(
            "{{\"label\":\"{}\",\"kind\":14}}",
            escape_json(kw)
        ));
    }
    for (name, desc) in LSP_BUILTINS {
        items.push(format!(
            "{{\"label\":\"{}\",\"kind\":3,\"detail\":\"{}\"}}",
            escape_json(name),
            escape_json(desc)
        ));
    }
    if let Some(p) = prog {
        for f in &p.functions {
            items.push(format!(
                "{{\"label\":\"{}\",\"kind\":3,\"detail\":\"fn -> {}\"}}",
                escape_json(&f.name),
                escape_json(&f.ret_type.to_sig())
            ));
        }
        for s in &p.structs {
            items.push(format!(
                "{{\"label\":\"{}\",\"kind\":22,\"detail\":\"struct\"}}",
                escape_json(&s.name)
            ));
        }
        for pol in &p.policies {
            items.push(format!(
                "{{\"label\":\"{}\",\"kind\":10,\"detail\":\"policy\"}}",
                escape_json(&pol.name)
            ));
        }
    }
    format!("[{}]", items.join(","))
}

struct LspState {
    docs: HashMap<String, String>,
    asts: HashMap<String, Program>,
    shutdown_requested: bool,
}

impl LspState {
    fn new() -> Self {
        Self {
            docs: HashMap::new(),
            asts: HashMap::new(),
            shutdown_requested: false,
        }
    }

    fn handle_message(&mut self, raw: &str) -> (Vec<String>, bool) {
        let mut replies = Vec::new();
        let Ok(msg) = parse_json(raw) else {
            return (replies, false);
        };
        let method = msg.get("method").and_then(Json::as_str).unwrap_or("");
        let id_opt = msg.get("id").map(Json::to_json_string);
        let params = msg.get("params");

        match method {
            "initialize" => {
                if let Some(id) = id_opt {
                    let result = "{\"capabilities\":{\"textDocumentSync\":1,\"hoverProvider\":true,\"definitionProvider\":true,\"completionProvider\":{\"triggerCharacters\":[\".\",\"_\"]}},\"serverInfo\":{\"name\":\"snc-lsp\",\"version\":\"9.1.0\"}}";
                    replies.push(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{result}}}"));
                }
            }
            "initialized" | "$/cancelRequest" => {}
            "shutdown" => {
                self.shutdown_requested = true;
                if let Some(id) = id_opt {
                    replies.push(format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":null}}"));
                }
            }
            "exit" => {
                return (replies, true);
            }
            "textDocument/didOpen" => {
                if let Some(td) = params.and_then(|p| p.get("textDocument")) {
                    if let (Some(uri), Some(text)) = (
                        td.get("uri").and_then(Json::as_str),
                        td.get("text").and_then(Json::as_str),
                    ) {
                        if !self.docs.contains_key(uri) && self.docs.len() >= MAX_OPEN_DOCS {
                            if let Some(evict) = self.docs.keys().next().cloned() {
                                self.docs.remove(&evict);
                                self.asts.remove(&evict);
                            }
                        }
                        self.docs.insert(uri.to_string(), text.to_string());
                        let (diags, ast) = analyze_document(uri, text);
                        if let Some(p) = ast {
                            self.asts.insert(uri.to_string(), p);
                        } else {
                            self.asts.remove(uri);
                        }
                        replies.push(format!(
                            "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":\"{}\",\"diagnostics\":[{}]}}}}",
                            escape_json(uri),
                            diags.join(",")
                        ));
                    }
                }
            }
            "textDocument/didChange" => {
                if let (Some(uri), Some(changes)) = (
                    params
                        .and_then(|p| p.get("textDocument"))
                        .and_then(|td| td.get("uri"))
                        .and_then(Json::as_str),
                    params.and_then(|p| p.get("contentChanges")).and_then(Json::as_arr),
                ) {
                    if let Some(text) = changes
                        .last()
                        .and_then(|c| c.get("text"))
                        .and_then(Json::as_str)
                    {
                        self.docs.insert(uri.to_string(), text.to_string());
                        let (diags, ast) = analyze_document(uri, text);
                        if let Some(p) = ast {
                            self.asts.insert(uri.to_string(), p);
                        } else {
                            self.asts.remove(uri);
                        }
                        replies.push(format!(
                            "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":\"{}\",\"diagnostics\":[{}]}}}}",
                            escape_json(uri),
                            diags.join(",")
                        ));
                    }
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|td| td.get("uri"))
                    .and_then(Json::as_str)
                {
                    self.docs.remove(uri);
                    self.asts.remove(uri);
                    replies.push(format!(
                        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{{\"uri\":\"{}\",\"diagnostics\":[]}}}}",
                        escape_json(uri)
                    ));
                }
            }
            "textDocument/hover" => {
                if let Some(id) = id_opt {
                    let hover_json = Self::resolve_hover(self, params);
                    replies.push(format!(
                        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{hover_json}}}"
                    ));
                }
            }
            "textDocument/definition" => {
                if let Some(id) = id_opt {
                    let def_json = Self::resolve_definition(self, params);
                    replies.push(format!(
                        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{def_json}}}"
                    ));
                }
            }
            "textDocument/completion" => {
                if let Some(id) = id_opt {
                    let uri = params
                        .and_then(|p| p.get("textDocument"))
                        .and_then(|td| td.get("uri"))
                        .and_then(Json::as_str);
                    let prog = uri.and_then(|u| self.asts.get(u));
                    let items = completion_items_json(prog);
                    replies.push(format!(
                        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"isIncomplete\":false,\"items\":{items}}}}}"
                    ));
                }
            }
            _ => {
                if let Some(id) = id_opt {
                    replies.push(format!(
                        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{{\"code\":-32601,\"message\":\"지원하지 않는 LSP 메서드: {}\"}}}}",
                        escape_json(method)
                    ));
                }
            }
        }
        (replies, false)
    }

    fn resolve_hover(&self, params: Option<&Json>) -> String {
        let Some(uri) = params
            .and_then(|p| p.get("textDocument"))
            .and_then(|td| td.get("uri"))
            .and_then(Json::as_str)
        else {
            return "null".to_string();
        };
        let Some(pos) = params.and_then(|p| p.get("position")) else {
            return "null".to_string();
        };
        let line = pos.get("line").and_then(Json::as_u64).unwrap_or(0) as usize;
        let ch = pos.get("character").and_then(Json::as_u64).unwrap_or(0) as usize;
        let Some(text) = self.docs.get(uri) else {
            return "null".to_string();
        };
        let Some(word) = word_at_position(text, line, ch) else {
            return "null".to_string();
        };
        match hover_for_symbol(&word, self.asts.get(uri)) {
            Some(md) => format!(
                "{{\"contents\":{{\"kind\":\"markdown\",\"value\":\"{}\"}}}}",
                escape_json(&md)
            ),
            None => "null".to_string(),
        }
    }

    fn resolve_definition(&self, params: Option<&Json>) -> String {
        let Some(uri) = params
            .and_then(|p| p.get("textDocument"))
            .and_then(|td| td.get("uri"))
            .and_then(Json::as_str)
        else {
            return "null".to_string();
        };
        let Some(pos) = params.and_then(|p| p.get("position")) else {
            return "null".to_string();
        };
        let line = pos.get("line").and_then(Json::as_u64).unwrap_or(0) as usize;
        let ch = pos.get("character").and_then(Json::as_u64).unwrap_or(0) as usize;
        let Some(text) = self.docs.get(uri) else {
            return "null".to_string();
        };
        let Some(word) = word_at_position(text, line, ch) else {
            return "null".to_string();
        };
        definition_for_symbol(uri, &word, self.asts.get(uri)).unwrap_or_else(|| "null".to_string())
    }
}

fn read_lsp_frame<R: BufRead>(reader: &mut R) -> io::Result<Option<String>> {
    let mut content_len: Option<usize> = None;
    loop {
        let mut header = String::new();
        let n = reader.read_line(&mut header)?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = header.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.trim().eq_ignore_ascii_case("Content-Length") {
                content_len = v.trim().parse::<usize>().ok();
            }
        }
    }
    let Some(len) = content_len else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Content-Length 헤더가 누락되었습니다.",
        ));
    };
    if len > MAX_LSP_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("LSP 프레임 크기가 상한({MAX_LSP_FRAME_BYTES}B)을 초과했습니다: {len}B"),
        ));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    String::from_utf8(body).map(Some).map_err(|e| {
        io::Error::new(io::ErrorKind::InvalidData, format!("UTF-8 디코딩 오류: {e}"))
    })
}

fn write_lsp_frame<W: Write>(writer: &mut W, payload: &str) -> io::Result<()> {
    write!(writer, "Content-Length: {}\r\n\r\n{}", payload.len(), payload)?;
    writer.flush()
}

/// `snc lsp` — stdio 기반 0-Dep Synapse Lang LSP 서버 진입점
pub fn cmd_lsp() -> ExitCode {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = stdout.lock();
    let mut state = LspState::new();

    loop {
        match read_lsp_frame(&mut reader) {
            Ok(Some(raw)) => {
                let (replies, should_exit) = state.handle_message(&raw);
                for rep in replies {
                    if let Err(e) = write_lsp_frame(&mut writer, &rep) {
                        eprintln!("[snc lsp] 응답 전송 실패: {e}");
                        return ExitCode::from(1);
                    }
                }
                if should_exit {
                    return if state.shutdown_requested {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::from(1)
                    };
                }
            }
            Ok(None) => return ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("[snc lsp] 프레임 수신 오류: {e}");
                return ExitCode::from(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lsp_diagnostics_and_hover_work() {
        let mut st = LspState::new();
        let (init_rep, done) = st.handle_message(
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}",
        );
        assert!(!done);
        assert!(init_rep[0].contains("hoverProvider"));

        let src = "pub fn add_ok(a: i32, b: i32) -> i32 effects { pure } { return a + b; }\npub fn main() -> i32 effects { pure } { return add_ok(1, 2); }\n";
        let open_msg = format!(
            "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{{\"textDocument\":{{\"uri\":\"file:///demo.sn\",\"languageId\":\"synapse\",\"version\":1,\"text\":\"{}\"}}}}}}",
            escape_json(src)
        );
        let (open_rep, _) = st.handle_message(&open_msg);
        assert!(open_rep[0].contains("\"diagnostics\":[]"));

        let (hover_rep, _) = st.handle_message(
            "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"textDocument/hover\",\"params\":{\"textDocument\":{\"uri\":\"file:///demo.sn\"},\"position\":{\"line\":1,\"character\":48}}}",
        );
        assert!(hover_rep[0].contains("fn add_ok"));

        let (def_rep, _) = st.handle_message(
            "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"textDocument/definition\",\"params\":{\"textDocument\":{\"uri\":\"file:///demo.sn\"},\"position\":{\"line\":1,\"character\":48}}}",
        );
        assert!(def_rep[0].contains("\"line\":0"));

        let (comp_rep, _) = st.handle_message(
            "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"textDocument/completion\",\"params\":{\"textDocument\":{\"uri\":\"file:///demo.sn\"}}}",
        );
        assert!(comp_rep[0].contains("f64_sqrt"));
        assert!(comp_rep[0].contains("add_ok"));

        let bad_src = "pub fn bad() -> i32 effects { pure } { return 1 / 0; }\n";
        let bad_msg = format!(
            "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didChange\",\"params\":{{\"textDocument\":{{\"uri\":\"file:///demo.sn\",\"version\":2}},\"contentChanges\":[{{\"text\":\"{}\"}}]}}}}",
            escape_json(bad_src)
        );
        let (bad_rep, _) = st.handle_message(&bad_msg);
        assert!(bad_rep[0].contains("\"severity\":1"));
    }

    #[test]
    fn lsp_blocks_oversized_frame_and_deep_json_dos() {
        let mut oversized = io::Cursor::new(b"Content-Length: 999999999\r\n\r\n{}".as_slice());
        let err = read_lsp_frame(&mut oversized).expect_err("초대형 Content-Length 거부 필수");
        assert!(err.to_string().contains("상한"));

        let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
        let jerr = parse_json(&deep).expect_err("깊은 중첩 JSON 거부 필수");
        assert!(jerr.contains("깊이"));
    }
}
