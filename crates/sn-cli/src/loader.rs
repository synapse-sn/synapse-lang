//! 멀티모듈 `use` 재귀 로더 (`std/` 표준 라이브러리 및 로컬 상대 모듈 병합)

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use sn_syntax::{parse_source, Program};
use sn_typeck::ModuleInput;

use crate::manifest::load_manifest;

pub struct LoadedProgram {
    pub module_name: String,
    pub combined_source: String,
    pub program: Program,
    pub loaded_modules: Vec<String>,
    pub module_inputs: Vec<ModuleInput>,
}

fn find_std_dir(entry_path: &Path) -> Option<PathBuf> {
    if let Ok(abs) = fs::canonicalize(entry_path) {
        for anc in abs.ancestors() {
            let cand = anc.join("std");
            if cand.is_dir() {
                return Some(cand);
            }
        }
    }
    if let Ok(exe) = env::current_exe() {
        for anc in exe.ancestors() {
            let cand = anc.join("std");
            if cand.is_dir() {
                return Some(cand);
            }
        }
    }
    if let Ok(cwd) = env::current_dir() {
        let cand = cwd.join("std");
        if cand.is_dir() {
            return Some(cand);
        }
    }
    None
}

fn find_manifest_deps(entry_path: &Path) -> (Option<PathBuf>, Vec<(String, String)>) {
    if let Ok(abs) = fs::canonicalize(entry_path) {
        for anc in abs.ancestors() {
            if anc.join("synapse.toml").is_file() {
                if let Ok(Some(mf)) = load_manifest(anc) {
                    return (Some(anc.to_path_buf()), mf.dependencies);
                }
            }
        }
    }
    if let Ok(cwd) = env::current_dir() {
        if cwd.join("synapse.toml").is_file() {
            if let Ok(Some(mf)) = load_manifest(&cwd) {
                return (Some(cwd), mf.dependencies);
            }
        }
    }
    (None, Vec::new())
}

fn resolve_use_path(
    use_name: &str,
    base_dir: &Path,
    std_dir: Option<&Path>,
    manifest_dir: Option<&Path>,
    deps: &[(String, String)],
) -> Option<PathBuf> {
    let norm = use_name
        .trim()
        .trim_start_matches("./")
        .trim_start_matches(".\\")
        .replace("::", ".")
        .replace(['/', '\\'], ".");
    let segs: Vec<&str> = norm.split('.').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        return None;
    }

    if segs[0] == "std" && segs.len() >= 2 {
        let sdir = std_dir?;
        let mut p = sdir.to_path_buf();
        for s in &segs[1..] {
            p.push(s);
        }
        p.set_extension("sn");
        return if p.is_file() { Some(p) } else { None };
    }

    // `synapse.toml` [dependencies] 로컬 패키지 우선 탐색
    if let Some((_, dep_rel)) = deps.iter().find(|(k, _)| k == segs[0]) {
        let raw_dep = Path::new(dep_rel);
        let dep_base = if raw_dep.is_absolute() {
            raw_dep.to_path_buf()
        } else if let Some(mdir) = manifest_dir {
            mdir.join(raw_dep)
        } else {
            base_dir.join(raw_dep)
        };
        if segs.len() == 1 {
            let candidates = [
                dep_base.with_extension("sn"),
                dep_base.join("lib.sn"),
                dep_base.join("mod.sn"),
            ];
            for c in candidates {
                if c.is_file() {
                    return Some(c);
                }
            }
        } else {
            let mut p = dep_base;
            for s in &segs[1..] {
                p.push(s);
            }
            p.set_extension("sn");
            if p.is_file() {
                return Some(p);
            }
        }
    }

    // 로컬 디렉토리 우선 탐색 후 std/ 폴백
    let mut local = base_dir.to_path_buf();
    for s in &segs {
        local.push(s);
    }
    local.set_extension("sn");
    if local.is_file() {
        return Some(local);
    }

    if let Some(sdir) = std_dir {
        let mut fallback = sdir.to_path_buf();
        for s in &segs {
            fallback.push(s);
        }
        fallback.set_extension("sn");
        if fallback.is_file() {
            return Some(fallback);
        }
    }
    None
}

