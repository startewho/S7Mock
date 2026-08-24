//! Data model shared by the S7Mock UI: S7 data types, per-DB models,
//! log entries and the log ring buffer.

use std::collections::BTreeMap;

use snap7_server::FrameDir;

pub const DB_COUNT: usize = 4;
pub const DB_SIZE: usize = 2000;

/// The S7 data types the mock supports for DB addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum S7Type {
    Bit,
    Byte,
    Word,
    DWord,
    Int,
    DInt,
    Real,
    /// S7 String: 2 header bytes + `len` data chars.
    Str(usize),
}

impl S7Type {
    /// Display label used in the UI select and the definitions table.
    pub fn label(&self) -> String {
        match self {
            S7Type::Bit => "Bit".into(),
            S7Type::Byte => "Byte".into(),
            S7Type::Word => "Word".into(),
            S7Type::DWord => "DWord".into(),
            S7Type::Int => "Int".into(),
            S7Type::DInt => "DInt".into(),
            S7Type::Real => "Real".into(),
            S7Type::Str(n) => format!("String[{n}]"),
        }
    }

    /// Byte length occupied by this type.
    pub fn byte_len(&self) -> usize {
        match self {
            S7Type::Bit => 1,
            S7Type::Byte => 1,
            S7Type::Word | S7Type::Int => 2,
            S7Type::DWord | S7Type::DInt | S7Type::Real => 4,
            S7Type::Str(n) => n + 2,
        }
    }

    /// Human-readable S7 address notation for a byte address.
    pub fn format_addr(&self, db: usize, addr: usize) -> String {
        match self {
            S7Type::Bit => format!("DB{db}.DBX{addr}.0"),
            S7Type::Byte => format!("DB{db}.DBB{addr}"),
            S7Type::Word => format!("DB{db}.DBW{addr}"),
            S7Type::DWord => format!("DB{db}.DBD{addr}"),
            S7Type::Int => format!("DB{db}.DBW{addr}"),
            S7Type::DInt => format!("DB{db}.DBD{addr}"),
            S7Type::Real => format!("DB{db}.DBD{addr}"),
            S7Type::Str(_) => format!("DB{db}.DB{addr} [String]"),
        }
    }

    /// Decode `bytes` (already fetched from the store) into a display value
    /// using S7 big-endian conventions.
    pub fn decode(&self, bytes: &[u8]) -> String {
        match self {
            S7Type::Bit => {
                let b = bytes.first().copied().unwrap_or(0);
                let mut parts = Vec::new();
                for bit in (0..8).rev() {
                    parts.push(if b & (1 << bit) != 0 { "1" } else { "0" });
                }
                parts.join("")
            }
            S7Type::Byte => format!("0x{:02X}", bytes.first().copied().unwrap_or(0)),
            S7Type::Word => {
                let v = u16::from_be_bytes([
                    bytes[0],
                    bytes.get(1).copied().unwrap_or(0),
                ]);
                format!("0x{v:04X}")
            }
            S7Type::DWord => {
                let v = u32::from_be_bytes([
                    bytes[0],
                    bytes.get(1).copied().unwrap_or(0),
                    bytes.get(2).copied().unwrap_or(0),
                    bytes.get(3).copied().unwrap_or(0),
                ]);
                format!("0x{v:08X}")
            }
            S7Type::Int => {
                let v = i16::from_be_bytes([bytes[0], bytes.get(1).copied().unwrap_or(0)]);
                format!("{v}")
            }
            S7Type::DInt => {
                let v = i32::from_be_bytes([
                    bytes[0],
                    bytes.get(1).copied().unwrap_or(0),
                    bytes.get(2).copied().unwrap_or(0),
                    bytes.get(3).copied().unwrap_or(0),
                ]);
                format!("{v}")
            }
            S7Type::Real => {
                let v = f32::from_be_bytes([
                    bytes[0],
                    bytes.get(1).copied().unwrap_or(0),
                    bytes.get(2).copied().unwrap_or(0),
                    bytes.get(3).copied().unwrap_or(0),
                ]);
                format!("{v}")
            }
            S7Type::Str(_) => {
                let max_len = bytes.first().copied().unwrap_or(0) as usize;
                let cur_len = bytes.get(1).copied().unwrap_or(0) as usize;
                let n = cur_len.min(max_len).min(bytes.len().saturating_sub(2));
                let s: String = bytes[2..2 + n]
                    .iter()
                    .map(|&b| {
                        if b.is_ascii_graphic() || b == b' ' {
                            b as char
                        } else {
                            '.'
                        }
                    })
                    .collect();
                s
            }
        }
    }
}

