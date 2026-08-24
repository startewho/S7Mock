//! CPU profiles for the simulated PLC.
//!
//! A profile captures the properties of a real Siemens CPU that are
//! observable through the S7 protocol: the negotiated PDU size, the
//! order code returned by SZL 0x0011, the module type string returned by
//! SZL 0x001C and the CP info returned by SZL 0x0131.

/// The simulated CPU type family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CpuType {
    S71200,
    S71500,
    S7300,
    S7400,
}

impl CpuType {
    /// All supported CPU types, in menu order.
    pub const ALL: [CpuType; 4] = [
        CpuType::S71200,
        CpuType::S71500,
        CpuType::S7300,
        CpuType::S7400,
    ];

    /// Short display label, e.g. "S7-1200".
    pub fn label(&self) -> &'static str {
        match self {
            CpuType::S71200 => "S7-1200",
            CpuType::S71500 => "S7-1500",
            CpuType::S7300 => "S7-300",
            CpuType::S7400 => "S7-400",
        }
    }

    /// CPU ordering code, as shown by Step7 / TIA.
    pub fn order_code(&self) -> &'static str {
        match self {
            CpuType::S71200 => "6ES7 214-1AG40-0XB0",
            CpuType::S71500 => "6ES7 511-1AK00-0AB0",
            CpuType::S7300 => "6ES7 315-2EH14-0AB0",
            CpuType::S7400 => "6ES7 412-2EK06-0AB0",
        }
    }

    /// Module type string returned in SZL 0x001C (32 bytes, padded).
    pub fn module_type(&self) -> &'static str {
        match self {
            CpuType::S71200 => "CPU 1214C DC/DC/DC",
            CpuType::S71500 => "CPU 1511-1 PN",
            CpuType::S7300 => "CPU 315-2 PN/DP",
            CpuType::S7400 => "CPU 412-2 PN",
        }
    }

    /// Max negotiated PDU size in bytes (classic S7Comm).
    pub fn max_pdu(&self) -> u16 {
        match self {
            CpuType::S71200 => 240,
            CpuType::S71500 => 480,
            CpuType::S7300 => 480,
            CpuType::S7400 => 480,
        }
    }

    /// Resolve a CPU type by its display label.
    pub fn from_label(label: &str) -> Option<CpuType> {
        cpu_type_from_label(label)
    }
}

impl Default for CpuType {
    fn default() -> Self {
        CpuType::S71500
    }
}

/// Resolve a CPU type by its display label (used by UI round-trips).
pub fn cpu_type_from_label(label: &str) -> Option<CpuType> {
    CpuType::ALL.iter().copied().find(|c| c.label() == label)
}