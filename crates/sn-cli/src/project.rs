//! Cargo 대체 Synapse 프로젝트 관리 명령: `init`, `test`, `bootstrap`, `clean`, `--selfhost`

use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// 예측 불가능한 고유 임시 파일을 `create_new(true)`로 안전하게 생성·기록한다 (TOCTOU 방지).
pub fn write_secure_temp_file(prefix: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let pid = std::process::id();
    for _ in 0..16 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let candidate = env::temp_dir().join(format!("{prefix}_{pid}_{nanos:x}_{seq}{ext}"));
        match OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(mut f) => {
                f.write_all(bytes)
                    .map_err(|e| format!("임시 파일 기록 실패 ({}): {e}", candidate.display()))?;
                return Ok(candidate);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("임시 파일 생성 실패 ({}): {e}", candidate.display())),
        }
    }
    Err("고유 임시 파일 생성 재시도 한도를 초과했습니다.".to_string())
}

/// 예측 불가능한 고유 임시 파일 경로만 선점 없이 산출한다(외부 바이너리 출력용).
pub fn alloc_secure_temp_path(prefix: &str, ext: &str) -> PathBuf {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    env::temp_dir().join(format!("{prefix}_{pid}_{nanos:x}_{seq}{ext}"))
}

use sn_core::recheck_mir_text;
use sn_mir::{serialize_mir, sha256_hex};
use sn_native::emit_pe64_exe;
use sn_syntax::parse_source;
use sn_typeck::check_and_lower;

use crate::loader::load_with_deps;

/// `D:\synapse\lang` 루트(`bin/snc_selfhost.exe` 또는 `selfhost/snc_self.sn` 위치)를 자동 탐색한다.
pub fn find_lang_root() -> Option<PathBuf> {
    if let Ok(cwd) = env::current_dir() {
        for anc in cwd.ancestors() {
            if anc.join("selfhost").join("snc_self.sn").is_file() {
                return Some(anc.to_path_buf());
            }
        }
    }
    if let Ok(exe) = env::current_exe() {
        for anc in exe.ancestors() {
            if anc.join("selfhost").join("snc_self.sn").is_file() {
                return Some(anc.to_path_buf());
            }
        }
    }
    None
}

/// 설치된 순수 `.sn` 셀프호스팅 컴파일러 바이너리(`bin/snc_selfhost.exe`)를 찾는다.
pub fn find_selfhost_bin() -> Option<PathBuf> {
    let root = find_lang_root()?;
    let bin = root.join("bin").join("snc_selfhost.exe");
    if bin.is_file() {
        Some(bin)
    } else {
        None
    }
}

/// 순수 `.sn` 셀프호스팅 컴파일러(`bin/snc_selfhost.exe`)로 직접 빌드한다 (Cargo/Rust 0%).
pub fn build_with_selfhost(entry: &Path, out_path: &Path) -> Result<(), String> {
    let selfhost = find_selfhost_bin().ok_or_else(|| {
        "셀프호스팅 컴파일러(bin/snc_selfhost.exe)가 없습니다. 먼저 'snc bootstrap'을 실행하세요."
            .to_string()
    })?;
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("출력 디렉토리 생성 실패 ({}): {e}", parent.display()))?;
        }
    }
    let work_dir = find_lang_root().unwrap_or_else(|| PathBuf::from("."));
    let abs_entry = fs::canonicalize(entry).unwrap_or_else(|_| entry.to_path_buf());
    let abs_out = if out_path.is_absolute() {
        out_path.to_path_buf()
    } else {
        env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(out_path)
    };
    let status = Command::new(&selfhost)
        .current_dir(&work_dir)
        .arg(&abs_entry)
        .arg(&abs_out)
        .status()
        .map_err(|e| format!("셀프호스팅 컴파일러 실행 실패: {e}"))?;
    if !status.success() {
        return Err(format!(
            "셀프호스팅 컴파일 실패 (종료 코드: {:?})",
            status.code()
        ));
    }
    Ok(())
}