/// Default S7Type used when an address has no explicit definition.
impl Default for S7Type {
    fn default() -> Self {
        S7Type::Byte
    }
}

/// Model of one DB page: address-type definitions + editor position.
#[derive(Debug, Clone)]
pub struct DbModel {
    /// Address -> explicit data type definition (S7 types map).
    pub types: BTreeMap<u16, S7Type>,
    /// Selected byte address (0..=1999).
    pub selected: u16,
    /// String length currently configured when defining a String type.
    pub string_len: usize,
}

impl Default for DbModel {
    fn default() -> Self {
        Self {
            types: BTreeMap::new(),
            selected: 0,
            string_len: 10,
        }
    }
}

impl DbModel {
    /// Type covering `addr` (either an exact definition, or a definition
    /// whose range includes the address).
    pub fn type_at(&self, addr: u16) -> Option<S7Type> {
        if let Some(t) = self.types.get(&addr) {
            return Some(*t);
        }
        for (&base, t) in &self.types {
            let len = t.byte_len() as u16;
            if base <= addr && addr < base + len {
                return Some(*t);
            }
        }
        None
    }

    /// Byte length of the type covering `addr` (auto by type; 1 for none).
    pub fn len_at(&self, addr: u16) -> usize {
        match self.type_at(addr) {
            Some(S7Type::Str(n)) => n + 2,
            Some(t) => t.byte_len(),
            None => 1,
        }
    }

    /// The definition range covering `addr`, if any: (group_start, end_excl).
    pub fn group_at(&self, addr: u16) -> Option<(u16, u16)> {
        if let Some(&t) = self.types.get(&addr) {
            let len = match t {
                S7Type::Str(n) => n + 2,
                _ => t.byte_len(),
            };
            return Some((addr, addr.saturating_add(len as u16)));
        }
        for (&base, t) in &self.types {
            let len = match t {
                S7Type::Str(n) => n + 2,
                _ => t.byte_len(),
            } as u16;
            if base <= addr && addr < base + len {
                return Some((base, base + len));
            }
        }
        None
    }

    /// Whether an existing definition already occupies `addr`.
    pub fn definition_at(&self, addr: u16) -> Option<(u16, S7Type)> {
        self.types
            .get(&addr)
            .map(|&t| (addr, t))
    }

    /// Set (or replace) the definition at `addr`; returns the new length.
    pub fn set_type(&mut self, addr: u16, t: S7Type) -> u16 {
        self.types.insert(addr, t);
        t.byte_len() as u16
    }

    /// Remove the definition at `addr` if any.
    pub fn clear_type(&mut self, addr: u16) {
        self.types.remove(&addr);
    }
}

/// One log line shown in the bottom panel.
#[derive(Debug, Clone)]
pub struct LogEntry {
    /// Local wall-clock time, e.g. `14:03:22.517`.
    pub time: String,
    /// Frame direction.
    pub dir: FrameDir,
    /// Classification, e.g. ReadVar / WriteVar / SZL / ...
    pub kind: String,
    /// Extra detail line (may be empty).
    pub detail: String,
    /// Raw frame length in bytes (0 for synthetic entries).
    pub len: usize,
    /// Full raw frame hex dump (uppercase, space separated).
    pub hex: String,
}

/// Bounded log ring buffer (newest first, capped).
#[derive(Default)]
pub struct LogModel {
    entries: Vec<LogEntry>,
    cap: usize,
}

impl LogModel {
    pub fn new(cap: usize) -> Self {
        Self {
            entries: Vec::new(),
            cap,
        }
    }

    pub fn push(&mut self, entry: LogEntry) {
        self.entries.insert(0, entry);
        if self.entries.len() > self.cap {
            self.entries.truncate(self.cap);
        }
    }

    /// Newest-first entries.
    pub fn entries(&self) -> &[LogEntry] {
        &self.entries
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Current local time as `HH:MM:SS.mmm`.
pub fn now_ms() -> String {
    use chrono::{Local, Timelike};
    let now = Local::now();
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        now.hour(),
        now.minute(),
        now.second(),
        now.timestamp_subsec_millis()
    )
}

/// Decode a `FrameLog` (from the server) into a UI `LogEntry` with a
/// wall-clock timestamp.
pub fn frame_log_to_entry(fl: snap7_server::FrameLog) -> LogEntry {
    let hex = fl
        .raw
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    LogEntry {
        time: now_ms(),
        dir: fl.dir,
        kind: fl.kind,
        detail: fl.detail,
        len: fl.raw.len(),
        hex,
    }
}