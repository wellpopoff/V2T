//! Информация о видеокарте NVIDIA через nvidia-smi.
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug)]
pub struct GpuInfo {
    pub name: String,
    pub vram_mb: u64,
    pub driver: String,
}

pub fn nvidia_info() -> Option<GpuInfo> {
    let mut cmd = Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,memory.total,driver_version",
        "--format=csv,noheader,nounits",
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().ok()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout.lines().find(|l| !l.trim().is_empty())?;
    let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
    if parts.len() < 3 {
        return None;
    }
    Some(GpuInfo {
        name: parts[0].to_string(),
        vram_mb: parts[1].parse::<f64>().ok().map(|v| v as u64).unwrap_or(0),
        driver: parts[2].to_string(),
    })
}
