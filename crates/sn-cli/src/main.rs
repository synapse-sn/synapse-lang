//! `snc` — Synapse Lang (`.sn` v2.0) 공식 컴파일러 CLI (외부 크레이트 0개)
//! 명령:
//!   snc init [dir]
//!   snc check [file_or_dir] [--no-cache]
//!   snc verify <file> [--strict] [--emit-mir <out.snmir>] [--emit-assumptions <out.json>]
//!   snc build [file] [--target wasm|rust-ffi|native|native-dll|elf64] [-o <out>] [--strict] [--tcb] [--selfhost] [--no-cache]
//!   snc run [file] [--strict] [--selfhost]
//!   snc test [path] [--strict]
//!   snc bootstrap [--keep-stages]
//!   snc lsp
//!   snc pkg <list|add <name> <path>>
//!   snc clean
//!   snc hash <file>

mod loader;
mod lsp;
mod manifest;
mod project;

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

use loader::load_with_deps;
use manifest::{add_dependency, load_manifest, write_lockfile};
use project::{
    alloc_secure_temp_path, build_with_selfhost, cmd_bootstrap, cmd_clean, cmd_init, cmd_test,
    write_secure_temp_file,
};
use sn_core::recheck_mir_text;
use sn_mir::{escape_json, serialize_mir, sha256_hex};
use sn_native::{emit_elf64_exe, emit_pe64_dll, emit_pe64_exe};
use sn_syntax::parse_source;
use sn_typeck::{
    check_and_lower, compute_program_interface_sha256, plan_incremental_check, ModuleInput,
    OpaqueIncrementalCache,
};
use sn_verify::{verify_module, verify_module_with_options};
use sn_wasm::{
    emit_rust_ffi_stub, emit_svelte_ts_client, emit_tauri_capabilities_json,
    emit_tauri_rust_bridge_with_hash, emit_wasm_module,
};

fn module_name_of(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("module")
        .to_string()
}

fn collect_sn_files(target: &Path, out: &mut Vec<PathBuf>) {
    if target.is_file() {
        if target.extension().and_then(|e| e.to_str()) == Some("sn") {
            out.push(target.to_path_buf());
        }
        return;
    }
    let Ok(entries) = fs::read_dir(target) else {
        return;
    };
    for ent in entries.flatten() {
        let p = ent.path();
        if p.is_dir() {
            collect_sn_files(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("sn") {
            out.push(p);
        }
    }
}

fn print_help() {
    eprintln!(
        "Synapse Lang Reference TCB & Legacy Seed CLI (snc-ref v7.0.0 — Zero-Dep Rust)\n\
         사용법:\n\
         \tsnc init [dir]\n\
         \tsnc check [path] [--no-cache]\n\
         \tsnc verify <file.sn> [--strict] [--forbid-unsafe] [--emit-mir|--emit-snmir <out.snmir>] [--emit-assumptions <out.json>]\n\
         \tsnc build [file.sn] [--target wasm|rust-ffi|native|native-dll|elf64] [-o <out>] [--emit-map <out.json>] [--strict] [--tcb] [--selfhost] [--no-cache]\n\
         \tsnc bindgen <file.sn> --tauri [--dll <name.dll>] [-o <out_dir>] [--strict]\n\
         \tsnc run [file.sn] [--strict] [--selfhost]\n\
         \tsnc test [path] [--strict]\n\
         \tsnc lsp\n\
         \tsnc pkg <list|add <name> <path>>\n\
         \tsnc bootstrap [--keep-stages]\n\
         \tsnc clean\n\
         \tsnc hash <file.sn>"
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        print_help();
        return ExitCode::from(2);
    };

    match cmd {
        "-h" | "--help" => {
            print_help();
            ExitCode::SUCCESS
        }
        "init" => cmd_init(&args[1..]),
        "hash" => cmd_hash(&args[1..]),
        "check" => cmd_check(&args[1..]),
        "verify" => cmd_verify(&args[1..]),
        "build" => cmd_build(&args[1..]),
        "bindgen" => cmd_bindgen(&args[1..]),
        "run" => cmd_run(&args[1..]),
        "test" => cmd_test(&args[1..]),
        "bootstrap" => cmd_bootstrap(&args[1..]),
        "lsp" => lsp::cmd_lsp(),
        "pkg" => cmd_pkg(&args[1..]),
        "clean" => cmd_clean(),
        other => {
            eprintln!("오류: 알 수 없는 명령 '{other}'입니다.");
            print_help();
            ExitCode::from(2)
        }
    }
}

fn cmd_hash(args: &[String]) -> ExitCode {
    let Some(path_s) = args.first() else {
        eprintln!("오류: 해시를 계산할 .sn 파일 경로를 지정하세요.");
        return ExitCode::from(2);
    };
    let src = match fs::read_to_string(path_s) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("오류: 파일 읽기 실패 ({path_s}): {e}");
            return ExitCode::from(2);
        }
    };
    let prog = match parse_source(&src) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("구문 오류: {e}");
            return ExitCode::from(1);
        }
    };
    let body_sha = sha256_hex(src.as_bytes());
    let iface_sha = compute_program_interface_sha256(&prog);
    println!("body_sha256={body_sha}");
    println!("interface_sha256={iface_sha}");
    ExitCode::SUCCESS
}

