//! `sn-core` 독립 검증 커널 CLI 바이너리
//! 사용법: sn-core <file.snmir> [--strict] [--emit-assumptions <path>]

use std::env;
use std::fs;
use std::process::ExitCode;

use sn_core::recheck_mir_text_with_options;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        eprintln!("사용법: sn-core <file.snmir> [--strict] [--forbid-unsafe] [--emit-assumptions <out.json>]");
        return ExitCode::from(2);
    }

    let mut mir_path: Option<String> = None;
    let mut strict = false;
    let mut forbid_unsafe = false;
    let mut emit_assumptions: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--strict" => strict = true,
            "--forbid-unsafe" => forbid_unsafe = true,
            "--emit-assumptions" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("오류: --emit-assumptions 뒤에 출력 경로가 필요합니다.");
                    return ExitCode::from(2);
                }
                emit_assumptions = Some(args[i].clone());
            }
            p if !p.starts_with('-') && mir_path.is_none() => mir_path = Some(p.to_string()),
            other => {
                eprintln!("오류: 알 수 없는 인자 '{other}'입니다.");
                return ExitCode::from(2);
            }
        }
        i += 1;
    }

    let Some(path) = mir_path else {
        eprintln!("오류: 검증할 .snmir 파일 경로를 지정하세요.");
        return ExitCode::from(2);
    };

    let mir_text = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("오류: SN-MIR 파일 읽기 실패 ({path}): {e}");
            return ExitCode::from(2);
        }
    };

    match recheck_mir_text_with_options(&mir_text, strict, strict || forbid_unsafe) {
        Ok(verdict) => {
            if let Some(out_path) = emit_assumptions {
                if let Err(e) = fs::write(&out_path, &verdict.assumptions_json) {
                    eprintln!("오류: 가정 목록 JSON 저장 실패 ({out_path}): {e}");
                    return ExitCode::from(2);
                }
            }
            for issue in &verdict.issues {
                eprintln!("[{}][{}] {}", issue.severity, issue.fn_name, issue.message);
            }
            if verdict.ok {
                println!(
                    "sn-core: PASSED | module={} | proved={} | assumptions={} | digest={}",
                    verdict.module_name,
                    verdict.proved_clauses,
                    verdict.assumptions.len(),
                    verdict.verdict_sha256
                );
                ExitCode::SUCCESS
            } else {
                eprintln!(
                    "sn-core: REFUSED | module={} | refuted={} | unknown={} | digest={}",
                    verdict.module_name,
                    verdict.refuted_clauses,
                    verdict.unknown_clauses,
                    verdict.verdict_sha256
                );
                ExitCode::from(1)
            }
        }
        Err(err) => {
            eprintln!("sn-core: INVALID_MIR | {err}");
            ExitCode::from(2)
        }
    }
}
