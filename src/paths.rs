//! Пути внутри портативной папки программы.
use std::env;
use std::path::{Path, PathBuf};

/// Корневая папка программы: папка exe, либо корень Cargo-проекта при запуске из target/.
pub fn base_dir() -> PathBuf {
    if let Some(p) = env::var_os("V2T_HOME") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    if let Ok(exe) = env::current_exe() {
        let dir = exe
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        if matches!(dir.file_name().and_then(|n| n.to_str()), Some("release" | "debug")) {
            if let Some(project) = dir.parent().and_then(Path::parent) {
                if project.join("Cargo.toml").is_file() {
                    return project.to_path_buf();
                }
            }
        }
        return dir;
    }
    env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn models_dir() -> PathBuf {
    base_dir().join("models")
}

pub fn logs_dir() -> PathBuf {
    base_dir().join("logs")
}

pub fn output_dir() -> PathBuf {
    base_dir().join("output")
}

pub fn config_path() -> PathBuf {
    base_dir().join("config.json")
}

pub fn bin_dir() -> PathBuf {
    base_dir().join("bin")
}

pub fn ensure_dirs() {
    for d in [models_dir(), output_dir(), logs_dir()] {
        let _ = std::fs::create_dir_all(d);
    }
}

