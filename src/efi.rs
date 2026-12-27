//! Platform-independent UEFI boot-variable parsing and encoding.
//!
//! All functions here take the *value* bytes of a UEFI variable, i.e. what
//! `GetFirmwareEnvironmentVariableW` returns on Windows and what follows the
//! 4-byte attributes prefix in a `/sys/firmware/efi/efivars` file on Linux.
//! Keeping this layer pure makes it testable against real captured efivars
//! bytes without touching firmware or root.

#[allow(dead_code)] // used by the Windows backend only
pub const GLOBAL_GUID: &str = "8BE4DF61-93CA-11D2-AA0D-00E098032B8C";
pub const GLOBAL_GUID_LOWER: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";

/// UEFI variable attributes for BootNext: NV | BS | RT.
pub const BOOTNEXT_ATTRIBUTES: u32 = 0x07;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootEntry {
    pub id: u16,
    /// Human-readable label, as stored in the firmware entry.
    pub description: String,
    /// Loader path from the FilePath device-path node, if present.
    pub path: Option<String>,
    /// Partition unique GUID of the HD device-path node, if present. This is
    /// what distinguishes two entries with the same description that live
    /// on different partitions of the same disk.
    pub partition_guid: Option<String>,
    /// `EFI_BOOT_OPTION_ACTIVE` bit of the load-option attributes.
    pub active: bool,
}

/// Format an id as `Boot####` uses: uppercase, zero-padded, 4 hex digits.
pub fn format_id(id: u16) -> String {
    format!("{id:04X}")
}

/// Parse `2`, `0002`, `0x0002`, `Boot0002` (case-insensitive).
pub fn parse_id(s: &str) -> Result<u16, String> {
    let t = s.trim();
    let t = t
        .strip_prefix("Boot")
        .or_else(|| t.strip_prefix("boot"))
        .unwrap_or(t);
    let t = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(t);
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("invalid boot entry id: {s:?}"));
    }
    u16::from_str_radix(t, 16).map_err(|_| format!("boot entry id out of range: {s:?}"))
}

/// `BootNext` value for the Win32 firmware APIs: a single UINT16, little
/// endian, **no** attributes prefix. (MS: SetFirmwareEnvironmentVariable
/// takes the raw variable value.)
#[allow(dead_code)] // Windows backend only
pub fn encode_boot_next_raw(id: u16) -> [u8; 2] {
    id.to_le_bytes()
}

/// `BootNext` file contents for `/sys/firmware/efi/efivars`: 4-byte
/// attributes, then the UINT16 value.
pub fn encode_boot_next_efivars(id: u16) -> [u8; 6] {
    let mut out = Vec::with_capacity(6);
    out.extend_from_slice(&BOOTNEXT_ATTRIBUTES.to_le_bytes());
    out.extend_from_slice(&id.to_le_bytes());
    out.try_into().expect("6 bytes")
}

/// Parse a `BootOrder` value: an array of UINT16, little endian.
pub fn parse_boot_order(data: &[u8]) -> Vec<u16> {
    data.chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect()
}

/// Parse a single `BootCurrent` / `BootNext` value.
pub fn parse_single_id(data: &[u8]) -> Option<u16> {
    if data.len() < 2 {
        None
    } else {
        Some(u16::from_le_bytes([data[0], data[1]]))
    }
}

