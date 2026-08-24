pub mod cpu_profile;
pub mod dispatch;
pub mod error;
pub mod handshake;
pub mod server;
pub mod store;

pub use cpu_profile::{CpuType, cpu_type_from_label};
pub use dispatch::dispatch_loop;
pub use error::Error;
pub use handshake::server_handshake;
pub use server::{S7Server, ServerConfig};
pub use store::{CpuState, DataStore, EventInfo};
pub use store::area;

use std::sync::Arc;

/// Direction of a captured raw TPKT frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameDir {
    /// Frame received from a client (a request).
    In,
    /// Frame sent to a client (a response).
    Out,
}

impl FrameDir {
    pub fn as_str(&self) -> &'static str {
        match self {
            FrameDir::In => "IN",
            FrameDir::Out => "OUT",
        }
    }
}

/// A raw TPKT frame captured by the server together with a human-readable
/// decode summary, used for the UI log panel.
#[derive(Debug, Clone)]
pub struct FrameLog {
    pub dir: FrameDir,
    /// Complete TPKT frame bytes (header + COTP + S7 payload).
    pub raw: Vec<u8>,
    /// Short human-readable classification, e.g. "ReadVar", "WriteVar",
    /// "Negotiate", "ConnectRequest", "SZL", "Clock", "PLC-Control", ...
    pub kind: String,
    /// Optional detail line, e.g. "DB1 @0 +4B".
    pub detail: String,
}

/// Sink receiving every captured frame. `Send + Sync` so it can be invoked
/// from the tokio serve tasks and delivered to the UI thread.
pub type FrameSink = Arc<dyn Fn(FrameLog) + Send + Sync + 'static>;

/// Build a console-friendly hex dump of `bytes` (uppercase, space-separated).
pub fn hex_dump(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}