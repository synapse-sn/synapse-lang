//! 0-Dep `synapse.toml` 매니페스트 파서 및 `sn.lock` 결정론적 잠금 파일 생성기

use std::fs;
use std::path::Path;

use sn_mir::MirModule;

#[derive(Debug, Clone)]
pub struct SynapseManifest {
    pub name: String,
    pub version: String,
    pub entry: String,
    pub target: String,
    pub strict: bool,
    pub out_dir: String,
    pub selfhost: bool,
    pub use_std: bool,
    pub dependencies: Vec<(String, String)>,
    pub members: Vec<String>,
}

impl Default for SynapseManifest {
    fn default() -> Self {
        Self {
            name: "synapse-app".to_string(),
            version: "0.1.0".to_string(),
            entry: "src/main.sn".to_string(),
            target: "native".to_string(),
            strict: true,
            out_dir: "out".to_string(),
            selfhost: false,
            use_std: true,
            dependencies: Vec::new(),
            members: Vec::new(),
        }
    }
}

fn unquote(raw: &str) -> String {
    let t = raw.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn parse_bool(raw: &str, default_val: bool) -> bool {
    match raw.trim() {
        "true" => true,
        "false" => false,
        _ => default_val,
    }
}

fn parse_str_array(raw: &str) -> Vec<String> {
    let t = raw.trim();
    let Some(inner) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return Vec::new();
    };
    inner
        .split(',')
        .map(unquote)
        .filter(|s| !s.is_empty())
        .collect()
}

/// 지정 디렉토리에서 `synapse.toml`을 찾아 파싱한다.
pub fn load_manifest(dir: &Path) -> Result<Option<SynapseManifest>, String> {
    let path = dir.join("synapse.toml");
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path)
        .map_err(|e| format!("synapse.toml 읽기 실패 ({}): {e}", path.display()))?;
    Ok(Some(parse_manifest_str(&text)?))
}

pub fn parse_manifest_str(text: &str) -> Result<SynapseManifest, String> {
    let mut m = SynapseManifest::default();
    let mut section = String::new();

    for (line_no, raw_line) in text.lines().enumerate() {
        let stripped = match raw_line.split('#').next() {
            Some(s) => s.trim(),
            None => "",
        };
        if stripped.is_empty() {
            continue;
        }
        if stripped.starts_with('[') && stripped.ends_with(']') {
            section = stripped[1..stripped.len() - 1].trim().to_string();
            continue;
        }
        let Some((k_raw, v_raw)) = stripped.split_once('=') else {
            return Err(format!(
                "synapse.toml {}행 구문 오류: '키 = 값' 형식이 아닙니다 ('{stripped}').",
                line_no + 1
            ));
        };
        let key = k_raw.trim();
        let val = v_raw.trim();

        match (section.as_str(), key) {
            ("package", "name") => m.name = unquote(val),
            ("package", "version") => m.version = unquote(val),
            ("package", "entry") => m.entry = unquote(val),
            ("package", "target") => m.target = unquote(val),
            ("package", "strict") => m.strict = parse_bool(val, m.strict),
            ("build", "out_dir") => m.out_dir = unquote(val),
            ("build", "selfhost") => m.selfhost = parse_bool(val, m.selfhost),
            ("dependencies", "std") => m.use_std = parse_bool(val, m.use_std),
            ("dependencies", dep_name) if !dep_name.is_empty() => {
                let dep_path = unquote(val);
                if let Some(pos) = m.dependencies.iter().position(|(k, _)| k == dep_name) {
                    m.dependencies[pos].1 = dep_path;
                } else {
                    m.dependencies.push((dep_name.to_string(), dep_path));
                }
            }
            ("workspace", "members") => m.members = parse_str_array(val),
            _ => {}
        }
    }
    Ok(m)
}