/// Parse one `Boot####` value into a [`BootEntry`].
///
/// Layout (UEFI spec, `EFI_LOAD_OPTION`):
/// ```text
/// u32 Attributes, u16 FilePathListSize,
/// UTF-16LE NUL-terminated Description,
/// device-path list (FilePathListSize includes Description + list),
/// vendor data (ignored)
/// ```
/// Device-path nodes are walked by their length field. A node whose payload
/// is a NUL-terminated printable UTF-16LE string is taken as the FilePath
/// node; a 42-byte node is the HD node (header + number + start + size +
/// 16-byte partition signature GUID).
pub fn parse_load_option(data: &[u8]) -> Result<BootEntry, String> {
    if data.len() < 6 {
        return Err(format!("Boot#### value too short: {} bytes", data.len()));
    }
    let attributes = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let list_size = u16::from_le_bytes(data[4..6].try_into().unwrap()) as usize;
    if list_size < 4 {
        return Err(format!(
            "FilePathListSize {list_size} out of bounds for {} bytes",
            data.len()
        ));
    }

    // Description: U16-aligned, NUL-terminated. FilePathListSize covers
    // only the device-path list that follows it.
    let mut off = 6usize;
    let mut units = Vec::new();
    loop {
        if off + 2 > data.len() {
            return Err("unterminated Description in Boot#### value".into());
        }
        let u = u16::from_le_bytes(data[off..off + 2].try_into().unwrap());
        off += 2;
        if u == 0 {
            break;
        }
        units.push(u);
    }
    let description = String::from_utf16(&units)
        .map_err(|_| "Description is not valid UTF-16".to_string())?;
    if off + list_size > data.len() {
        return Err(format!(
            "FilePathListSize {list_size} out of bounds for {} bytes",
            data.len()
        ));
    }
    let list_end = off + list_size;

    // Device-path list.
    let mut path = None;
    let mut partition_guid = None;
    while off + 4 <= list_end {
        let len = u16::from_le_bytes(data[off + 2..off + 4].try_into().unwrap()) as usize;
        if len < 4 || off + len > list_end {
            break; // malformed tail: keep what we have
        }
        let payload = &data[off + 4..off + len];
        if path.is_none() && looks_like_utf16_path(payload) {
            path = Some(utf16_path(payload).unwrap_or_default());
        }
        if partition_guid.is_none() && len == 42 && payload.len() >= 36 {
            // payload: PartitionNumber(4) + Start(8) + Size(8) + Signature(16)
            partition_guid = Some(format_guid(payload[20..36].try_into().unwrap()));
        }
        if data[off] == 0x7F {
            break; // End node
        }
        off += len;
    }

    Ok(BootEntry {
        id: 0, // caller assigns; Boot#### value itself does not store its id
        description,
        path,
        partition_guid,
        active: attributes & 1 != 0,
    })
}

/// True for a printable, NUL-terminated UTF-16LE string payload.
fn looks_like_utf16_path(payload: &[u8]) -> bool {
    if payload.len() < 4 || payload.len() % 2 != 0 {
        return false;
    }
    let mut units = payload.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]));
    let mut saw_text = false;
    for u in units.by_ref() {
        if u == 0 {
            return saw_text;
        }
        if !(0x20..=0x7E).contains(&u) {
            return false;
        }
        saw_text = true;
    }
    false // no terminator
}

fn utf16_path(payload: &[u8]) -> Option<String> {
    let units: Vec<u16> = payload
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16(&units).ok()
}

/// Format a 16-byte UEFI GUID stored in mixed-endian form:
/// Data1 = LE u32, Data2/Data3 = LE u16, Data4 = 6 raw bytes.
pub fn format_guid(b: &[u8; 16]) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        u32::from_le_bytes(b[0..4].try_into().unwrap()),
        u16::from_le_bytes(b[4..6].try_into().unwrap()),
        u16::from_le_bytes(b[6..8].try_into().unwrap()),
        b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

/// An OS entry worth offering in a menu: active, and not a firmware
/// fallback device (CD/DVD, removable, network, BBS entries).
pub fn is_os_entry(e: &BootEntry) -> bool {
    e.active
        && !e.description.starts_with("UEFI:")
        && !e.description.starts_with("BBS")
}

/// Entries in `BootOrder` order, restricted to parsed entries that are OS
/// entries. Ids in `BootOrder` with no parseable entry are skipped.
pub fn filter_os_entries(order: &[u16], by_id: &[BootEntry]) -> Vec<BootEntry> {
    order
        .iter()
        .filter_map(|id| by_id.iter().find(|e| e.id == *id).cloned())
        .filter(is_os_entry)
        .collect()
}

