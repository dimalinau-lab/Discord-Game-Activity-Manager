#[cfg(windows)]
fn main() {
    use std::path::PathBuf;
    use std::process::Command;

    println!("cargo:rerun-if-changed=app_icon.ico");
    println!("cargo:rerun-if-changed=src/bin/dummy_game.rs");

    ensure_dummy_game_embedded();

    let mut res = winres::WindowsResource::new();
    res.set_icon("app_icon.ico");
    let _ = res.compile();

    fn ensure_dummy_game_embedded() {
        if std::env::var_os("DGF_BUILDING_DUMMY").is_some() {
            return;
        }
        let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR").map(PathBuf::from) else {
            return;
        };
        let dummy_src = manifest_dir.join("src").join("bin").join("dummy_game.rs");
        let dummy_dest = manifest_dir.join("target").join("release").join("dummy_game.exe");

        let needs_build = match (std::fs::metadata(&dummy_dest), std::fs::metadata(&dummy_src)) {
            (Ok(dest_meta), Ok(src_meta)) => {
                match (dest_meta.modified(), src_meta.modified()) {
                    (Ok(d), Ok(s)) => s > d,
                    _ => false,
                }
            }
            (Err(_), _) => true,
            _ => false,
        };

        if !needs_build {
            return;
        }

        let Some(out_dir) = std::env::var_os("OUT_DIR").map(PathBuf::from) else {
            return;
        };
        let isolated_target = out_dir.join("dummy_target");
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());

        let status = Command::new(cargo)
            .args(["build", "--release", "--bin", "dummy_game", "--manifest-path"])
            .arg(manifest_dir.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(&isolated_target)
            .env("DGF_BUILDING_DUMMY", "1")
            .status();

        if let Ok(st) = status {
            if st.success() {
                let built = isolated_target.join("release").join("dummy_game.exe");
                if built.exists() {
                    if let Some(parent) = dummy_dest.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = std::fs::copy(&built, &dummy_dest);
                }
            }
        }
    }
}

#[cfg(not(windows))]
fn main() {}