fn cmd_check(args: &[String]) -> ExitCode {
    let t0 = Instant::now();
    let no_cache = args.iter().any(|a| a == "--no-cache");
    let Some(target_s) = args.iter().find(|a| !a.starts_with('-')) else {
        eprintln!("오류: 검사할 파일 또는 디렉토리 경로를 지정하세요.");
        return ExitCode::from(2);
    };
    let target = Path::new(target_s);
    let cache_root = if target.is_dir() {
        target
    } else {
        target.parent().unwrap_or_else(|| Path::new("."))
    };

    let mut files = Vec::new();
    collect_sn_files(target, &mut files);
    files.sort();
    if files.is_empty() {
        eprintln!("오류: 검사할 .sn 파일이 없습니다: {target_s}");
        return ExitCode::from(2);
    }

    let mut modules = Vec::new();
    for f in &files {
        let src = match fs::read_to_string(f) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("오류: 파일 읽기 실패 ({}): {e}", f.display());
                return ExitCode::from(2);
            }
        };
        let prog = match parse_source(&src) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[PARSE][{}] {e}", f.display());
                return ExitCode::from(1);
            }
        };
        modules.push(ModuleInput {
            name: module_name_of(f),
            source: src,
            program: prog,
        });
    }

    let mut cache = if no_cache {
        OpaqueIncrementalCache::default()
    } else {
        OpaqueIncrementalCache::load(cache_root)
    };
    let plan = plan_incremental_check(&modules, &cache);
    let mut err_count = 0usize;

    for m in &modules {
        if !no_cache && !plan.recheck.contains(&m.name) {
            continue;
        }
        match check_and_lower(&m.name, &m.source, &m.program) {
            Ok(_) => {
                if !no_cache {
                    cache.update_from(m, true);
                }
            }
            Err(errs) => {
                if !no_cache {
                    cache.update_from(m, false);
                }
                err_count += errs.len();
                for e in errs {
                    eprintln!("[{}] {e}", m.name);
                }
            }
        }
    }

    if !no_cache {
        let _ = cache.save(cache_root);
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    if err_count > 0 {
        eprintln!(
            "[snc check] 실패 | 파일 {}개 | 오류 {}건 | {:.2}ms",
            modules.len(),
            err_count,
            ms
        );
        ExitCode::from(1)
    } else {
        println!(
            "[snc check] 통과 | 파일 {}개 (캐시 적중 {}개 · Opaque 격리 {}개) | 오류 0건 | {:.2}ms",
            modules.len(),
            plan.cached_hits.len(),
            plan.opaque_contained.len(),
            ms
        );
        ExitCode::SUCCESS
    }
}

