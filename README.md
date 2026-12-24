# boot-switcher

A minimal tray app that reboots a UEFI dual-boot machine into a chosen OS
**without showing the bootloader menu**. It arms the firmware's one-shot
`BootNext` variable, then reboots. The firmware boots that entry exactly
once and clears `BootNext`; `BootOrder` is never changed, so the default
boot is untouched.

Works with any UEFI bootloader (GRUB, systemd-boot, rEFInd, …) and any OS
whose loader is a `Boot####` firmware entry — the menu is built live from
the machine's own `BootOrder` / `Boot####` variables. Nothing about boot
options, OS names, or entry IDs is hardcoded, and there is no config file.

## Drag-and-drop use

One binary per platform. No installer, no service, no registry, no config.

**Linux** — drop the binary anywhere on `PATH` (e.g. `~/.local/bin/`),
`chmod +x`, and run it. For autostart, copy
`assets/boot-switcher.desktop` to `~/.config/autostart/` (it calls
`boot-switcher`, so the binary must be on `PATH`).
Requires a glibc Linux with a D-Bus desktop session for the tray;
`list` and `reboot-to` work from any terminal. Writing `BootNext` needs
root, so an unprivileged run re-executes itself via `pkexec` (one polkit
prompt per switch). `systemctl reboot` is used to reboot.

**Windows** — drop `boot-switcher.exe` anywhere and double-click it.
Firmware writes need an elevated token, so the app relaunches itself with
`runas` (UAC prompt) if it is not already elevated. Pin the tray icon to
the taskbar/startup folder if you want it at logon.

## Usage

```sh
boot-switcher                 # tray (default)
boot-switcher list            # show entries discovered from firmware
boot-switcher reboot-to <ID>            # arm <ID>, then reboot
boot-switcher reboot-to <ID> --no-reboot  # arm only
boot-switcher reboot-to <ID> --dry-run    # preview, touches nothing
```

`<ID>` is a `Boot####` number (see `list`, or `efibootmgr` on Linux).
Entries in `BootOrder` that are inactive or firmware fallback devices
(CD/DVD, removable, network, BBS) are hidden; duplicate descriptions are
disambiguated with the short partition GUID.

## How it works

- **Linux:** reads `/sys/firmware/efi/efivars` directly (no `efibootmgr`
  dependency). The privileged `--helper set <ID>` subcommand, run via
  `pkexec`, validates the entry exists, then writes `BootNext`
  (attributes `NV|BS|RT`, one little-endian `UINT16`).
- **Windows:** std-only Win32 FFI — `Get/SetFirmwareEnvironmentVariableW`
  with the `SE_SYSTEM_ENVIRONMENT` privilege enabled. `BootNext` there is
  the raw `UINT16`, no attributes prefix. Reboot via
  `InitiateSystemShutdownW` (fallback: `shutdown.exe`).
- **Shared core:** `src/efi.rs` parses `EFI_LOAD_OPTION` values
  (description, FilePath/HD device paths, partition GUID) and encodes
  `BootNext`, unit-tested against sample firmware captures in
  `tests/fixtures/`.

## Build

```sh
cargo test
cargo build --release          # Linux binary: target/release/boot-switcher
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu  # boot-switcher.exe
```

Linux dependencies: the `ksni` crate only (pure-Rust D-Bus tray). Windows
has zero dependencies.
