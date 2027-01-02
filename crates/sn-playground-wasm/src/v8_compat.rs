//! Synapse Lang v7.0 / v8.0 브라우저 플레이그라운드 호환성 검사 및 설탕 전개기 (0-Dep, 초경량 WASM)
//! - Track C-1 정적 검증 패리티: `E102`(Trait Bound/`where`), `E103`(명시적 수명 `'a`), `E104`(엄격 Trait/`dyn Trait`)
//! - Track B-1 문법 전개: 문자열 보간 `f"..."`, 일반화 `if let` / `while let` (`else if let` 포함)

use crate::ast::Diagnostic;
use crate::config::{ERR_LIFETIME, ERR_TRAIT_BOUND, ERR_TRAIT_IMPL};

/// 단일 평탄 엔트리로 모든 테이블 통합 (Vec<T> 단형화 코드 크기 최소화)
#[derive(Clone, Copy)]
struct Rec<'a> {
    a: &'a str,
    b: &'a str,
    n: usize,
    m: usize,
}

#[inline(never)]
fn join_s(parts: &[&str]) -> String {
    let mut s = String::new();
    for p in parts { s.push_str(p); }
    s
}

#[inline(never)]
fn push_diag(diags: &mut Vec<Diagnostic>, code: &str, id: &str, line: usize, msg: String, fix: &str) {
    diags.push(Diagnostic {
        code: String::from(code),
        id: String::from(id),
        line,
        col: 1,
        message: msg,
        fix: String::from(fix),
    });
}

#[inline(never)]
fn has_rec(v: &[Rec<'_>], a: &str, b: &str) -> bool {
    for r in v { if r.a == a && r.b == b { return true; } }
    false
}

#[inline(never)]
fn find_rec_b<'a>(v: &[Rec<'a>], a: &str, rev: bool) -> Option<&'a str> {
    if rev {
        let mut i = v.len();
        while i > 0 { i -= 1; if v[i].a == a { return Some(v[i].b); } }
    } else {
        for r in v { if r.a == a { return Some(r.b); } }
    }
    None
}

#[inline(never)]
fn line_at(src: &str, idx: usize) -> usize {
    let mut c = 1usize;
    let b = src.as_bytes();
    let lim = idx.min(b.len());
    let mut i = 0;
    while i < lim { if b[i] == b'\n' { c += 1; } i += 1; }
    c
}

fn is_id(b: u8) -> bool { b.is_ascii_alphanumeric() || b == b'_' }

#[inline(never)]
pub(crate) fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_whitespace() { i += 1; }
    i
}

#[inline(never)]
pub(crate) fn read_id<'a>(s: &'a str, b: &[u8], i: usize) -> Option<(&'a str, usize)> {
    let st = skip_ws(b, i);
    let mut e = st;
    while e < b.len() && is_id(b[e]) { e += 1; }
    if e > st { Some((&s[st..e], e)) } else { None }
}

#[inline(never)]
pub(crate) fn skip_str(b: &[u8], mut i: usize) -> usize {
    i += 1;
    while i < b.len() && b[i] != b'"' {
        i += if b[i] == b'\\' && i + 1 < b.len() { 2 } else { 1 };
    }
    if i < b.len() { i + 1 } else { i }
}

#[inline(never)]
pub(crate) fn skip_comment_or_str(b: &[u8], i: usize) -> Option<usize> {
    if b[i] == b'"' { return Some(skip_str(b, i)); }
    if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
        let mut k = i + 2;
        while k < b.len() && b[k] != b'\n' { k += 1; }
        return Some(k);
    }
    if b[i] == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
        let mut k = i + 2;
        while k + 1 < b.len() && !(b[k] == b'*' && b[k + 1] == b'/') { k += 1; }
        return Some((k + 2).min(b.len()));
    }
    None
}

#[inline(never)]
pub(crate) fn skip_pair(b: &[u8], start: usize, open: u8, close: u8) -> Option<usize> {
    let (mut i, mut d) = (start, 0i32);
    while i < b.len() {
        if let Some(nx) = skip_comment_or_str(b, i) { i = nx; continue; }
        if b[i] == open { d += 1; }
        else if b[i] == close { d -= 1; if d == 0 { return Some(i + 1); } }
        i += 1;
    }
    None
}

#[inline(never)]
pub(crate) fn split_csv(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut st, mut d, b, mut i) = (0usize, 0i32, s.as_bytes(), 0usize);
    while i < b.len() {
        if b[i] == b'"' { i = skip_str(b, i); continue; }
        match b[i] {
            b'<' | b'(' | b'[' | b'{' => d += 1,
            b'>' | b')' | b']' | b'}' => d -= 1,
            b',' if d == 0 => { out.push(s[st..i].trim()); st = i + 1; }
            _ => {}
        }
        i += 1;
    }
    let tail = s[st..].trim();
    if !tail.is_empty() { out.push(tail); }
    out
}

#[inline(never)]
fn push_nls(out: &mut String, s: &str) {
    for &b in s.as_bytes() { if b == b'\n' { out.push('\n'); } }
}

#[inline(never)]
fn is_kw_at(src: &str, b: &[u8], i: usize, kw: &str) -> bool {
    let prev = i > 0 && is_id(b[i - 1]);
    if prev || !src[i..].starts_with(kw) { return false; }
    let e = i + kw.len();
    e == b.len() || !is_id(b[e])
}