fn cmd_verify(args: &[String]) -> ExitCode {
    let mut file_s: Option<String> = None;
    let mut strict = false;
    let mut forbid_unsafe = false;
    let mut emit_mir: Option<String> = None;
    let mut emit_assumptions: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--strict" => strict = true,
            "--forbid-unsafe" => forbid_unsafe = true,
            "--emit-mir" | "--emit-snmir" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("오류: --emit-mir 뒤에 출력 경로가 필요합니다.");
                    return ExitCode::from(2);
                }
                emit_mir = Some(args[i].clone());
            }
            "--emit-assumptions" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("오류: --emit-assumptions 뒤에 출력 경로가 필요합니다.");
                    return ExitCode::from(2);
                }
                emit_assumptions = Some(args[i].clone());
            }
            p if !p.starts_with('-') && file_s.is_none() => file_s = Some(p.to_string()),
            other => {
                eprintln!("오류: 알 수 없는 인자 '{other}'입니다.");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    let Some(path_s) = file_s else {
        eprintln!("오류: 검증할 .sn 파일 경로를 지정하세요.");
        return ExitCode::from(2);
    };
    let path = Path::new(&path_s);
    let loaded = match load_with_deps(path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let mod_name = loaded.module_name.clone();
    let module = match check_and_lower(&mod_name, &loaded.combined_source, &loaded.program) {
        Ok(m) => m,
        Err(errs) => {
            for e in errs {
                eprintln!("{e}");
            }
            return ExitCode::from(1);
        }
    };

    let (mir_text, mod_sha) = serialize_mir(&module);
    if let Some(mir_out) = emit_mir {
        if let Err(e) = fs::write(&mir_out, &mir_text) {
            eprintln!("오류: SN-MIR 출력 실패 ({mir_out}): {e}");
            return ExitCode::from(2);
        }
    }

    let verdict = verify_module_with_options(&module, strict, strict || forbid_unsafe);
    let status = if verdict.ok { "PASSED" } else { "REFUSED" };

    if let Some(asm_out) = emit_assumptions {
        let mut items = Vec::new();
        for a in &verdict.assumptions {
            items.push(format!(
                "    {{\"kind\":\"{}\",\"subject\":\"{}\",\"detail\":\"{}\"}}",
                escape_json(a.kind.as_str()),
                escape_json(&a.subject),
                escape_json(&a.detail)
            ));
        }
        let arr = if items.is_empty() {
            "[]".to_string()
        } else {
            format!("[\n{}\n  ]", items.join(",\n"))
        };
        let json = format!(
            "{{\n  \"formatVersion\": 1,\n  \"module\": \"{}\",\n  \"strict\": {},\n  \"status\": \"{}\",\n  \"moduleSha256\": \"{}\",\n  \"assumptionCount\": {},\n  \"assumptions\": {}\n}}\n",
            escape_json(&mod_name),
            strict,
            status,
            escape_json(&mod_sha),
            verdict.assumptions.len(),
            arr
        );
        if let Err(e) = fs::write(&asm_out, json) {
            eprintln!("오류: 가정 목록 JSON 출력 실패 ({asm_out}): {e}");
            return ExitCode::from(2);
        }
    }

    for iss in &verdict.issues {
        eprintln!("[{}][{}] {}", iss.severity, iss.fn_name, iss.message);
    }

    if verdict.ok {
        println!(
            "[snc verify] PASSED | module={mod_name} | proved={} | assumptions={} | interface_sha={}",
            verdict.proved_clauses,
            verdict.assumptions.len(),
            &module.interface_sha256[..12]
        );
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "[snc verify] REFUSED | module={mod_name} | refuted={} | unknown={}",
            verdict.refuted_clauses, verdict.unknown_clauses
        );
        ExitCode::from(1)
    }
}

fn build_artifact_cache_path(cache_root: &Path) -> PathBuf {
    cache_root.join(".synapse-cache").join("build_artifacts.v1")
}

fn load_artifact_entries(cache_root: &Path) -> BTreeMap<String, (String, u64)> {
    let mut map = BTreeMap::new();
    let Ok(text) = fs::read_to_string(build_artifact_cache_path(cache_root)) else {
        return map;
    };
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if let Some((fp, sz_s)) = v.split_once(':') {
                if let Ok(sz) = sz_s.parse::<u64>() {
                    map.insert(k.to_string(), (fp.to_string(), sz));
                }
            }
        }
    }
    map
}

fn save_artifact_entry(cache_root: &Path, key: &str, body_fp: &str, size: u64) {
    let mut map = load_artifact_entries(cache_root);
    map.insert(key.to_string(), (body_fp.to_string(), size));
    let p = build_artifact_cache_path(cache_root);
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut out = String::new();
    for (k, (fp, sz)) in map {
        out.push_str(&format!("{k}={fp}:{sz}\n"));
    }
    let _ = fs::write(p, out);
}

