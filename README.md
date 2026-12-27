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
UEFI systems only — legacy BIOS machines are not supported.

**Download:** prebuilt binaries are attached to each
[release](https://github.com/getmecoffee/boot-switcher/releases)
(`boot-switcher-linux-x86_64`, `boot-switcher-windows-x86_64.exe`).
Releases are marked pre-release while the project is in early development.

> Test with `reboot-to <ID> --dry-run` (or `--no-reboot`) before relying on
> it: the app writes the firmware `BootNext` variable and reboots. If the
> entry is wrong, the firmware falls back to `BootOrder` — your default
> boot is never changed.

## Drag-and-drop use

One binary per platform. No installer, no service, no registry, no
config — autostart is opt-in (see below).

**Linux** — drop the binary anywhere on `PATH` (e.g. `~/.local/bin/`),
`chmod +x`, and run it. For autostart, see
[Autostart](#autostart) below.
Requires a glibc Linux with a D-Bus desktop session for the tray;
`list` and `reboot-to` work from any terminal. Writing `BootNext` needs
root, so an unprivileged run re-executes itself via `pkexec` (one polkit
prompt per switch). `systemctl reboot` is used to reboot.

**Windows** — drop `boot-switcher-windows-x86_64.exe` anywhere and
double-click it. Firmware writes need an elevated token, so the app
relaunches itself with `runas` (UAC prompt) if it is not already
elevated. For logon autostart, see [Autostart](#autostart) below.

## Autostart

**Linux** — with the binary on `PATH` (e.g. `~/.local/bin/boot-switcher`),
copy the shipped desktop file (in the repo at `assets/`) into autostart:

```sh
cp assets/boot-switcher.desktop ~/.config/autostart/
```

The shipped `.desktop` file calls `boot-switcher` by name; edit its
`Exec=` line to an absolute path if you install the binary elsewhere.
The tray runs unprivileged — only a switch prompts via `pkexec`.

**Windows** — run the installer (in the repo at
`assets/Install-BootSwitcher.ps1`) from an elevated PowerShell, from the
folder containing both the script and the exe:

```powershell
.\Install-BootSwitcher.ps1
```

It registers a Scheduled Task (`Boot Switcher`) that starts the exe
elevated at logon, so there is no UAC prompt every boot. Use
`-ExePath <path>` if the exe lives elsewhere, and
`-Uninstall` to remove the task. The simpler alternative — copying the
exe into `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup` —
works too, but shows a UAC prompt at every logon because the first
launch is not elevated.

## Usage

```sh
boot-switcher                 # tray (default)
boot-switcher tray            # tray (same as above)
boot-switcher status          # diagnose: elevation, current boot, entries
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
  with the `SE_SYSTEM_ENVIRONMENT` privilege enabled. `BootNext` is the
  raw little-endian `UINT16` value (no attributes prefix), written with
  attributes `NV|BS|RT` (`0x7`) so it survives power-off. Reboot via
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
cargo install cargo-zigbuild   # zig provides the Windows linker
cargo zigbuild --release --target x86_64-pc-windows-gnu  # boot-switcher.exe
```

Linux dependencies: the `ksni` crate only (pure-Rust D-Bus tray). Windows
has zero dependencies.

## License

MIT.
