//! Shared backend contract. Linux and Windows differ only in how they
//! read/write UEFI variables and reboot; everything else is common.

use crate::efi::BootEntry;

pub trait Backend {
    fn list_entries() -> Result<Vec<BootEntry>, String>;
    fn current_boot() -> Option<u16>;
    fn set_boot_next(id: u16) -> Result<(), String>;
    fn reboot() -> Result<(), String>;

    /// Arm `BootNext` for `id`, then reboot (unless `no_reboot`).
    /// `dry_run` prints what would happen and touches nothing.
    fn reboot_to(id: u16, no_reboot: bool, dry_run: bool) -> Result<(), String> {
        let entries = Self::list_entries()?;
        let entry = entries
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| format!("boot entry {} is not an available OS entry", crate::efi::format_id(id)))?;
        if dry_run {
            println!(
                "dry-run: would arm BootNext={} ({}), then {}",
                crate::efi::format_id(id),
                entry.description,
                if no_reboot { "not reboot" } else { "reboot" }
            );
            return Ok(());
        }
        Self::set_boot_next(id)?;
        println!(
            "BootNext={} armed ({}).",
            crate::efi::format_id(id),
            entry.description
        );
        if no_reboot {
            return Ok(());
        }
        // Give the user a moment to read the confirmation.
        std::thread::sleep(std::time::Duration::from_millis(500));
        Self::reboot()
    }

    fn run_tray() -> Result<(), String>;
}

#[cfg(target_os = "linux")]
pub type Current = crate::linux::LinuxBackend;

#[cfg(windows)]
pub type Current = crate::windows::WindowsBackend;
