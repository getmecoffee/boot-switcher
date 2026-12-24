//! Linux tray: StatusNotifierItem via `ksni` (pure-Rust D-Bus, no GLib).
//!
//! Menu is rebuilt on every `menu_about_to_show`, so entry list and
//! "current" marker are always fresh. Picking an entry arms BootNext via
//! `pkexec` and reboots, from a worker thread so the menu callback never
//! blocks the D-Bus service.

use ksni::blocking::TrayMethods;
use ksni::menu::{MenuItem, StandardItem};
use ksni::Tray;

use crate::backend::Backend;
use crate::efi::{disambiguate, BootEntry};

struct BootTray {
    entries: Vec<BootEntry>,
}

impl BootTray {
    fn refresh(&mut self) {
        if let Ok(entries) = crate::linux::LinuxBackend::list_entries() {
            self.entries = entries;
        }
    }

    fn reboot_to(&self, id: u16) {
        // Work off the D-Bus thread; pkexec will show its own prompt.
        std::thread::spawn(move || {
            if let Err(e) = crate::linux::LinuxBackend::reboot_to(id, false, false) {
                eprintln!("boot-switcher: {e}");
            }
        });
    }
}

impl Tray for BootTray {
    fn id(&self) -> String {
        env!("CARGO_PKG_NAME").into()
    }
    fn icon_name(&self) -> String {
        "system-reboot".into()
    }
    fn title(&self) -> String {
        "Reboot into…".into()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: "Boot switcher".into(),
            icon_name: "system-reboot".into(),
            ..Default::default()
        }
    }
    fn menu_about_to_show(&mut self) {
        self.refresh();
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        let current = crate::linux::LinuxBackend::current_boot();
        let labels = disambiguate(&self.entries);
        let mut items: Vec<MenuItem<Self>> = Vec::new();
        if self.entries.is_empty() {
            items.push(
                StandardItem {
                    label: "No OS entries found".into(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        }
        for (entry, label) in self.entries.iter().zip(labels) {
            let mark = if current == Some(entry.id) { "✓ " } else { "" };
            let id = entry.id;
            items.push(
                StandardItem {
                    label: format!("{mark}{label}"),
                    icon_name: "system-reboot".into(),
                    activate: Box::new(move |this: &mut Self, _| {
                        this.reboot_to(id);
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }
        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: "Quit".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|_, _| std::process::exit(0)),
                ..Default::default()
            }
            .into(),
        );
        items
    }
}

pub fn run() -> Result<(), String> {
    let entries = crate::linux::LinuxBackend::list_entries()
        .map_err(|e| format!("cannot list EFI entries: {e}"))?;
    let handle = BootTray { entries }
        .spawn()
        .map_err(|e| format!("starting tray (need a desktop session / D-Bus): {e}"))?;
    let _ = handle;
    // Park forever; menu callbacks run on the ksni service threads.
    loop {
        std::thread::park();
    }
}
