//! Встраивание иконки приложения в exe (только Windows / MSVC).
#[cfg(target_os = "windows")]
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use std::process::Command;

#[cfg(target_os = "windows")]
fn find_rc_exe() -> Option<PathBuf> {
    // 1. Переменные окружения Visual Studio / Windows SDK (vcvars64)
    if let Ok(dir) = std::env::var("WindowsSdkVerBinPath") {
        let p = PathBuf::from(&dir).join("x64").join("rc.exe");
        if p.is_file() {
            return Some(p);
        }
        let p = PathBuf::from(&dir).join("rc.exe");
        if p.is_file() {
            return Some(p);
        }
    }
    // 2. Стандартные каталоги Windows Kits (выбираем самую новую версию SDK)
    let bases = [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ];
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for base in bases {
        if let Ok(rd) = std::fs::read_dir(base) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let p = entry.path().join("x64").join("rc.exe");
                if p.is_file() {
                    found.push((name, p));
                }
            }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    if let Some((_, p)) = found.into_iter().next() {
        return Some(p);
    }
    // 3. rc.exe в PATH
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let p = dir.join("rc.exe");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=assets/v2t.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");

    #[cfg(target_os = "windows")]
    {
        let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
        let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let assets = manifest.join("assets");
        if !assets.join("v2t.ico").is_file() {
            println!("cargo:warning=assets/v2t.ico не найден — иконка exe не встроена");
            return;
        }
        let Some(rc) = find_rc_exe() else {
            println!("cargo:warning=rc.exe не найден — иконка exe не встроена");
            return;
        };
        let res_path = out_dir.join("v2t_icon.res");
        let status = Command::new(&rc)
            .current_dir(&assets)
            .arg("/nologo")
            .arg("/fo")
            .arg(&res_path)
            .arg("app.rc")
            .status();
        match status {
            Ok(s) if s.success() && res_path.is_file() => {
                println!("cargo:rustc-link-arg-bins={}", res_path.display());
            }
            _ => {
                println!("cargo:warning=Не удалось скомпилировать ресурс иконки ({})", rc.display());
            }
        }
    }
}