/// 컴팩트 f64 포맷 (`core::fmt::float` 테이블 미사용, NaN/Inf/대형수/과학표기 안전)
pub fn fmt_f64_compact(v: f64, spec: &str) -> String {
    if v.is_nan() {
        return String::from("NaN");
    }
    if v.is_infinite() {
        return String::from(if v.is_sign_negative() { "-Inf" } else { "Inf" });
    }
    let has_explicit_prec = spec.starts_with('.');
    let mut prec = if has_explicit_prec { 2usize } else { 6usize };
    if let Some(p) = spec.strip_prefix('.') {
        let mut parsed = 0usize;
        let mut any = false;
        for &ch in p.as_bytes() {
            if ch.is_ascii_digit() {
                parsed = parsed.saturating_mul(10).saturating_add((ch - b'0') as usize);
                any = true;
            } else {
                break;
            }
        }
        if any {
            prec = parsed.min(15);
        }
    }
    let mut out = String::new();
    let mut x = v;
    if x < 0.0 || (x == 0.0 && x.is_sign_negative()) {
        out.push('-');
        x = -x;
    }
    if x != 0.0 && ((!has_explicit_prec && (x >= 1e15 || x < 1e-4)) || x >= 1e18) {
        let mut exp: i32 = 0;
        let mut m = x;
        while m >= 10.0 && exp < 320 {
            m /= 10.0;
            exp += 1;
        }
        while m < 1.0 && exp > -320 {
            m *= 10.0;
            exp -= 1;
        }
        let sp = prec.min(12);
        let mut scale: u128 = 1;
        for _ in 0..sp { scale *= 10; }
        let mut scaled = (m * (scale as f64) + 0.5) as u128;
        if scaled >= 10 * scale {
            scaled /= 10;
            exp += 1;
        }
        out.push_str(&(scaled / scale).to_string());
        if sp > 0 {
            let mut frac = String::with_capacity(sp);
            let fp = scaled % scale;
            let mut dv = scale / 10;
            while dv > 0 {
                frac.push((b'0' + ((fp / dv) % 10) as u8) as char);
                dv /= 10;
            }
            if !has_explicit_prec {
                while frac.len() > 1 && frac.ends_with('0') { frac.pop(); }
            }
            out.push('.');
            out.push_str(&frac);
        }
        out.push('e');
        if exp >= 0 { out.push('+'); }
        out.push_str(&exp.to_string());
        return out;
    }
    let mut scale: u128 = 1;
    for _ in 0..prec { scale *= 10; }
    let scaled = (x * (scale as f64) + 0.5) as u128;
    out.push_str(&(scaled / scale).to_string());
    if prec > 0 {
        let mut frac = String::with_capacity(prec);
        let fp = scaled % scale;
        let mut dv = scale / 10;
        while dv > 0 {
            frac.push((b'0' + ((fp / dv) % 10) as u8) as char);
            dv /= 10;
        }
        if !has_explicit_prec {
            while frac.len() > 1 && frac.ends_with('0') { frac.pop(); }
        }
        out.push('.');
        out.push_str(&frac);
    }
    out
}

/// 컴팩트 16진수 포맷 (`core::fmt::LowerHex` 미사용)
pub fn fmt_hex_compact(mut u: u64) -> String {
    if u == 0 { return String::from("0"); }
    let mut rev = [0u8; 16];
    let mut k = 0usize;
    let hex = b"0123456789abcdef";
    while u != 0 && k < 16 { rev[k] = hex[(u & 15) as usize]; u >>= 4; k += 1; }
    let mut out = String::with_capacity(k);
    while k > 0 { k -= 1; out.push(rev[k] as char); }
    out
}

pub fn check_and_expand_v8(source: &str) -> Result<String, Vec<Diagnostic>> {
    let has_v7 = source.contains("trait ")
        || source.contains("where ")
        || source.contains("dyn_box")
        || source.contains('\'')
        || source.contains(" for ")
        || source.contains("Self");
    let has_v8 = source.contains("if let ") || source.contains("while let ") || source.contains("f\"");
    if !has_v7 && !has_v8 { return Ok(String::from(source)); }
    let mut diags = Vec::new();
    if has_v7 {
        validate_v7(source, &mut diags);
        if !diags.is_empty() { return Err(diags); }
    }
    let s1 = if has_v7 { strip_v7_syntax(source) } else { String::from(source) };
    let s2 = expand_if_while_let(&s1, 0);
    Ok(expand_fstrings(&s2))
}

