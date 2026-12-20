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
            ("workspace", "members") => m.members = parse_str_array(val),
            _ => {}
        }
    }
    Ok(m)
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
"#;
        let m = parse_manifest_str(raw).expect("매니페스트 파싱 성공");
        assert_eq!(m.name, "demo");
        assert_eq!(m.version, "1.2.3");
        assert_eq!(m.entry, "src/app.sn");
        assert_eq!(m.out_dir, "dist");
        assert!(m.selfhost);
        assert!(m.strict);
    }
}
