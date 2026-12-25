mod backend;
mod efi;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod tray_linux;

#[cfg(windows)]
mod tray_windows;
#[cfg(windows)]
mod windows;

use backend::{Backend, Current};

fn print_usage() {
    println!("boot-switcher {}", env!("CARGO_PKG_VERSION"));
    println!();
    println!("Arm a UEFI BootNext entry and reboot into the other OS,");
    println!("bypassing the GRUB menu. BootNext is one-shot: the firmware");
    println!("clears it after one boot and BootOrder is never changed.");
    println!();
    println!("Usage:");
    println!("  boot-switcher                 run the tray app (default)");
    println!("  boot-switcher tray            run the tray app");
    println!("  boot-switcher list            list bootable OS entries");
    println!("  boot-switcher status          diagnose: elevation, current boot, entries");
    println!("  boot-switcher reboot-to <ID>  arm BootNext=<ID> and reboot");
    println!("                                --no-reboot  arm only, do not reboot");
    println!("                                --dry-run    print what would happen");
    println!("  boot-switcher --version");
    println!("  boot-switcher --help");
    println!();
    println!("Examples:");
    println!("  boot-switcher list");
    println!("  boot-switcher reboot-to <ID>            # arm <ID>, then reboot");
    println!("  boot-switcher reboot-to <ID> --dry-run  # preview only, touches nothing");
    println!();
    println!("IDs are the Boot#### numbers from `efibootmgr` (Linux) or the");
    println!("tray menu. --helper is internal (pkexec on Linux).");
}

fn print_list() -> Result<(), String> {
    let entries = Current::list_entries()?;
    let current = Current::current_boot();
    let labels = efi::disambiguate(&entries);
    if entries.is_empty() {
        println!("No OS boot entries found (UEFI BootOrder is empty or no parseable entries).");
        return Ok(());
    }
    println!(
        "{:<6} {:<28} {:<8} {}",
        "ID", "DESCRIPTION", "CURRENT", "LOADER / PARTITION"
    );
    for (entry, label) in entries.iter().zip(labels) {
        let detail = match (&entry.path, &entry.partition_guid) {
            (Some(p), Some(g)) => format!("{p}  [{g}]"),
            (Some(p), None) => p.clone(),
            (None, Some(g)) => format!("[{g}]"),
            (None, None) => String::new(),
        };
        println!(
            "{:<6} {:<28} {:<8} {}",
            efi::format_id(entry.id),
            label,
            if current == Some(entry.id) { "yes" } else { "" },
            detail
        );
    }
    Ok(())
}

fn print_status() -> Result<(), String> {
    println!("boot-switcher {}", env!("CARGO_PKG_VERSION"));
    #[cfg(windows)]
    println!(
        "SeSystemEnvironmentPrivilege: {}",
        if windows::enable_system_environment_privilege() {
            "available (elevated)"
        } else {
            "NOT available (run as administrator)"
        }
    );
    match Current::current_boot() {
        Some(id) => println!("BootCurrent: {}", efi::format_id(id)),
        None => println!("BootCurrent: (unreadable)"),
    }
    match Current::list_entries() {
        Ok(entries) if entries.is_empty() => println!("Entries: none found"),
        Ok(entries) => {
            println!("Entries: {} found", entries.len());
            for e in &entries {
                println!(
                    "  {}  {}  {}",
                    efi::format_id(e.id),
                    e.description,
                    e.path.as_deref().unwrap_or("(no loader path)")
                );
            }
        }
        Err(e) => println!("Entries: FAILED to read ({e})"),
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result: Result<(), String> = (|| match args.first().map(String::as_str) {
        None | Some("tray") => Current::run_tray(),
        // Elevated relaunch from the Windows tray (ShellExecuteW runas).
        #[cfg(windows)]
        Some("--elevated") => Current::run_tray(),
        Some("list") => print_list(),
        Some("status") => print_status(),
        Some("reboot-to") => {
            let id_str = args.get(1).ok_or_else(|| {
                "reboot-to requires a boot entry ID, e.g. `boot-switcher reboot-to <ID>`".to_string()
            })?;
            let id = efi::parse_id(id_str)?;
            let no_reboot = args.iter().any(|a| a == "--no-reboot");
            let dry_run = args.iter().any(|a| a == "--dry-run");
            Current::reboot_to(id, no_reboot, dry_run)
        }
        Some("--helper") => {
            // Internal: `pkexec <exe> --helper set <ID>` (Linux only).
            #[cfg(target_os = "linux")]
            {
                if args.get(1).map(String::as_str) == Some("set") {
                    match args.get(2).and_then(|s| efi::parse_id(s).ok()) {
                        Some(id) => linux::helper_set(id),
                        None => Err(format!("--helper set requires a boot entry ID, got {:?}", args.get(2))),
                    }
                } else {
                    Err(format!("unknown --helper action: {:?}", args.get(1)))
                }
            }
            #[cfg(not(target_os = "linux"))]
            {
                let _ = &args;
                Err("--helper is only used on Linux".into())
            }
        }
        Some("--version") | Some("-V") | Some("version") => {
            println!("boot-switcher {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("--help") | Some("-h") | Some("help") => {
            print_usage();
            Ok(())
        }
        Some(other) => {
            eprintln!("unknown command: {other}");
            print_usage();
            std::process::exit(2);
        }
    })();
    if let Err(e) = result {
        eprintln!("boot-switcher: {e}");
        std::process::exit(1);
    }
}
