fn main() {
    println!("cargo:rerun-if-changed=resources/app.rc");
    println!("cargo:rerun-if-changed=resources/oripix.ico");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_OFFLINE");

    let rc_path = if std::env::var("CARGO_FEATURE_OFFLINE").is_ok() {
        let src =
            std::fs::read_to_string("resources/app.rc").expect("failed to read resources/app.rc");
        let ico_abs = std::fs::canonicalize("resources/oripix.ico")
            .expect("failed to canonicalize resources/oripix.ico");
        let ico_str = ico_abs
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/");
        let replaced = src
            .replace(r#"1 ICON "oripix.ico""#, &format!(r#"1 ICON "{ico_str}""#))
            .replace(
                r#"VALUE "CompanyName", "deku""#,
                r#"VALUE "CompanyName", "Local Tools""#,
            )
            .replace(
                r#"VALUE "LegalCopyright", "Copyright (c) 2026 deku""#,
                r#"VALUE "LegalCopyright", "MIT License""#,
            );
        assert!(
            replaced.contains(r#"VALUE "CompanyName", "Local Tools""#),
            "failed to replace CompanyName in resources/app.rc"
        );
        assert!(
            replaced.contains(r#"VALUE "LegalCopyright", "MIT License""#),
            "failed to replace LegalCopyright in resources/app.rc"
        );
        let out_dir =
            std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR is not set"));
        let out_rc = out_dir.join("app_offline.rc");
        std::fs::write(&out_rc, replaced).expect("failed to write offline app.rc");
        out_rc
    } else {
        std::path::PathBuf::from("resources/app.rc")
    };

    embed_resource::compile(&rc_path, embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