fn compute_build_body_fingerprint(inputs: &[ModuleInput]) -> String {
    let mut buf = String::new();
    for m in inputs {
        buf.push_str(&m.name);
        buf.push(':');
        buf.push_str(&sha256_hex(m.source.as_bytes()));
        buf.push('\n');
    }
    sha256_hex(buf.as_bytes())
}

fn cmd_pkg(args: &[String]) -> ExitCode {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let sub = args.first().map(String::as_str).unwrap_or("list");
    match sub {
        "list" => match load_manifest(&cwd) {
            Ok(Some(mf)) => {
                println!("[snc pkg] 패키지={} v{}", mf.name, mf.version);
                println!("  - std: {}", if mf.use_std { "enabled" } else { "disabled" });
                for (name, p) in &mf.dependencies {
                    println!("  - {name} = \"{p}\"");
                }
                if mf.dependencies.is_empty() {
                    println!("  (등록된 외부/로컬 패키지 의존성 없음)");
                }
                ExitCode::SUCCESS
            }
            Ok(None) => {
                println!("[snc pkg] 현재 디렉토리에 synapse.toml이 없습니다.");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("오류: {e}");
                ExitCode::from(1)
            }
        },
        "add" => {
            if args.len() < 3 {
                eprintln!("오류: 사용법: snc pkg add <name> <path>");
                return ExitCode::from(2);
            }
            match add_dependency(&cwd, &args[1], &args[2]) {
                Ok(()) => {
                    println!(
                        "[snc pkg] 의존성 추가 완료 | {} = \"{}\"",
                        args[1],
                        args[2].replace('\\', "/")
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("오류: {e}");
                    ExitCode::from(1)
                }
            }
        }
        other => {
            eprintln!("오류: 알 수 없는 pkg 하위 명령 '{other}' (list | add <name> <path>)");
            ExitCode::from(2)
        }
    }
}

fn write_symbol_map_json(
    map_path: &str,
    module: &sn_mir::MirModule,
    target: &str,
    loaded_modules: &[String],
) -> Result<(), String> {
    let mods_json = loaded_modules
        .iter()
        .map(|m| format!("\"{}\"", escape_json(m)))
        .collect::<Vec<_>>()
        .join(",");
    let fns_json = module
        .functions
        .iter()
        .map(|f| {
            let effs = f
                .effects
                .iter()
                .map(|e| format!("\"{}\"", escape_json(e.as_str())))
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "    {{\"name\":\"{}\",\"pub\":{},\"arity\":{},\"effects\":[{}]}}",
                escape_json(&f.name),
                f.is_pub,
                f.params.len(),
                effs
            )
        })
        .collect::<Vec<_>>()
        .join(",\n");
    let json = format!(
        "{{\n  \"formatVersion\": 1,\n  \"module\": \"{}\",\n  \"target\": \"{}\",\n  \"interfaceSha256\": \"{}\",\n  \"moduleSha256\": \"{}\",\n  \"loadedModules\": [{}],\n  \"functions\": [\n{}\n  ]\n}}\n",
        escape_json(&module.name),
        escape_json(target),
        escape_json(&module.interface_sha256),
        escape_json(&module.module_sha256),
        mods_json,
        fns_json
    );
    fs::write(map_path, json).map_err(|e| format!("심볼 맵 JSON 출력 실패 ({map_path}): {e}"))
}