/// `snc init [dir]` — Cargo 없는 순수 Synapse 프로젝트 스캐폴딩 생성
pub fn cmd_init(args: &[String]) -> ExitCode {
    let target_dir = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let pkg_name = target_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("synapse-app")
        .to_string();

    if let Err(e) = fs::create_dir_all(target_dir.join("src")) {
        eprintln!("오류: src 디렉토리 생성 실패: {e}");
        return ExitCode::from(2);
    }
    if let Err(e) = fs::create_dir_all(target_dir.join("tests")) {
        eprintln!("오류: tests 디렉토리 생성 실패: {e}");
        return ExitCode::from(2);
    }

    let manifest = format!(
        "[package]\n\
         name = \"{pkg_name}\"\n\
         version = \"0.1.0\"\n\
         entry = \"src/main.sn\"\n\
         target = \"native\"\n\
         strict = true\n\
         \n\
         [build]\n\
         out_dir = \"out\"\n\
         selfhost = false\n\
         \n\
         [dependencies]\n\
         std = true\n"
    );
    let main_sn = "use std.math;\n\n\
                   pub fn main() -> i32\n  effects { io }\n{\n  \
                   print_i64(sum_range(10));\n  \
                   return 0;\n}\n";
    let test_sn = "use std.math;\n\n\
                   pub fn test_sum_range() -> i32 effects { pure } {\n  \
                   if sum_range(10) == 55 { return 0; }\n  return 1;\n}\n";

    let toml_path = target_dir.join("synapse.toml");
    let main_path = target_dir.join("src").join("main.sn");
    let test_path = target_dir.join("tests").join("basic_test.sn");
    if toml_path.exists() {
        eprintln!("오류: 이미 synapse.toml이 존재합니다: {}", toml_path.display());
        return ExitCode::from(1);
    }
    if let Err(e) = fs::write(&toml_path, manifest)
        .and_then(|_| fs::write(&main_path, main_sn))
        .and_then(|_| fs::write(&test_path, test_sn))
    {
        eprintln!("오류: 프로젝트 파일 생성 실패: {e}");
        return ExitCode::from(2);
    }
    println!(
        "[snc init] 생성 완료 | {} (synapse.toml, src/main.sn, tests/basic_test.sn)",
        target_dir.display()
    );
    ExitCode::SUCCESS
}

fn collect_test_files(target: &Path, out: &mut Vec<PathBuf>) {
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
            collect_test_files(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("sn") {
            out.push(p);
        }
    }
}