fn merge_dependency(dst: &mut Program, dep: Program, is_entry: bool) {
    let mut pol_names: HashSet<String> = dst.policies.iter().map(|p| p.name.clone()).collect();
    for p in dep.policies {
        if pol_names.insert(p.name.clone()) {
            dst.policies.push(p);
        }
    }

    let mut str_names: HashSet<String> = dst.structs.iter().map(|s| s.name.clone()).collect();
    for s in dep.structs {
        if (is_entry || s.is_pub) && str_names.insert(s.name.clone()) {
            dst.structs.push(s);
        }
    }

    let mut fn_names: HashSet<String> = dst.functions.iter().map(|f| f.name.clone()).collect();
    for f in dep.functions {
        if (is_entry || f.is_pub) && fn_names.insert(f.name.clone()) {
            dst.functions.push(f);
        }
    }

    let mut inv_names: HashSet<String> = dst.invariants.iter().map(|i| i.name.clone()).collect();
    for i in dep.invariants {
        if inv_names.insert(i.name.clone()) {
            dst.invariants.push(i);
        }
    }

    let mut wire_names: HashSet<String> = dst.wires.iter().map(|w| w.name.clone()).collect();
    for w in dep.wires {
        if wire_names.insert(w.name.clone()) {
            dst.wires.push(w);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn load_recursive(
    path: &Path,
    std_dir: Option<&Path>,
    manifest_dir: Option<&Path>,
    deps: &[(String, String)],
    is_entry: bool,
    visiting: &mut HashSet<PathBuf>,
    visited: &mut HashSet<PathBuf>,
    merged: &mut Program,
    combined_source: &mut String,
    loaded_modules: &mut Vec<String>,
    module_inputs: &mut Vec<ModuleInput>,
) -> Result<(), String> {
    let canonical = fs::canonicalize(path)
        .map_err(|e| format!("모듈 경로 정규화 실패 ({}): {e}", path.display()))?;
    if visited.contains(&canonical) {
        return Ok(());
    }
    if !visiting.insert(canonical.clone()) {
        return Err(format!("순환 모듈 참조(use)가 감지되었습니다: {}", path.display()));
    }

    let src = fs::read_to_string(&canonical)
        .map_err(|e| format!("모듈 파일 읽기 실패 ({}): {e}", canonical.display()))?;
    let prog = parse_source(&src)
        .map_err(|e| format!("[PARSE][{}] {e}", canonical.display()))?;

    let base_dir = canonical.parent().unwrap_or_else(|| Path::new("."));
    for use_name in &prog.uses {
        let Some(dep_path) = resolve_use_path(use_name, base_dir, std_dir, manifest_dir, deps) else {
            return Err(format!(
                "모듈 '{}'에서 참조한 '{use_name}' 파일을 찾을 수 없습니다.",
                canonical.display()
            ));
        };
        load_recursive(
            &dep_path,
            std_dir,
            manifest_dir,
            deps,
            false,
            visiting,
            visited,
            merged,
            combined_source,
            loaded_modules,
            module_inputs,
        )?;
    }

    let mod_name = canonical
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("mod")
        .to_string();
    module_inputs.push(ModuleInput {
        name: mod_name.clone(),
        source: src.clone(),
        program: prog.clone(),
    });
    if is_entry {
        merged.uses = prog.uses.clone();
    }
    merge_dependency(merged, prog, is_entry);
    combined_source.push_str(&src);
    combined_source.push('\n');
    loaded_modules.push(mod_name);

    visiting.remove(&canonical);
    visited.insert(canonical);
    Ok(())
}

/// 진입 `.sn` 파일과 모든 `use` 의존 모듈(`std/` 및 로컬)을 재귀 로드·병합한다.
pub fn load_with_deps(entry_path: &Path) -> Result<LoadedProgram, String> {
    let std_dir = find_std_dir(entry_path);
    let (manifest_dir, deps) = find_manifest_deps(entry_path);
    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    let mut merged = Program {
        uses: Vec::new(),
        policies: Vec::new(),
        structs: Vec::new(),
        functions: Vec::new(),
        invariants: Vec::new(),
        wires: Vec::new(),
    };
    let mut combined_source = String::new();
    let mut loaded_modules = Vec::new();
    let mut module_inputs = Vec::new();

    load_recursive(
        entry_path,
        std_dir.as_deref(),
        manifest_dir.as_deref(),
        &deps,
        true,
        &mut visiting,
        &mut visited,
        &mut merged,
        &mut combined_source,
        &mut loaded_modules,
        &mut module_inputs,
    )?;

    let module_name = entry_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("module")
        .to_string();

    Ok(LoadedProgram {
        module_name,
        combined_source,
        program: merged,
        loaded_modules,
        module_inputs,
    })
}