fn cmd_build(args: &[String]) -> ExitCode {
    let mut file_s: Option<String> = None;
    let mut target: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut emit_map: Option<String> = None;
    let mut strict = false;
    let mut tcb = false;
    let mut selfhost_flag = false;
    let mut no_cache = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--target" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("오류: --target 뒤에 wasm|rust-ffi|native|native-dll|elf64를 지정하세요.");
                    return ExitCode::from(2);
                }
                target = Some(args[i].clone());
            }
            "-o" | "--out" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("오류: -o 뒤에 출력 파일 경로를 지정하세요.");
                    return ExitCode::from(2);
                }
                out_path = Some(args[i].clone());
            }
            "--emit-map" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("오류: --emit-map 뒤에 출력 JSON 경로를 지정하세요.");
                    return ExitCode::from(2);
                }
                emit_map = Some(args[i].clone());
            }
            "--strict" => strict = true,
            "--tcb" => tcb = true,
            "--selfhost" => selfhost_flag = true,
            "--no-cache" => no_cache = true,
            p if !p.starts_with('-') && file_s.is_none() => file_s = Some(p.to_string()),
            other => {
                eprintln!("오류: 알 수 없는 인자 '{other}'입니다.");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mf = match load_manifest(&cwd) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("오류: {e}");
            return ExitCode::from(2);
        }
    };
    if let Some(ref m) = mf {
        if m.strict {
            strict = true;
        }
    }

    let path_s = match file_s.or_else(|| mf.as_ref().map(|m| m.entry.clone())) {
        Some(s) => s,
        None => {
            print_help();
            return ExitCode::from(2);
        }
    };
    let tgt = target
        .or_else(|| mf.as_ref().map(|m| m.target.clone()))
        .unwrap_or_else(|| "native".to_string());
    let out_s = out_path.unwrap_or_else(|| {
        let out_dir = mf
            .as_ref()
            .map(|m| m.out_dir.clone())
            .unwrap_or_else(|| "out".to_string());
        let name = mf
            .as_ref()
            .map(|m| m.name.clone())
            .unwrap_or_else(|| module_name_of(Path::new(&path_s)));
        let ext = match tgt.as_str() {
            "native" => ".exe",
            "native-dll" => ".dll",
            "wasm" => ".wasm",
            "rust-ffi" => ".rs",
            _ => "",
        };
        Path::new(&out_dir)
            .join(format!("{name}{ext}"))
            .display()
            .to_string()
    });
    let use_selfhost = selfhost_flag || (tgt == "native" && mf.as_ref().map(|m| m.selfhost).unwrap_or(false));

    let path = Path::new(&path_s);
    if let Some(parent) = Path::new(&out_s).parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }

    let loaded = match load_with_deps(path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let cache_root = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(&cwd);
    let mut cache = if no_cache {
        OpaqueIncrementalCache::default()
    } else {
        OpaqueIncrementalCache::load(cache_root)
    };
    let plan = plan_incremental_check(&loaded.module_inputs, &cache);
    let art_key = sha256_hex(format!("{out_s}|{tgt}|{strict}|{tcb}|{use_selfhost}").as_bytes());
    let body_fp = compute_build_body_fingerprint(&loaded.module_inputs);
    if !no_cache && emit_map.is_none() && plan.recheck.is_empty() {
        if let Ok(meta) = fs::metadata(&out_s) {
            if let Some((saved_fp, saved_sz)) = load_artifact_entries(cache_root).get(&art_key) {
                if saved_fp == &body_fp && *saved_sz == meta.len() {
                    println!(
                        "[snc build][cache] 변경 없음 — 캐시 적중 | {} ({} bytes) | modules={} (적중 {} · Opaque 격리 {})",
                        out_s,
                        meta.len(),
                        loaded.module_inputs.len(),
                        plan.cached_hits.len(),
                        plan.opaque_contained.len()
                    );
                    return ExitCode::SUCCESS;
                }
            }
        }
    }
    let cache_summary = format!(
        "cache(적중 {} · Opaque 격리 {} · 재검사 {})",
        plan.cached_hits.len(),
        plan.opaque_contained.len(),
        plan.recheck.len()
    );
    let module = match check_and_lower(&loaded.module_name, &loaded.combined_source, &loaded.program) {
        Ok(m) => m,
        Err(errs) => {
            for e in errs {
                eprintln!("{e}");
            }
            return ExitCode::from(1);
        }
    };

    // Fail-Closed: 계약 검증 통과 전에는 산출물을 생성하지 않는다.
    if strict || tcb {
        let (mir_text, _) = serialize_mir(&module);
        match recheck_mir_text(&mir_text, strict) {
            Ok(cv) if cv.ok => {}
            Ok(cv) => {
                for iss in &cv.issues {
                    eprintln!("[{}][{}] {}", iss.severity, iss.fn_name, iss.message);
                }
                eprintln!("[snc build][sn-core TCB] 계약 재검증 실패로 빌드를 중단합니다.");
                return ExitCode::from(1);
            }
            Err(e) => {
                eprintln!("[snc build][sn-core TCB] SN-MIR 오류: {e}");
                return ExitCode::from(2);
            }
        }
    } else {
        let verdict = verify_module(&module, false);
        if !verdict.ok {
            for iss in &verdict.issues {
                eprintln!("[{}][{}] {}", iss.severity, iss.fn_name, iss.message);
            }
            eprintln!("[snc build] 계약 검증 실패로 빌드를 중단합니다.");
            return ExitCode::from(1);
        }
    }

    if use_selfhost && tgt == "native" {
        if let Err(e) = build_with_selfhost(path, Path::new(&out_s)) {
            eprintln!("[snc build][selfhost] 오류: {e}");
            return ExitCode::from(1);
        }
        if let Some(ref map_path) = emit_map {
            if let Err(e) = write_symbol_map_json(map_path, &module, &tgt, &loaded.loaded_modules) {
                eprintln!("오류: {e}");
                return ExitCode::from(2);
            }
        }
        let sz = fs::metadata(&out_s).map(|m| m.len()).unwrap_or(0);
        if !no_cache {
            for m in &loaded.module_inputs {
                if plan.recheck.contains(&m.name) {
                    cache.update_from(m, true);
                }
            }
            let _ = cache.save(cache_root);
            save_artifact_entry(cache_root, &art_key, &body_fp, sz);
        }
        let _ = write_lockfile(&cwd, mf.as_ref(), &module, &loaded.loaded_modules, "selfhost");
        println!(
            "[snc build][selfhost] 순수 .sn 컴파일 완료 | {} ({} bytes) | modules=[{}] | {}",
            out_s,
            sz,
            loaded.loaded_modules.join(", "),
            cache_summary
        );
        return ExitCode::SUCCESS;
    }

    let rc = match tgt.as_str() {
        "wasm" => match emit_wasm_module(&module) {
            Ok((bytes, exports)) => {
                if let Err(e) = fs::write(&out_s, &bytes) {
                    eprintln!("오류: WASM 출력 실패 ({out_s}): {e}");
                    return ExitCode::from(2);
                }
                println!(
                    "[snc build] WASM 완료 | {} ({} bytes) | exports=[{}]",
                    out_s,
                    bytes.len(),
                    exports.join(", ")
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("[snc build] WASM 오류: {e}");
                ExitCode::from(1)
            }
        },
        "rust-ffi" => {
            let stub = emit_rust_ffi_stub(&module);
            if let Err(e) = fs::write(&out_s, stub) {
                eprintln!("오류: Rust FFI 스텁 출력 실패 ({out_s}): {e}");
                return ExitCode::from(2);
            }
            println!("[snc build] Rust FFI 스텁 완료 | {out_s}");
            ExitCode::SUCCESS
        }
        "native" => match emit_pe64_exe(&module) {
            Ok(art) => {
                if let Err(e) = fs::write(&out_s, &art.bytes) {
                    eprintln!("오류: 네이티브 EXE 출력 실패 ({out_s}): {e}");
                    return ExitCode::from(2);
                }
                println!(
                    "[snc build] Native PE32+ EXE 완료 | {} ({} bytes) | modules=[{}]",
                    out_s,
                    art.bytes.len(),
                    loaded.loaded_modules.join(", ")
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("[snc build] Native EXE 오류: {e}");
                ExitCode::from(1)
            }
        },
        "native-dll" => match emit_pe64_dll(&module) {
            Ok(art) => {
                if let Err(e) = fs::write(&out_s, &art.bytes) {
                    eprintln!("오류: 네이티브 DLL 출력 실패 ({out_s}): {e}");
                    return ExitCode::from(2);
                }
                println!(
                    "[snc build] Native PE32+ DLL 완료 | {} ({} bytes) | exports=[{}]",
                    out_s,
                    art.bytes.len(),
                    art.exports.join(", ")
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("[snc build] Native DLL 오류: {e}");
                ExitCode::from(1)
            }
        },
        "elf64" => match emit_elf64_exe(&module) {
            Ok(art) => {
                if let Err(e) = fs::write(&out_s, &art.bytes) {
                    eprintln!("오류: Linux ELF64 출력 실패 ({out_s}): {e}");
                    return ExitCode::from(2);
                }
                println!(
                    "[snc build] Linux ELF64 완료 | {} ({} bytes) | modules=[{}]",
                    out_s,
                    art.bytes.len(),
                    loaded.loaded_modules.join(", ")
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("[snc build] ELF64 오류: {e}");
                ExitCode::from(1)
            }
        },
        other => {
            eprintln!("오류: 지원하지 않는 타깃 '{other}' (wasm | rust-ffi | native | native-dll | elf64)");
            ExitCode::from(2)
        }
    };
    if rc == ExitCode::SUCCESS {
        if let Some(ref map_path) = emit_map {
            if let Err(e) = write_symbol_map_json(map_path, &module, &tgt, &loaded.loaded_modules) {
                eprintln!("오류: {e}");
                return ExitCode::from(2);
            }
        }
        if !no_cache {
            for m in &loaded.module_inputs {
                if plan.recheck.contains(&m.name) {
                    cache.update_from(m, true);
                }
            }
            let _ = cache.save(cache_root);
            let sz = fs::metadata(&out_s).map(|m| m.len()).unwrap_or(0);
            save_artifact_entry(cache_root, &art_key, &body_fp, sz);
            println!("[snc build][cache] 갱신 | {cache_summary}");
        }
        if mf.is_some() {
            let _ = write_lockfile(&cwd, mf.as_ref(), &module, &loaded.loaded_modules, "snc-native");
        }
    }
    rc
}

fn cmd_bindgen(args: &[String]) -> ExitCode {
    let mut file_s: Option<String> = None;
    let mut out_dir_s = "out/tauri".to_string();
    let mut dll_override: Option<String> = None;
    let mut tauri_mode = false;
    let mut strict = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--tauri" => tauri_mode = true,
            "--strict" => strict = true,
            "--dll" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("오류: --dll 뒤에 DLL 파일명이 필요합니다.");
                    return ExitCode::from(2);
                }
                dll_override = Some(args[i].clone());
            }
            "-o" | "--out-dir" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("오류: -o 뒤에 출력 디렉토리 경로가 필요합니다.");
                    return ExitCode::from(2);
                }
                out_dir_s = args[i].clone();
            }
            p if !p.starts_with('-') && file_s.is_none() => file_s = Some(p.to_string()),
            other => {
                eprintln!("오류: 알 수 없는 인자 '{other}'입니다.");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    if !tauri_mode {
        eprintln!("오류: 현재 --tauri 모드를 지정해야 합니다 (예: snc bindgen core.sn --tauri).");
        return ExitCode::from(2);
    }
    let Some(path_s) = file_s else {
        eprintln!("오류: 바인딩을 생성할 .sn 파일 경로를 지정하세요.");
        return ExitCode::from(2);
    };

    let path = Path::new(&path_s);
    let loaded = match load_with_deps(path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let module = match check_and_lower(&loaded.module_name, &loaded.combined_source, &loaded.program) {
        Ok(m) => m,
        Err(errs) => {
            for e in errs {
                eprintln!("{e}");
            }
            return ExitCode::from(1);
        }
    };

    // Fail-Closed: TCB 독립 재검증 통과 시에만 DLL과 브릿지 파일을 생성한다.
    let (mir_text, _) = serialize_mir(&module);
    match recheck_mir_text(&mir_text, strict) {
        Ok(cv) if cv.ok => {}
        Ok(cv) => {
            for iss in &cv.issues {
                eprintln!("[{}][{}] {}", iss.severity, iss.fn_name, iss.message);
            }
            eprintln!("[snc bindgen][sn-core TCB] 계약 재검증 실패로 생성을 중단합니다.");
            return ExitCode::from(1);
        }
        Err(e) => {
            eprintln!("[snc bindgen][sn-core TCB] SN-MIR 오류: {e}");
            return ExitCode::from(2);
        }
    }

    let out_dir = Path::new(&out_dir_s);
    if let Err(e) = fs::create_dir_all(out_dir) {
        eprintln!("오류: 출력 디렉토리 생성 실패 ({}): {e}", out_dir.display());
        return ExitCode::from(2);
    }

    let dll_name = dll_override.unwrap_or_else(|| format!("{}.dll", loaded.module_name));
    if dll_name.is_empty()
        || dll_name.contains(['/', '\\', ':', '\0'])
        || dll_name.contains("..")
        || !dll_name.ends_with(".dll")
    {
        eprintln!(
            "오류: 유효하지 않은 DLL 파일명입니다(경로 구분자/'..' 금지, .dll 확장자 필수): '{dll_name}'"
        );
        return ExitCode::from(2);
    }
    let dll_art = match emit_pe64_dll(&module) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[snc bindgen] Native DLL 생성 오류: {e}");
            return ExitCode::from(1);
        }
    };
    let dll_sha256 = sha256_hex(&dll_art.bytes);
    let rust_bridge = emit_tauri_rust_bridge_with_hash(&module, &dll_name, &dll_sha256);
    let ts_client = emit_svelte_ts_client(&module);
    let caps_json = emit_tauri_capabilities_json(&module);

    let dll_path = out_dir.join(&dll_name);
    let rs_path = out_dir.join("sn_bridge.rs");
    let ts_path = out_dir.join("sn_ipc.ts");
    let cap_path = out_dir.join("sn-capabilities.json");

    if let Err(e) = fs::write(&dll_path, &dll_art.bytes)
        .and_then(|_| fs::write(&rs_path, &rust_bridge))
        .and_then(|_| fs::write(&ts_path, &ts_client))
        .and_then(|_| fs::write(&cap_path, &caps_json))
    {
        eprintln!("오류: Tauri 브릿지 산출물 기록 실패: {e}");
        return ExitCode::from(2);
    }

    println!(
        "[snc bindgen][tauri] 생성 완료 | {} ({} bytes) + sn_bridge.rs + sn_ipc.ts + sn-capabilities.json | exports=[{}]",
        dll_path.display(),
        dll_art.bytes.len(),
        dll_art.exports.join(", ")
    );
    ExitCode::SUCCESS
}