/// `snc test [path] [--strict]` — `.sn` 테스트 함수(`test_*`)를 TCB 검증 후 네이티브 실행
pub fn cmd_test(args: &[String]) -> ExitCode {
    let t0 = Instant::now();
    let strict = args.iter().any(|a| a == "--strict");
    let target = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("tests"));

    let mut files = Vec::new();
    collect_test_files(&target, &mut files);
    files.sort();
    if files.is_empty() {
        eprintln!("오류: 실행할 .sn 테스트 파일이 없습니다: {}", target.display());
        return ExitCode::from(2);
    }

    let mut total = 0usize;
    let mut passed = 0usize;

    for file in &files {
        let loaded = match load_with_deps(file) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[FAIL][{}] {e}", file.display());
                total += 1;
                continue;
            }
        };
        let test_specs: Vec<(String, Vec<String>)> = loaded
            .program
            .functions
            .iter()
            .filter(|f| f.name.starts_with("test_") && f.params.is_empty())
            .map(|f| {
                let effs = f
                    .effects
                    .clone()
                    .filter(|e| !e.is_empty())
                    .unwrap_or_else(|| vec!["pure".to_string()]);
                (f.name.clone(), effs)
            })
            .collect();

        if test_specs.is_empty() {
            continue;
        }

        for (tname, teffs) in test_specs {
            total += 1;
            let mut synth_src = loaded.combined_source.clone();
            // 기존 main이 있으면 제외하고 각 test_*의 선언 효과에 맞춘 main 래퍼를 합성
            let mut synth_prog = loaded.program.clone();
            synth_prog.functions.retain(|f| f.name != "main");
            let eff_clause = teffs.join(", ");
            let wrapper_src = format!(
                "\npub fn main() -> i32 effects {{ {eff_clause} }} {{ return {tname}(); }}\n"
            );
            synth_src.push_str(&wrapper_src);
            let wrapper_prog = match parse_source(&wrapper_src) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("[FAIL][{tname}] 래퍼 파싱 실패: {e}");
                    continue;
                }
            };
            synth_prog.functions.extend(wrapper_prog.functions);

            let module = match check_and_lower(&loaded.module_name, &synth_src, &synth_prog) {
                Ok(m) => m,
                Err(errs) => {
                    for e in errs {
                        eprintln!("[FAIL][{tname}] {e}");
                    }
                    continue;
                }
            };

            let (mir_text, _) = serialize_mir(&module);
            match recheck_mir_text(&mir_text, strict) {
                Ok(cv) if cv.ok => {}
                Ok(cv) => {
                    for iss in &cv.issues {
                        eprintln!("[FAIL][{tname}][TCB] {}", iss.message);
                    }
                    continue;
                }
                Err(e) => {
                    eprintln!("[FAIL][{tname}][TCB] {e}");
                    continue;
                }
            }

            let art = match emit_pe64_exe(&module) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("[FAIL][{tname}] 네이티브 빌드 실패: {e}");
                    continue;
                }
            };
            let tmp_exe = match write_secure_temp_file(&format!("snc_test_{tname}"), ".exe", &art.bytes) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("[FAIL][{tname}] {e}");
                    continue;
                }
            };
            let status = Command::new(&tmp_exe).status();
            let _ = fs::remove_file(&tmp_exe);

            match status {
                Ok(st) if st.success() => {
                    passed += 1;
                    println!("  [PASS] {tname}");
                }
                Ok(st) => {
                    eprintln!("  [FAIL] {tname} (종료 코드: {:?})", st.code());
                }
                Err(e) => {
                    eprintln!("  [FAIL] {tname} (실행 실패: {e})");
                }
            }
        }
    }

    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    if total == 0 {
        eprintln!("[snc test] 실행된 test_* 함수가 없습니다.");
        return ExitCode::from(2);
    }
    if passed == total {
        println!("[snc test] 통과 {passed}/{total} | {ms:.2}ms");
        ExitCode::SUCCESS
    } else {
        eprintln!("[snc test] 실패 {passed}/{total} | {ms:.2}ms");
        ExitCode::from(1)
    }
}