fn collect_methods<'a>(tag: &'a str, body: &'a str, allow_decl: bool, out: &mut Vec<Rec<'a>>) {
    let (b, n, mut i) = (body.as_bytes(), body.len(), 0usize);
    while i < n {
        if let Some(nx) = skip_comment_or_str(b, i) { i = nx; continue; }
        if is_kw_at(body, b, i, "fn") {
            if let Some((mn, a1)) = read_id(body, b, i + 2) {
                let p = skip_ws(b, a1);
                if p < n && b[p] == b'(' {
                    if let Some(pe) = skip_pair(b, p, b'(', b')') {
                        let ar = split_csv(&body[p + 1..pe - 1]).len();
                        let mut k = pe;
                        while k < n && b[k] != b';' && b[k] != b'{' { k += 1; }
                        let has_body = k < n && b[k] == b'{';
                        if allow_decl || has_body {
                            out.push(Rec { a: tag, b: mn, n: ar, m: usize::from(has_body) });
                        }
                        i = if has_body { skip_pair(b, k, b'{', b'}').unwrap_or(n) } else { (k + 1).min(n) };
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
}

fn first_lt(s: &str) -> Option<&str> {
    let b = s.as_bytes();
    let mut i = 0;
    while i + 1 < b.len() {
        if b[i] == b'\'' && is_id(b[i + 1]) {
            let mut e = i + 1;
            while e < b.len() && is_id(b[e]) { e += 1; }
            return Some(&s[i..e]);
        }
        i += 1;
    }
    None
}

fn validate_v7<'a>(src: &'a str, diags: &mut Vec<Diagnostic>) {
    let (b, n) = (src.as_bytes(), src.len());
    let mut trait_sigs: Vec<Rec<'a>> = Vec::new(); // a=trait, b=method, n=arity, m=has_default
    let mut impl_pairs: Vec<Rec<'a>> = Vec::new(); // a=trait, b=type
    let mut fn_bounds: Vec<Rec<'a>> = Vec::new();  // a=fn, b=trait, n=tidx, m=pidx
    let mut var_types: Vec<Rec<'a>> = Vec::new();  // a=var, b=type

    let mut i = 0usize;
    while i < n {
        if let Some(nx) = skip_comment_or_str(b, i) { i = nx; continue; }
        if is_kw_at(src, b, i, "trait") {
            if let Some((tname, a1)) = read_id(src, b, i + 5) {
                let mut p = skip_ws(b, a1);
                if p < n && b[p] == b'<' { p = skip_ws(b, skip_pair(b, p, b'<', b'>').unwrap_or(n)); }
                if p < n && b[p] == b'{' {
                    if let Some(bend) = skip_pair(b, p, b'{', b'}') {
                        collect_methods(tname, &src[p + 1..bend - 1], true, &mut trait_sigs);
                        i = bend; continue;
                    }
                }
            }
        } else if is_kw_at(src, b, i, "impl") {
            let mut p = skip_ws(b, i + 4);
            if p < n && b[p] == b'<' { p = skip_pair(b, p, b'<', b'>').unwrap_or(n); }
            if let Some((tr_n, a1)) = read_id(src, b, p) {
                let mut p2 = skip_ws(b, a1);
                if p2 < n && b[p2] == b'<' { p2 = skip_pair(b, p2, b'<', b'>').unwrap_or(n); }
                if let Some(("for", a2)) = read_id(src, b, p2) {
                    if let Some((ty_n, a3)) = read_id(src, b, a2) {
                        let mut pb = skip_ws(b, a3);
                        if pb < n && b[pb] == b'<' { pb = skip_ws(b, skip_pair(b, pb, b'<', b'>').unwrap_or(n)); }
                        if pb < n && b[pb] == b'{' {
                            if let Some(bend) = skip_pair(b, pb, b'{', b'}') {
                                impl_pairs.push(Rec { a: tr_n, b: ty_n, n: 0, m: 0 });
                                let mut ims: Vec<Rec<'a>> = Vec::new();
                                collect_methods("", &src[pb + 1..bend - 1], false, &mut ims);
                                let ln = line_at(src, i);
                                for r in &trait_sigs {
                                    if r.a != tr_n { continue; }
                                    if let Some(got) = ims.iter().find(|x| x.b == r.b) {
                                        if got.n != r.n {
                                            push_diag(diags, ERR_TRAIT_IMPL, "SN-TRAIT-001", ln,
                                                join_s(&["`impl ", tr_n, " for ", ty_n, "` 메서드 `", r.b, "` 인자 수 불일치"]),
                                                "트레이트 메서드 시그니처를 일치시키세요.");
                                        }
                                    } else if r.m == 0 {
                                        push_diag(diags, ERR_TRAIT_IMPL, "SN-TRAIT-001", ln,
                                            join_s(&["`impl ", tr_n, " for ", ty_n, "`에 필수 메서드 `", r.b, "` 누락"]),
                                            "필수 트레이트 메서드를 구현하세요.");
                                    }
                                }
                                i = bend; continue;
                            }
                        }
                    }
                }
            }
        } else if is_kw_at(src, b, i, "fn") {
            if let Some((fname, a1)) = read_id(src, b, i + 2) {
                let p = skip_ws(b, a1);
                if p < n && b[p] == b'<' {
                    if let Some(gt) = skip_pair(b, p, b'<', b'>') {
                        let gen_in = &src[p + 1..gt - 1];
                        let pp = skip_ws(b, gt);
                        if pp < n && b[pp] == b'(' {
                            if let Some(pe) = skip_pair(b, pp, b'(', b')') {
                                let params_s = &src[pp + 1..pe - 1];
                                let mut he = pe;
                                while he < n && b[he] != b';' {
                                    if b[he] == b'{' {
                                        let bef = src[pe..he].trim_end();
                                        if bef.ends_with("effects") || bef.ends_with("requires") || bef.ends_with("ensures") {
                                            he = skip_pair(b, he, b'{', b'}').unwrap_or(n);
                                            continue;
                                        }
                                        break;
                                    }
                                    he += 1;
                                }
                                let hdr_tail = &src[pe..he];
                                if gen_in.contains('\'') && he < n && b[he] == b'{' {
                                    if let Some(fe) = skip_pair(b, he, b'{', b'}') {
                                        check_lifetimes(src, fname, gen_in, params_s, hdr_tail, &src[he + 1..fe - 1], he + 1, diags);
                                    }
                                }
                                let mut tps: Vec<&'a str> = Vec::new();
                                let mut tmp_b: Vec<Rec<'a>> = Vec::new();
                                for part in split_csv(gen_in) {
                                    if part.starts_with('\'') || part.is_empty() { continue; }
                                    if let Some((tp, tr)) = part.split_once(':') {
                                        let idx = tps.len(); tps.push(tp.trim());
                                        for t1 in tr.split('+') { if !t1.trim().is_empty() { tmp_b.push(Rec { a: fname, b: t1.trim(), n: idx, m: 999 }); } }
                                    } else { tps.push(part.trim()); }
                                }
                                if let Some(wp) = hdr_tail.find("where") {
                                    let wt = &hdr_tail[wp + 5..];
                                    let we = wt.find("effects").or_else(|| wt.find("requires")).or_else(|| wt.find("ensures")).unwrap_or(wt.len());
                                    for cl in split_csv(&wt[..we]) {
                                        if let Some((l, r)) = cl.split_once(':') {
                                            let lt = l.trim();
                                            if !lt.starts_with('\'') {
                                                if let Some(idx) = tps.iter().position(|&x| x == lt) {
                                                    for t1 in r.split('+') { if !t1.trim().is_empty() { tmp_b.push(Rec { a: fname, b: t1.trim(), n: idx, m: 999 }); } }
                                                }
                                            }
                                        }
                                    }
                                }
                                let ps_list = split_csv(params_s);
                                for mut rec in tmp_b {
                                    for (pidx, pi) in ps_list.iter().enumerate() {
                                        if let Some((_, pty)) = pi.split_once(':') {
                                            let cty = pty.trim().trim_start_matches('&').trim_start_matches("mut").trim();
                                            if cty == tps[rec.n] { rec.m = pidx; break; }
                                        }
                                    }
                                    fn_bounds.push(rec);
                                }
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }

    // Pass 2: dyn_box(E104) + 제네릭 Trait Bound 호출(E102)
    i = 0;
    while i < n {
        if let Some(nx) = skip_comment_or_str(b, i) { i = nx; continue; }
        if is_kw_at(src, b, i, "let") {
            let mut p = skip_ws(b, i + 3);
            for kw in ["own", "mut", "own"] {
                if is_kw_at(src, b, p, kw) { p = skip_ws(b, p + kw.len()); }
            }
            if let Some((vn, a1)) = read_id(src, b, p) {
                let p2 = skip_ws(b, a1);
                if p2 < n && b[p2] == b':' {
                    if let Some((ty, _)) = read_id(src, b, p2 + 1) { var_types.push(Rec { a: vn, b: ty, n: 0, m: 0 }); }
                } else if p2 < n && b[p2] == b'=' {
                    if let Some((rh, a2)) = read_id(src, b, p2 + 1) {
                        let p3 = skip_ws(b, a2);
                        if p3 < n && b[p3] == b'{' { var_types.push(Rec { a: vn, b: rh, n: 0, m: 0 }); }
                    }
                }
            }
        } else if is_kw_at(src, b, i, "dyn_box") {
            let p = skip_ws(b, i + 7);
            if p + 2 < n && &b[p..p + 3] == b"::<" {
                if let Some(gt) = skip_pair(b, p + 2, b'<', b'>') {
                    let ps = split_csv(&src[p + 3..gt - 1]);
                    if ps.len() >= 2 && !has_rec(&impl_pairs, ps[0], ps[1]) {
                        push_diag(diags, ERR_TRAIT_IMPL, "SN-TRAIT-001", line_at(src, i),
                            join_s(&["`dyn_box::<", ps[0], ", ", ps[1], ">`: `", ps[1], "`는 `", ps[0], "` 미구현"]),
                            "해당 타입에 트레이트를 구현하세요.");
                    }
                    i = gt; continue;
                }
            }
        } else if !fn_bounds.is_empty() && !(i > 0 && is_id(b[i - 1])) && is_id(b[i]) && !b[i].is_ascii_digit() {
            if let Some((id, a1)) = read_id(src, b, i) {
                if !(i >= 3 && src[..i].trim_end().ends_with("fn")) && fn_bounds.iter().any(|r| r.a == id) {
                    let p = skip_ws(b, a1);
                    let mut explicit = Vec::new();
                    let mut call_args = Vec::new();
                    if p + 2 < n && &b[p..p + 3] == b"::<" {
                        if let Some(gt) = skip_pair(b, p + 2, b'<', b'>') { explicit = split_csv(&src[p + 3..gt - 1]); }
                    } else if p < n && b[p] == b'(' {
                        if let Some(pe) = skip_pair(b, p, b'(', b')') { call_args = split_csv(&src[p + 1..pe - 1]); }
                    }
                    for r in &fn_bounds {
                        if r.a != id { continue; }
                        let conc = if r.n < explicit.len() {
                            Some(explicit[r.n])
                        } else if r.m < call_args.len() {
                            find_rec_b(&var_types, call_args[r.m].trim(), true)
                        } else { None };
                        if let Some(ty) = conc {
                            if !has_rec(&impl_pairs, r.b, ty) {
                                push_diag(diags, ERR_TRAIT_BOUND, "SN-GEN-002", line_at(src, i),
                                    join_s(&["`", id, "` 바운드 위반: `", ty, "`는 `", r.b, "` 미구현"]),
                                    "트레이트 바운드를 만족하는 타입을 전달하세요.");
                            }
                        }
                    }
                }
                i = a1; continue;
            }
        }
        i += 1;
    }
}

#[allow(clippy::too_many_arguments)]
fn check_lifetimes<'a>(
    full: &'a str, fname: &'a str, gen_in: &'a str, params_s: &'a str,
    hdr_tail: &'a str, body: &'a str, body_off: usize, diags: &mut Vec<Diagnostic>,
) {
    let Some(ret_lt) = hdr_tail.find("->").and_then(|p| first_lt(&hdr_tail[p + 2..])) else { return; };
    let mut lts: Vec<&'a str> = Vec::new();
    let mut rels: Vec<Rec<'a>> = Vec::new();
    for part in split_csv(gen_in) {
        if let Some(lt) = first_lt(part) {
            if !lts.contains(&lt) { lts.push(lt); }
            rels.push(Rec { a: lt, b: lt, n: 0, m: 0 });
        }
    }
    for sc in [gen_in, hdr_tail.find("where").map(|p| &hdr_tail[p + 5..]).unwrap_or("")] {
        for part in split_csv(sc) {
            if let Some((l, r)) = part.split_once(':') {
                if let (Some(la), Some(lb)) = (first_lt(l), first_lt(r)) { rels.push(Rec { a: la, b: lb, n: 0, m: 0 }); }
            }
        }
    }
    for &m in &lts {
        for &a in &lts {
            for &b in &lts {
                if has_rec(&rels, a, m) && has_rec(&rels, m, b) && !has_rec(&rels, a, b) {
                    rels.push(Rec { a, b, n: 0, m: 0 });
                }
            }
        }
    }
    let mut plts: Vec<Rec<'a>> = Vec::new();
    for pi in split_csv(params_s) {
        if let Some((pn, pty)) = pi.split_once(':') {
            if let Some(lt) = first_lt(pty) {
                plts.push(Rec { a: pn.trim().trim_start_matches("mut").trim(), b: lt, n: 0, m: 0 });
            }
        }
    }
    let (bb, mut j) = (body.as_bytes(), 0usize);
    while j < bb.len() {
        if is_kw_at(body, bb, j, "return") {
            let mut e = j + 6;
            while e < bb.len() && bb[e] != b';' { e += 1; }
            let expr = body[j + 6..e].trim();
            let ln = line_at(full, body_off + j);
            if expr.starts_with('&') {
                let tgt = expr.trim_start_matches('&').trim_start_matches("mut").trim();
                if find_rec_b(&plts, tgt, false).is_none() {
                    push_diag(diags, ERR_LIFETIME, "SN-LT-001", ln,
                        join_s(&["`", fname, "` 로컬 `", tgt, "` 참조가 반환 수명 `", ret_lt, "`보다 먼저 소멸"]),
                        "입력 참조 또는 소유 값을 반환하세요.");
                }
            } else if let Some(plt) = find_rec_b(&plts, expr, false) {
                if !has_rec(&rels, plt, ret_lt) {
                    push_diag(diags, ERR_LIFETIME, "SN-LT-001", ln,
                        join_s(&["`", fname, "` 반환 `", expr, "`(", plt, ")가 `", ret_lt, "` 수명 미충족"]),
                        "`where 'b: 'a` 제약을 추가하세요.");
                }
            }
            j = e;
        }
        j += 1;
    }
}

fn replace_self_ident(body: &str, ty_name: &str) -> String {
    if !body.contains("Self") {
        return String::from(body);
    }
    let (b, n, mut i, mut last) = (body.as_bytes(), body.len(), 0usize, 0usize);
    let mut out = String::with_capacity(n + 16);
    while i < n {
        if let Some(nx) = skip_comment_or_str(b, i) { i = nx; continue; }
        if is_kw_at(body, b, i, "Self") {
            out.push_str(&body[last..i]);
            out.push_str(ty_name);
            i += 4;
            last = i;
            continue;
        }
        i += 1;
    }
    out.push_str(&body[last..]);
    out
}

fn collect_default_methods<'a>(tname: &'a str, body: &'a str, out: &mut Vec<(&'a str, &'a str, &'a str)>) {
    let (b, n, mut i) = (body.as_bytes(), body.len(), 0usize);
    while i < n {
        if let Some(nx) = skip_comment_or_str(b, i) { i = nx; continue; }
        if is_kw_at(body, b, i, "fn") {
            if let Some((mn, a1)) = read_id(body, b, i + 2) {
                let p = skip_ws(b, a1);
                if p < n && b[p] == b'(' {
                    if let Some(pe) = skip_pair(b, p, b'(', b')') {
                        let mut k = pe;
                        while k < n && b[k] != b';' {
                            if b[k] == b'{' {
                                let bef = body[pe..k].trim_end();
                                if bef.ends_with("effects") || bef.ends_with("requires") || bef.ends_with("ensures") {
                                    k = skip_pair(b, k, b'{', b'}').unwrap_or(n);
                                    continue;
                                }
                                break;
                            }
                            k += 1;
                        }
                        if k < n && b[k] == b'{' {
                            let bend = skip_pair(b, k, b'{', b'}').unwrap_or(n);
                            out.push((tname, mn, &body[i..bend]));
                            i = bend;
                            continue;
                        }
                        i = (k + 1).min(n);
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
}

fn strip_v7_syntax(src: &str) -> String {
    let (b, n, mut i, mut last) = (src.as_bytes(), src.len(), 0usize, 0usize);
    let mut trait_defaults: Vec<(&str, &str, &str)> = Vec::new();
    let mut out = String::with_capacity(n + 128);
    while i < n {
        if let Some(nx) = skip_comment_or_str(b, i) { i = nx; continue; }
        if b[i] == b'\'' {
            if i + 2 < n && b[i + 1] != b'\\' && b[i + 2] == b'\'' { i += 3; continue; }
            if i + 3 < n && b[i + 1] == b'\\' && b[i + 3] == b'\'' { i += 4; continue; }
            if i + 1 < n && is_id(b[i + 1]) {
                out.push_str(&src[last..i]);
                i += 1; while i < n && is_id(b[i]) { i += 1; }
                let j = skip_ws(b, i);
                if j < n && b[j] == b',' { i = j + 1; }
                last = i; continue;
            }
        }
        if b[i] == b'<' && i + 1 < n && b[i + 1] == b'\'' {
            if let Some(gt) = skip_pair(b, i, b'<', b'>') {
                if split_csv(&src[i + 1..gt - 1]).iter().all(|p| p.starts_with('\'')) {
                    out.push_str(&src[last..i]); push_nls(&mut out, &src[i..gt]); i = gt; last = i; continue;
                }
            }
        }
        if is_kw_at(src, b, i, "trait") {
            let tname = read_id(src, b, i + 5).map(|(t, _)| t).unwrap_or("");
            let mut p = i + 5; while p < n && b[p] != b'{' { p += 1; }
            if let Some(bend) = skip_pair(b, p, b'{', b'}') {
                if !tname.is_empty() && p + 1 < bend {
                    collect_default_methods(tname, &src[p + 1..bend - 1], &mut trait_defaults);
                }
                out.push_str(&src[last..i]); push_nls(&mut out, &src[i..bend]); i = bend; last = i; continue;
            }
        }
        if is_kw_at(src, b, i, "impl") {
            let mut p = skip_ws(b, i + 4);
            if p < n && b[p] == b'<' { p = skip_ws(b, skip_pair(b, p, b'<', b'>').unwrap_or(n)); }
            if let Some((first_id, a1)) = read_id(src, b, p) {
                let mut p2 = skip_ws(b, a1);
                if p2 < n && b[p2] == b'<' { p2 = skip_ws(b, skip_pair(b, p2, b'<', b'>').unwrap_or(n)); }
                if let Some(("for", a2)) = read_id(src, b, p2) {
                    if let Some((ty_n, a3)) = read_id(src, b, a2) {
                        let mut pb = skip_ws(b, a3);
                        if pb < n && b[pb] == b'<' { pb = skip_ws(b, skip_pair(b, pb, b'<', b'>').unwrap_or(n)); }
                        if pb < n && b[pb] == b'{' {
                            if let Some(bend) = skip_pair(b, pb, b'{', b'}') {
                                let inner = &src[pb + 1..bend - 1];
                                let mut ims: Vec<Rec<'_>> = Vec::new();
                                collect_methods("", inner, false, &mut ims);
                                out.push_str(&src[last..i]);
                                out.push_str("impl ");
                                out.push_str(ty_n);
                                push_nls(&mut out, &src[i + 4..pb]);
                                out.push_str(" {");
                                out.push_str(&replace_self_ident(inner, ty_n));
                                for &(tn, mn, raw_fn) in &trait_defaults {
                                    if tn == first_id && !ims.iter().any(|x| x.b == mn) {
                                        out.push(' ');
                                        out.push_str(&replace_self_ident(raw_fn, ty_n));
                                    }
                                }
                                out.push('}');
                                i = bend; last = i; continue;
                            }
                        }
                    }
                    out.push_str(&src[last..i]); out.push_str("impl "); push_nls(&mut out, &src[i + 4..a2]); i = a2; last = i; continue;
                } else if p2 < n && b[p2] == b'{' && src[p2..].contains("Self") {
                    if let Some(bend) = skip_pair(b, p2, b'{', b'}') {
                        out.push_str(&src[last..p2 + 1]);
                        out.push_str(&replace_self_ident(&src[p2 + 1..bend - 1], first_id));
                        out.push('}');
                        i = bend; last = i; continue;
                    }
                }
            }
        }
        if is_kw_at(src, b, i, "where") {
            let mut p = i + 5;
            while p < n && b[p] != b'{' && !src[p..].starts_with("effects") && !src[p..].starts_with("requires") && !src[p..].starts_with("ensures") { p += 1; }
            out.push_str(&src[last..i]); push_nls(&mut out, &src[i..p]); i = p; last = i; continue;
        }
        i += 1;
    }
    out.push_str(&src[last..]);
    out
}

fn expand_if_while_let(src: &str, depth: usize) -> String {
    if depth > 16 || (!src.contains("if let ") && !src.contains("while let ")) { return String::from(src); }
    let (b, n, mut i, mut last, mut seq) = (src.as_bytes(), src.len(), 0usize, 0usize, 0usize);
    let mut out = String::with_capacity(n + 64);
    while i < n {
        if let Some(nx) = skip_comment_or_str(b, i) { i = nx; continue; }
        if is_kw_at(src, b, i, "if") {
            let j1 = skip_ws(b, i + 2);
            if is_kw_at(src, b, j1, "let") {
                if let Some((pat, expr, bs, be)) = parse_pat_hdr(src, b, j1 + 3) {
                    out.push_str(&src[last..i]);
                    let b_exp = expand_if_while_let(&src[bs..be], depth + 1);
                    let mut next_i = be + 1;
                    let mut el_exp = String::new();
                    let j_el = skip_ws(b, next_i);
                    if is_kw_at(src, b, j_el, "else") {
                        let j_nx = skip_ws(b, j_el + 4);
                        if j_nx < n && b[j_nx] == b'{' {
                            if let Some(ee) = skip_pair(b, j_nx, b'{', b'}') {
                                el_exp = expand_if_while_let(&src[j_nx + 1..ee - 1], depth + 1);
                                next_i = ee;
                            }
                        } else if is_kw_at(src, b, j_nx, "if") {
                            let end_c = skip_else_chain(src, b, j_nx);
                            el_exp = expand_if_while_let(&src[j_nx..end_c], depth + 1);
                            next_i = end_c;
                        }
                    }
                    out.push_str(&join_s(&["match ", expr.trim(), " { ", pat.trim(), " => { ", &b_exp, " }, _ => { ", &el_exp, " } }"]));
                    i = next_i; last = i; continue;
                }
            }
        }
        if is_kw_at(src, b, i, "while") {
            let j1 = skip_ws(b, i + 5);
            if is_kw_at(src, b, j1, "let") {
                if let Some((pat, expr, bs, be)) = parse_pat_hdr(src, b, j1 + 3) {
                    out.push_str(&src[last..i]);
                    seq += 1;
                    let sq = seq.to_string();
                    let b_exp = expand_if_while_let(&src[bs..be], depth + 1);
                    out.push_str(&join_s(&[
                        "while true { let __wl_", &sq, " = ", expr.trim(),
                        "; let mut __wlo_", &sq, " = 0; match __wl_", &sq, " { ",
                        pat.trim(), " => { __wlo_", &sq, " = 1; ", &b_exp,
                        " }, _ => { __wlo_", &sq, " = 0; } } if __wlo_", &sq, " == 0 { break; } }",
                    ]));
                    i = be + 1; last = i; continue;
                }
            }
        }
        i += 1;
    }
    out.push_str(&src[last..]);
    out
}

fn parse_pat_hdr<'a>(src: &'a str, b: &[u8], start: usize) -> Option<(&'a str, &'a str, usize, usize)> {
    let ps = skip_ws(b, start);
    let (mut eq, mut d) = (ps, 0i32);
    while eq < b.len() {
        match b[eq] {
            b'(' | b'<' => d += 1,
            b')' | b'>' => d -= 1,
            b'=' if d == 0 && (eq + 1 >= b.len() || b[eq + 1] != b'=') => break,
            b'{' if d == 0 => return None,
            _ => {}
        }
        eq += 1;
    }
    if eq >= b.len() || b[eq] != b'=' { return None; }
    let pat = src[ps..eq].trim();
    if !pat.contains("::") { return None; }
    let es = skip_ws(b, eq + 1);
    let (mut br, mut pd) = (es, 0i32);
    while br < b.len() {
        if b[br] == b'"' { br = skip_str(b, br); continue; }
        match b[br] { b'(' | b'[' => pd += 1, b')' | b']' => pd -= 1, b'{' if pd == 0 => break, _ => {} }
        br += 1;
    }
    if br >= b.len() || b[br] != b'{' { return None; }
    let bend = skip_pair(b, br, b'{', b'}')?;
    Some((pat, &src[es..br], br + 1, bend - 1))
}

fn skip_else_chain(src: &str, b: &[u8], mut cur: usize) -> usize {
    let n = b.len();
    loop {
        let (mut p, mut pd) = (cur, 0i32);
        while p < n && !(pd == 0 && b[p] == b'{') {
            if b[p] == b'(' { pd += 1; } else if b[p] == b')' && pd > 0 { pd -= 1; }
            p += 1;
        }
        if p >= n { return cur; }
        let bend = skip_pair(b, p, b'{', b'}').unwrap_or(n);
        let je = skip_ws(b, bend);
        if is_kw_at(src, b, je, "else") {
            let jn = skip_ws(b, je + 4);
            if is_kw_at(src, b, jn, "if") { cur = jn; continue; }
            if jn < n && b[jn] == b'{' { return skip_pair(b, jn, b'{', b'}').unwrap_or(n); }
        }
        return bend;
    }
}

fn expand_fstrings(src: &str) -> String {
    if !src.contains("f\"") { return String::from(src); }
    let (b, n, mut i, mut last) = (src.as_bytes(), src.len(), 0usize, 0usize);
    let mut out = String::with_capacity(n + 64);
    while i < n {
        if let Some(nx) = skip_comment_or_str(b, i) { i = nx; continue; }
        if !(i > 0 && is_id(b[i - 1])) && b[i] == b'f' && i + 1 < n && b[i + 1] == b'"' {
            if let Some((expr_s, nx)) = desugar_fstr(src, b, i) {
                out.push_str(&src[last..i]); out.push_str(&expr_s); i = nx; last = i; continue;
            }
        }
        i += 1;
    }
    out.push_str(&src[last..]);
    out
}

fn desugar_fstr(src: &str, b: &[u8], start: usize) -> Option<(String, usize)> {
    let (n, mut p) = (b.len(), start + 2);
    let mut acc = String::new();
    let mut lit = String::new();
    let mut lit_st = p;
    let push_part = |acc: &mut String, part: &str| {
        if acc.is_empty() { acc.push_str(part); }
        else { *acc = join_s(&["__sn_fmt_cat(", acc, ", ", part, ")"]); }
    };
    while p < n {
        let ch = b[p];
        if ch == b'\\' && p + 1 < n { p += 2; continue; }
        if ch == b'"' {
            lit.push_str(&src[lit_st..p]);
            if !lit.is_empty() { push_part(&mut acc, &join_s(&["\"", &lit, "\""])); }
            if acc.is_empty() { acc.push_str("\"\""); }
            return Some((acc, p + 1));
        }
        if (ch == b'{' && p + 1 < n && b[p + 1] == b'{') || (ch == b'}' && p + 1 < n && b[p + 1] == b'}') {
            lit.push_str(&src[lit_st..p]); lit.push(ch as char); p += 2; lit_st = p; continue;
        }
        if ch == b'{' {
            lit.push_str(&src[lit_st..p]);
            if !lit.is_empty() { push_part(&mut acc, &join_s(&["\"", &lit, "\""])); lit.clear(); }
            let (es, mut q, mut bd, mut pd) = (p + 1, p + 1, 1i32, 0i32);
            let mut sc: Option<usize> = None;
            while q < n && bd > 0 {
                if b[q] == b'"' { q = skip_str(b, q); continue; }
                match b[q] {
                    b'{' => bd += 1,
                    b'}' => { bd -= 1; if bd == 0 { break; } }
                    b'(' | b'[' if bd == 1 => pd += 1,
                    b')' | b']' if bd == 1 && pd > 0 => pd -= 1,
                    b':' if bd == 1 && pd == 0 && sc.is_none()
                        && !(q > es && b[q - 1] == b':') && !(q + 1 < n && b[q + 1] == b':') => { sc = Some(q); }
                    _ => {}
                }
                q += 1;
            }
            if bd != 0 { return None; }
            let (ep, sp) = match sc { Some(c) => (src[es..c].trim(), src[c + 1..q].trim()), None => (src[es..q].trim(), "") };
            push_part(&mut acc, &join_s(&["__sn_fmt_val(", ep, ", \"", sp, "\")"]));
            p = q + 1; lit_st = p; continue;
        }
        p += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use crate::execute_source;

    #[test]
    fn test_v8_e104_missing_trait_method_and_dyn_box() {
        let bad = "trait Score { fn score(self: i64) -> i64; }\nstruct Player { n: i64 }\nimpl Score for Player {}\npub fn main() -> i32 effects { pure } { return 0; }\n";
        let out = execute_source(bad, 1, 0, 100_000);
        assert!(out.contains("\"ok\":false") && out.contains("E104"), "expected E104: {}", out);

        let bad_dyn = "trait Score { fn score(self: i64) -> i64; }\nstruct Ghost { n: i64 }\npub fn main() -> i32 effects { mem } { let g = Ghost { n: 1 }; let _x = dyn_box::<Score, Ghost>(g); return 0; }\n";
        let out2 = execute_source(bad_dyn, 1, 0, 100_000);
        assert!(out2.contains("\"ok\":false") && out2.contains("E104"), "expected dyn E104: {}", out2);
    }

    #[test]
    fn test_v8_e102_where_trait_bound() {
        let bad = "trait Measurable { fn measure(self: i64) -> i64; }\nstruct Meter { n: i64 }\nstruct Rock { n: i64 }\nimpl Measurable for Meter { fn measure(self: Meter) -> i64 effects { pure } { return 1; } }\nfn run_m<T>(x: T) -> i64 where T: Measurable effects { pure } { return 1; }\npub fn main() -> i32 effects { mem } { let r = Rock { n: 5 }; let _v = run_m(r); return 0; }\n";
        let out = execute_source(bad, 1, 0, 100_000);
        assert!(out.contains("\"ok\":false") && out.contains("E102"), "expected E102: {}", out);
    }

    #[test]
    fn test_v8_e103_explicit_lifetime() {
        let bad = "fn pick<'a, 'b>(x: &'a i64, y: &'b i64) -> &'a i64 effects { pure } { return y; }\npub fn main() -> i32 effects { pure } { return 0; }\n";
        let out = execute_source(bad, 1, 0, 100_000);
        assert!(out.contains("\"ok\":false") && out.contains("E103"), "expected E103: {}", out);

        let good = "fn pick<'a, 'b>(x: &'a i64, y: &'b i64) -> &'a i64 where 'b: 'a effects { pure } { return y; }\npub fn main() -> i32 effects { pure } { return 0; }\n";
        let out_ok = execute_source(good, 1, 0, 100_000);
        assert!(out_ok.contains("\"ok\":true"), "expected ok: {}", out_ok);
    }

    #[test]
    fn test_v8_fstring_and_secret_e82_and_if_let() {
        let src = "enum Shape { Empty, Circle(i64), Rect(i64, i64) }\npub fn main() -> i32 effects { io, mem } {\n  let s = Shape::Rect(4, 7);\n  let mut area = 0;\n  if let Shape::Circle(r) = s { area = r * r; } else if let Shape::Rect(w, h) = s { area = w * h; } else { area = -1; }\n  let pi: f64 = 3.14159;\n  let msg = f\"area={area}, hex={255:x}, pi={pi:.2}, {{ok}}\";\n  println(msg);\n  return 0;\n}\n";
        let out = execute_source(src, 0, 0, 100_000);
        assert!(out.contains("\"ok\":true"), "expected ok: {}", out);
        assert!(out.contains("area=28, hex=ff, pi=3.14, {ok}"), "stdout: {}", out);

        let bad_sec = "fn leak(k: Secret<i64>) -> i32 effects { io, mem } { let s = f\"secret={k}\"; println(s); return 0; }\npub fn main() -> i32 effects { pure } { return 0; }\n";
        let out_sec = execute_source(bad_sec, 1, 0, 100_000);
        assert!(out_sec.contains("\"ok\":false") && out_sec.contains("E82"), "expected E82: {}", out_sec);
    }
}