fn cmd_run(args: &[String]) -> ExitCode {
    let mut strict = args.iter().any(|a| a == "--strict");
    let selfhost_flag = args.iter().any(|a| a == "--selfhost");
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mf = load_manifest(&cwd).ok().flatten();
    if let Some(ref m) = mf {
        if m.strict {
            strict = true;
        }
    }
    let Some(path_s) = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .cloned()
        .or_else(|| mf.as_ref().map(|m| m.entry.clone()))
    else {
        eprintln!("오류: 실행할 .sn 파일 경로를 지정하세요.");
        return ExitCode::from(2);
    };

    let path = Path::new(&path_s);
    let loaded = match load_with_deps(path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let module = match check_and_lower(&loaded.module_name, &loaded.combined_source, &loaded.program) {
        Ok(m) => m,
        Err(errs) => {
            for e in errs {
                eprintln!("{e}");
            }
            return ExitCode::from(1);
        }
    };

    // 실행 전 반드시 `sn-core` TCB 독립 재검증을 통과해야 한다.
    let (mir_text, _) = serialize_mir(&module);
    match recheck_mir_text(&mir_text, strict) {
        Ok(cv) if cv.ok => {}
        Ok(cv) => {
            for iss in &cv.issues {
                eprintln!("[{}][{}] {}", iss.severity, iss.fn_name, iss.message);
            }
            eprintln!("[snc run][sn-core TCB] 계약 재검증 실패로 실행을 중단합니다.");
            return ExitCode::from(1);
        }
        Err(e) => {
            eprintln!("[snc run][sn-core TCB] SN-MIR 오류: {e}");
            return ExitCode::from(2);
        }
    }

    let tmp_ext = if cfg!(windows) { ".exe" } else { "" };
    let tmp_path = if selfhost_flag {
        let p = alloc_secure_temp_path(&format!("snc_run_{}", loaded.module_name), tmp_ext);
        if let Err(e) = build_with_selfhost(path, &p) {
            eprintln!("[snc run][selfhost] {e}");
            return ExitCode::from(1);
        }
        p
    } else {
        #[cfg(windows)]
        let art_res = emit_pe64_exe(&module);
        #[cfg(not(windows))]
        let art_res = emit_elf64_exe(&module);
        let art = match art_res {
            Ok(a) => a,
            Err(e) => {
                eprintln!("[snc run] 네이티브 빌드 오류: {e}");
                return ExitCode::from(1);
            }
        };
        match write_secure_temp_file(&format!("snc_run_{}", loaded.module_name), tmp_ext, &art.bytes) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("오류: {e}");
                return ExitCode::from(2);
            }
        }
    };

    let status = Command::new(&tmp_path).status();
    let _ = fs::remove_file(&tmp_path);

    match status {
        Ok(st) => ExitCode::from(st.code().unwrap_or(1) as u8),
        Err(e) => {
            eprintln!("오류: 네이티브 바이너리 실행 실패: {e}");
            ExitCode::from(1)
        }
    }
}