/// `snc bootstrap [--keep-stages]` — 3-Stage 셀프호스팅 부트스트랩 고정점 검증 및 승격
pub fn cmd_bootstrap(args: &[String]) -> ExitCode {
    let keep_stages = args.iter().any(|a| a == "--keep-stages");
    let Some(root) = find_lang_root() else {
        eprintln!("오류: selfhost/snc_self.sn을 포함한 Synapse Lang 루트를 찾을 수 없습니다.");
        return ExitCode::from(2);
    };
    let self_sn = root.join("selfhost").join("snc_self.sn");
    let bin_dir = root.join("bin");
    if let Err(e) = fs::create_dir_all(&bin_dir) {
        eprintln!("오류: bin 디렉토리 생성 실패: {e}");
        return ExitCode::from(2);
    }

    let st1 = bin_dir.join("snc_stage1.exe");
    let st2 = bin_dir.join("snc_stage2.exe");
    let st3 = bin_dir.join("snc_stage3.exe");
    let installed = bin_dir.join("snc_selfhost.exe");

    // Stage 0 -> Stage 1 (Rust 시드 컴파일러로 순수 .sn 컴파일러 최초 컴파일)
    let t0 = Instant::now();
    let loaded = match load_with_deps(&self_sn) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[bootstrap][Stage 0] 로드 실패: {e}");
            return ExitCode::from(1);
        }
    };
    let module = match check_and_lower(&loaded.module_name, &loaded.combined_source, &loaded.program) {
        Ok(m) => m,
        Err(errs) => {
            for e in errs {
                eprintln!("[bootstrap][Stage 0] {e}");
            }
            return ExitCode::from(1);
        }
    };
    let (mir_text, _) = serialize_mir(&module);
    match recheck_mir_text(&mir_text, true) {
        Ok(cv) if cv.ok => {}
        Ok(cv) => {
            for iss in &cv.issues {
                eprintln!("[bootstrap][Stage 0][TCB] {}", iss.message);
            }
            return ExitCode::from(1);
        }
        Err(e) => {
            eprintln!("[bootstrap][Stage 0][TCB] {e}");
            return ExitCode::from(2);
        }
    }
    let art1 = match emit_pe64_exe(&module) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("[bootstrap][Stage 0] 네이티브 방출 실패: {e}");
            return ExitCode::from(1);
        }
    };
    if let Err(e) = fs::write(&st1, &art1.bytes) {
        eprintln!("[bootstrap][Stage 0] Stage1 쓰기 실패: {e}");
        return ExitCode::from(2);
    }
    let h1 = sha256_hex(&art1.bytes);
    println!(
        "[bootstrap] Stage 1 완료 ({} bytes) | sha256={}...",
        art1.bytes.len(),
        &h1[..16]
    );

    // Stage 1 -> Stage 2 (순수 .sn 컴파일러가 자기 자신을 컴파일 — Rust/Cargo 0%)
    let s1_rc = Command::new(&st1)
        .current_dir(&root)
        .arg(&self_sn)
        .arg(&st2)
        .status();
    match s1_rc {
        Ok(st) if st.success() => {}
        Ok(st) => {
            eprintln!("[bootstrap][Stage 1->2] 실패 (종료 코드: {:?})", st.code());
            return ExitCode::from(1);
        }
        Err(e) => {
            eprintln!("[bootstrap][Stage 1->2] 실행 실패: {e}");
            return ExitCode::from(1);
        }
    }
    let b2 = match fs::read(&st2) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[bootstrap][Stage 2] 읽기 실패: {e}");
            return ExitCode::from(2);
        }
    };
    let h2 = sha256_hex(&b2);
    println!(
        "[bootstrap] Stage 2 완료 ({} bytes) | sha256={}...",
        b2.len(),
        &h2[..16]
    );

    // Stage 2 -> Stage 3 (고정점 검증: Stage 2가 다시 자기 자신을 컴파일)
    let s2_rc = Command::new(&st2)
        .current_dir(&root)
        .arg(&self_sn)
        .arg(&st3)
        .status();
    match s2_rc {
        Ok(st) if st.success() => {}
        Ok(st) => {
            eprintln!("[bootstrap][Stage 2->3] 실패 (종료 코드: {:?})", st.code());
            return ExitCode::from(1);
        }
        Err(e) => {
            eprintln!("[bootstrap][Stage 2->3] 실행 실패: {e}");
            return ExitCode::from(1);
        }
    }
    let b3 = match fs::read(&st3) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("[bootstrap][Stage 3] 읽기 실패: {e}");
            return ExitCode::from(2);
        }
    };
    let h3 = sha256_hex(&b3);
    println!(
        "[bootstrap] Stage 3 완료 ({} bytes) | sha256={}...",
        b3.len(),
        &h3[..16]
    );

    if h2 != h3 {
        eprintln!(
            "[bootstrap] 고정점 검증 실패! Stage2={h2}, Stage3={h3}"
        );
        return ExitCode::from(1);
    }

    if let Err(e) = fs::copy(&st2, &installed) {
        eprintln!("[bootstrap] 승격 설치 실패: {e}");
        return ExitCode::from(2);
    }
    if !keep_stages {
        let _ = fs::remove_file(&st1);
        let _ = fs::remove_file(&st2);
        let _ = fs::remove_file(&st3);
    }

    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!(
        "[bootstrap] 고정점 일치! SHA256(Stage2)==SHA256(Stage3)=={h2}\n\
         [bootstrap] 설치 완료: {} ({} bytes) | 소요 {ms:.1}ms",
        installed.display(),
        b2.len()
    );
    ExitCode::SUCCESS
}

/// `snc clean` — `out/` 및 `.sn-cache/` 산출물 정리 (`bin/snc_selfhost.exe`는 보존)
pub fn cmd_clean() -> ExitCode {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut removed = Vec::new();
    for name in ["out", ".sn-cache"] {
        let p = cwd.join(name);
        if p.exists() && fs::remove_dir_all(&p).is_ok() {
            removed.push(name);
        }
    }
    println!(
        "[snc clean] 정리 완료 | 제거={:?}",
        removed
    );
    ExitCode::SUCCESS
}
