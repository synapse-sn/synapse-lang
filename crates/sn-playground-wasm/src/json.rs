//! 0-Dep JSON 직렬화 유틸리티

use crate::ast::Diagnostic;
use crate::vm::{SmtWitness, VmStats, VmTrap};

pub fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn serialize_response(
    ok: bool,
    mode: &str,
    exit_code: i32,
    return_value: i64,
    stdout: &str,
    diagnostics: &[Diagnostic],
    trap: Option<&VmTrap>,
    smt_witness: Option<&SmtWitness>,
    stats: Option<&VmStats>,
    fn_count: usize,
) -> String {
    let mut out = String::with_capacity(512 + stdout.len());
    out.push('{');
    out.push_str(&format!("\"ok\":{},", if ok { "true" } else { "false" }));
    out.push_str(&format!("\"mode\":\"{}\",", escape_json(mode)));
    out.push_str(&format!("\"exitCode\":{},", exit_code));
    out.push_str(&format!("\"returnValue\":{},", return_value));
    out.push_str(&format!("\"returnValueStr\":\"{}\",", return_value));
    out.push_str(&format!("\"stdout\":\"{}\",", escape_json(stdout)));
    out.push_str(&format!("\"fnCount\":{},", fn_count));

    // Diagnostics array
    out.push_str("\"diagnostics\":[");
    for (idx, d) in diagnostics.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"code\":\"{}\",\"id\":\"{}\",\"line\":{},\"col\":{},\"message\":\"{}\",\"fix\":\"{}\"}}",
            escape_json(&d.code),
            escape_json(&d.id),
            d.line,
            d.col,
            escape_json(&d.message),
            escape_json(&d.fix)
        ));
    }
    out.push_str("],");

    // Trap object or null
    if let Some(t) = trap {
        out.push_str(&format!(
            "\"trap\":{{\"exitCode\":{},\"code\":\"{}\",\"line\":{},\"message\":\"{}\"}},",
            t.exit_code,
            escape_json(t.code),
            t.line,
            escape_json(&t.message)
        ));
    } else {
        out.push_str("\"trap\":null,");
    }

    // Concrete SMT counterexample witness + AI suggestion
    if let Some(w) = smt_witness {
        let suggestion = match w.kind {
            "requires" => "guard call site with if/prove matching callee requires { ... }",
            "ensures" => "strengthen body or requires { ... } so return satisfies ensures { ... }",
            "prove" => "add requires { ... } or branch guard proving the prove { ... } lemma",
            _ => "add requires { ... } or branch guard",
        };
        out.push_str(&format!(
            "\"smtWitness\":{{\"kind\":\"{}\",\"line\":{},\"counterexample\":{},\"bound\":{},\"knownFacts\":[",
            escape_json(w.kind),
            w.line,
            w.counterexample,
            w.bound
        ));
        for (idx, f) in w.known_facts.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('"');
            out.push_str(&escape_json(f));
            out.push('"');
        }
        out.push_str(&format!(
            "],\"suggestedContract\":\"{}\"}},",
            escape_json(suggestion)
        ));
    } else {
        out.push_str("\"smtWitness\":null,");
    }

    // Stats object
    if let Some(st) = stats {
        out.push_str(&format!(
            "\"stats\":{{\"steps\":{},\"allocs\":{},\"frees\":{},\"liveBlocks\":{},\"islandBytes\":{},\"engine\":\"synapse-wasm-vm\"}}",
            st.steps, st.allocs, st.frees, st.live_blocks, st.island_bytes
        ));
    } else {
        out.push_str(
            "\"stats\":{\"steps\":0,\"allocs\":0,\"frees\":0,\"liveBlocks\":0,\"islandBytes\":0,\"engine\":\"synapse-wasm-verify\"}",
        );
    }

    out.push('}');
    out
}
