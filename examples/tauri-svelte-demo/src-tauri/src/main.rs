#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod sn_bridge;

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            sn_bridge::sn_calc_risk_score,
            sn_bridge::sn_clamp_quota,
            sn_bridge::sn_sum_weights
        ])
        .run(tauri::generate_context!())
        .expect("Tauri v2 데모 실행 중 오류가 발생했습니다.");
}

#[cfg(test)]
mod tests {
    use super::sn_bridge;

    #[test]
    fn tauri_commands_invoke_pure_sn_dll() {
        let dll_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tauri_core_demo.dll");
        assert!(dll_path.is_file(), "순수 .sn DLL 파일이 없습니다: {}", dll_path.display());
        std::env::set_var("SN_DLL_PATH", &dll_path);

        assert_eq!(sn_bridge::sn_calc_risk_score(80, 15).expect("calc_risk_score 성공"), 65);
        assert_eq!(sn_bridge::sn_clamp_quota(120, 100).expect("clamp_quota 성공"), 100);
        assert_eq!(sn_bridge::sn_sum_weights(19, 23).expect("sum_weights 성공"), 42);
    }
}
