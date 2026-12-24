//! Linux backend: read/write `/sys/firmware/efi/efivars` directly.
//!
//! Reading efivars is unprivileged, so `list` works as the user. Writing
//! `BootNext` needs root, so an unprivileged call re-executes this binary as
//! `--helper set <id>` via `pkexec` (a one-time polkit authentication prompt).
//! `efibootmgr` is deliberately not a dependency.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::backend::Backend;
use crate::efi::{self, BootEntry};

const EFIVARS_DIR: &str = "/sys/firmware/efi/efivars";

fn var_path(name: &str) -> PathBuf {
    PathBuf::from(EFIVARS_DIR).join(format!("{name}-{}", efi::GLOBAL_GUID_LOWER))
}

/// Read a variable, stripping the 4-byte attributes prefix.
fn read_var(name: &str) -> Result<Vec<u8>, String> {
    let raw = std::fs::read(var_path(name))
        .map_err(|e| format!("reading EFI variable {name}: {e}"))?;
    if raw.len() < 4 {
        return Err(format!("EFI variable {name} too short: {} bytes", raw.len()));
    }
    Ok(raw[4..].to_vec())
}

pub fn is_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|u| u.parse::<u32>().ok())
        })
        .map(|u| u == 0)
        .unwrap_or(false)
}

/// Privileged half: validate the entry exists, then write BootNext.
/// Must run as root (via `pkexec --helper set <id>` or `sudo`).
pub fn helper_set(id: u16) -> Result<(), String> {
    if !is_root() {
        return Err("--helper must run as root (use pkexec or sudo)".into());
    }
    // Refuse to arm a BootNext pointing at a nonexistent entry: the
    // firmware would silently fall back to BootOrder.
    read_var(&format!("Boot{}", efi::format_id(id)))
        .map_err(|e| format!("refusing to arm BootNext: {e}"))?;
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .open(var_path("BootNext"))
        .map_err(|e| format!("opening BootNext for write: {e}"))?;
    f.write_all(&efi::encode_boot_next_efivars(id))
        .map_err(|e| format!("writing BootNext: {e}"))?;
    Ok(())
}

pub struct LinuxBackend;

impl Backend for LinuxBackend {
    fn list_entries() -> Result<Vec<BootEntry>, String> {
        let order = efi::parse_boot_order(
            &read_var("BootOrder").map_err(|e| {
                format!("not a UEFI system or BootOrder unreadable: {e}")
            })?,
        );
        let mut by_id = Vec::new();
        for id in &order {
            if let Ok(data) = read_var(&format!("Boot{}", efi::format_id(*id))) {
                if let Ok(mut e) = efi::parse_load_option(&data) {
                    e.id = *id;
                    by_id.push(e);
                }
            }
        }
        Ok(efi::filter_os_entries(&order, &by_id))
    }

    fn current_boot() -> Option<u16> {
        read_var("BootCurrent").ok().and_then(|d| efi::parse_single_id(&d))
    }

    fn set_boot_next(id: u16) -> Result<(), String> {
        if is_root() {
            return helper_set(id);
        }
        let exe = std::env::current_exe()
            .map_err(|e| format!("locating own executable: {e}"))?;
        let status = Command::new("pkexec")
            .arg(&exe)
            .args(["--helper", "set", &efi::format_id(id)])
            .stdin(Stdio::null())
            .status()
            .map_err(|e| {
                format!(
                    "running pkexec: {e}. Install polkit or run: sudo {} --helper set {}",
                    exe.display(),
                    efi::format_id(id)
                )
            })?;
        if status.success() {
            Ok(())
        } else {
            Err(format!(
                "pkexec --helper set {} exited with {status}",
                efi::format_id(id)
            ))
        }
    }

    fn reboot() -> Result<(), String> {
        // `systemctl reboot` goes through logind and is normally allowed
        // for an active local session without a password prompt.
        match Command::new("systemctl").arg("reboot").status() {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(format!("systemctl reboot exited with {s}")),
            Err(e) => Err(format!("systemctl reboot: {e}")),
        }
    }

    fn run_tray() -> Result<(), String> {
        crate::tray_linux::run()
    }
}