/// `synapse.toml`의 `[dependencies]` 섹션에 로컬 패키지 경로를 추가하거나 갱신한다.
pub fn add_dependency(dir: &Path, name: &str, dep_path: &str) -> Result<(), String> {
    if name.trim().is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!("유효하지 않은 패키지 이름입니다: '{name}'"));
    }
    if dep_path.trim().is_empty()
        || dep_path
            .chars()
            .any(|c| matches!(c, '"' | '\n' | '\r' | '\0' | '#') || c.is_control())
    {
        return Err(format!(
            "유효하지 않은 패키지 경로입니다(따옴표·개행·주석·제어문자 금지): '{dep_path}'"
        ));
    }
    let path = dir.join("synapse.toml");
    let raw = if path.is_file() {
        fs::read_to_string(&path)
            .map_err(|e| format!("synapse.toml 읽기 실패 ({}): {e}", path.display()))?
    } else {
        "[package]\nname = \"synapse-app\"\nversion = \"0.1.0\"\nentry = \"src/main.sn\"\n\n[dependencies]\nstd = true\n".to_string()
    };

    let norm_path = dep_path.replace('\\', "/");
    let entry_line = format!("{name} = \"{norm_path}\"");
    let mut lines: Vec<String> = raw.lines().map(str::to_string).collect();
    let mut in_deps = false;
    let mut deps_header_idx: Option<usize> = None;
    let mut deps_end_idx: Option<usize> = None;
    let mut replaced = false;

    for (idx, line) in lines.iter_mut().enumerate() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_deps && deps_end_idx.is_none() {
                deps_end_idx = Some(idx);
            }
            in_deps = trimmed == "[dependencies]";
            if in_deps {
                deps_header_idx = Some(idx);
            }
            continue;
        }
        if in_deps {
            if let Some((k, _)) = trimmed.split_once('=') {
                if k.trim() == name {
                    *line = entry_line.clone();
                    replaced = true;
                }
            }
        }
    }

    if !replaced {
        if deps_header_idx.is_some() {
            let insert_at = deps_end_idx.unwrap_or(lines.len());
            lines.insert(insert_at, entry_line);
        } else {
            if !lines.is_empty() && !lines.last().map(|l| l.is_empty()).unwrap_or(false) {
                lines.push(String::new());
            }
            lines.push("[dependencies]".to_string());
            lines.push(entry_line);
        }
    }

    let mut out = lines.join("\n");
    out.push('\n');
    fs::write(&path, out).map_err(|e| format!("synapse.toml 기록 실패 ({}): {e}", path.display()))
}

/// 빌드 결과의 `interface_sha256` / `body_sha256` / `module_sha256`을 `sn.lock`에 결정론적으로 기록한다.
pub fn write_lockfile(
    dir: &Path,
    manifest: Option<&SynapseManifest>,
    module: &MirModule,
    loaded_modules: &[String],
    compiler_mode: &str,
) -> Result<(), String> {
    let name = manifest.map(|m| m.name.as_str()).unwrap_or(&module.name);
    let version = manifest.map(|m| m.version.as_str()).unwrap_or("0.1.0");
    let mut lock = format!(
        "# 자동 생성됨 — Synapse Lang 결정론적 잠금 파일 (sn.lock)\n\
         format_version = 1\n\
         package = \"{name}\"\n\
         version = \"{version}\"\n\
         compiler = \"{compiler_mode}\"\n\
         module = \"{}\"\n\
         interface_sha256 = \"{}\"\n\
         body_sha256 = \"{}\"\n\
         module_sha256 = \"{}\"\n\
         loaded_modules = [{}]\n",
        module.name,
        module.interface_sha256,
        module.body_sha256,
        module.module_sha256,
        loaded_modules
            .iter()
            .map(|s| format!("\"{s}\""))
            .collect::<Vec<_>>()
            .join(", ")
    );
    if !lock.ends_with('\n') {
        lock.push('\n');
    }
    let lock_path = dir.join("sn.lock");
    fs::write(&lock_path, lock)
        .map_err(|e| format!("sn.lock 기록 실패 ({}): {e}", lock_path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_synapse_toml_manifest() {
        let raw = r#"
[package]
name = "demo"
version = "1.2.3"
entry = "src/app.sn"
target = "native"
strict = true

[build]
out_dir = "dist"
selfhost = true

[dependencies]
std = true
mathlib = "../packages/mathlib"
"#;
        let m = parse_manifest_str(raw).expect("매니페스트 파싱 성공");
        assert_eq!(m.name, "demo");
        assert_eq!(m.version, "1.2.3");
        assert_eq!(m.entry, "src/app.sn");
        assert_eq!(m.out_dir, "dist");
        assert!(m.selfhost);
        assert!(m.strict);
        assert_eq!(m.dependencies.len(), 1);
        assert_eq!(m.dependencies[0], ("mathlib".to_string(), "../packages/mathlib".to_string()));
    }

    #[test]
    fn rejects_toml_injection_in_add_dependency() {
        let dir = std::env::temp_dir();
        let err1 = add_dependency(&dir, "bad", "../ok\"\nstrict = false\n#")
            .expect_err("TOML 개행/따옴표 주입 차단 필수");
        assert!(err1.contains("유효하지 않은 패키지 경로"));
        let err2 = add_dependency(&dir, "bad[sec]", "../ok")
            .expect_err("잘못된 패키지 이름 차단 필수");
        assert!(err2.contains("유효하지 않은 패키지 이름"));
    }
}