/// Return display labels, disambiguating duplicate descriptions with
/// the short partition GUID.
pub fn disambiguate(entries: &[BootEntry]) -> Vec<String> {
    entries
        .iter()
        .map(|e| {
            let dup = entries
                .iter()
                .filter(|o| o.description == e.description)
                .count()
                > 1;
            if dup {
                match &e.partition_guid {
                    Some(g) if g.len() >= 8 => {
                        format!("{} ({})", e.description, &g[..8])
                    }
                    Some(g) => format!("{} ({g})", e.description),
                    None => e.description.clone(),
                }
            } else {
                e.description.clone()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    // Synthetic UEFI variable samples, used only by these parser tests.
    // Partition GUIDs are deliberately fake (1111.../aaaa...).
    // Runtime code never reads them: it always queries the live firmware
    // variables. Value bytes only (4-byte efivars attributes stripped).
    fn fixture(name: &str) -> Vec<u8> {
        let hex_text = match name {
            "entry_a" => include_str!("../tests/fixtures/entry_a.hex"),
            "entry_b" => include_str!("../tests/fixtures/entry_b.hex"),
            "entry_c" => include_str!("../tests/fixtures/entry_c.hex"),
            "order" => include_str!("../tests/fixtures/order.hex"),
            "current" => include_str!("../tests/fixtures/current.hex"),
            _ => panic!("unknown fixture {name}"),
        };
        hex(hex_text.trim())
    }

    #[test]
    fn parses_sample_os_entry() {
        let e = parse_load_option(&fixture("entry_a")).unwrap();
        assert_eq!(e.description, "Fedora");
        assert_eq!(e.path.as_deref(), Some(r"\EFI\fedora\shimx64.efi"));
        assert_eq!(
            e.partition_guid.as_deref(),
            Some("11111111-2222-3333-4444-555555555555")
        );
        assert!(e.active);
    }

    #[test]
    fn parses_duplicate_descriptions_and_distinguishes_them() {
        let w2 = parse_load_option(&fixture("entry_b")).unwrap();
        let w4 = parse_load_option(&fixture("entry_c")).unwrap();
        assert_eq!(w2.description, "Windows Boot Manager");
        assert_eq!(
            w2.path.as_deref(),
            Some(r"\EFI\Microsoft\Boot\bootmgfw.efi")
        );
        assert_eq!(
            w2.partition_guid.as_deref(),
            Some("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee")
        );
        assert_eq!(
            w4.partition_guid.as_deref(),
            Some("11111111-2222-3333-4444-555555555555")
        );
        assert_eq!(
            disambiguate(&[w2.clone(), w4]),
            vec![
                "Windows Boot Manager (aaaaaaaa)".to_string(),
                "Windows Boot Manager (11111111)".to_string()
            ]
        );
        assert_eq!(disambiguate(&[w2]), vec!["Windows Boot Manager".to_string()]);
    }

    #[test]
    fn parses_real_boot_order() {
        let raw = fixture("order");
        assert_eq!(parse_boot_order(&raw), vec![0, 2, 4, 5, 6, 7]);
        assert_eq!(parse_single_id(&fixture("current")), Some(0));
    }

    #[test]
    fn bootnext_encodings() {
        assert_eq!(encode_boot_next_raw(2), [0x02, 0x00]);
        assert_eq!(
            encode_boot_next_efivars(2),
            [0x07, 0x00, 0x00, 0x00, 0x02, 0x00]
        );
        assert_eq!(encode_boot_next_raw(0x1234), [0x34, 0x12]);
    }

    #[test]
    fn id_parsing() {
        assert_eq!(parse_id("2").unwrap(), 2);
        assert_eq!(parse_id("0002").unwrap(), 2);
        assert_eq!(parse_id("0x0002").unwrap(), 2);
        assert_eq!(parse_id("Boot0002").unwrap(), 2);
        assert_eq!(parse_id("boot000a").unwrap(), 10);
        assert!(parse_id("").is_err());
        assert!(parse_id("xyz").is_err());
        assert!(parse_id("10000").is_err());
        assert_eq!(format_id(2), "0002");
    }

    #[test]
    fn os_entry_filtering() {
        let mk = |id: u16, desc: &str, active: bool| BootEntry {
            id,
            description: desc.into(),
            path: Some(r"\EFI\x.efi".into()),
            partition_guid: None,
            active,
        };
        let entries = vec![
            mk(0, "OS A", true),
            mk(2, "Windows Boot Manager", true),
            mk(5, "UEFI:CD/DVD Drive", true),
            mk(6, "UEFI:Removable Device", true),
            mk(7, "UEFI:Network Device", false),
        ];
        let got = filter_os_entries(&[0, 2, 5, 6, 7, 99], &entries);
        assert_eq!(got.iter().map(|e| e.id).collect::<Vec<_>>(), vec![0, 2]);
    }

    #[test]
    fn rejects_truncated_load_option() {
        assert!(parse_load_option(&[1, 0, 0]).is_err());
        assert!(parse_load_option(&fixture("entry_a")[..20]).is_err());
    }
}
