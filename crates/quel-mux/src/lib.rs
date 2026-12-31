pub mod acp;
pub mod governor;
pub mod pool;
pub mod ringbuf;
pub mod status;

use serde::{Deserialize, Serialize};
use std::io::{self, Write};

pub use acp::{AcpCapabilities, AcpClient, AcpMcpServer, TransportKind, resolve_cli_transport};
pub use governor::{
    CgroupCaps, HeavyCmdSemaphore, MemoryPressure, MemorySnapshot, MemorySource, PressureBand,
    PressureHysteresis, PressureHysteresisConfig, ProcessTreeMemory, ProcessTreesAccounting,
    SamplingGate, SamplingPermit, SleepInhibitor, kill_process_group, process_tree_accounting,
    process_tree_mem_mib, process_trees_accounting, process_trees_mem_mib, read_pid_start_time,
    read_self_and_children_rss, reclaim_scope_memory, terminate_process_group,
};
pub use pool::{HotAcquireResult, PoolSnapshot, WorkerEntry, WorkerPool, WorkerTier};
pub use ringbuf::{MAX_RING_BYTES, RingBuf64K};
pub use status::OmarchyStatus;

/// Terminal state notification emitted via OSC 7501.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Osc7501State {
    Idle,
    Running { bot: String, task: String },
    NeedsApproval { count: usize },
    Done { summary: String },
}

impl Osc7501State {
    /// Format as an OSC 7501 escape sequence (`ESC ] 7501 ; <json> BEL`).
    pub fn to_escape_sequence(&self) -> String {
        let payload = serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string());
        format!("\x1b]7501;{payload}\x07")
    }

    /// Emit the OSC 7501 sequence to the provided writer.
    pub fn emit<W: Write>(&self, writer: &mut W) -> io::Result<()> {
        writer.write_all(self.to_escape_sequence().as_bytes())?;
        writer.flush()
    }
}

/// Snapshot of a managed PTY session (mocked or backed by herdrdev/herdr).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PtySessionSnapshot {
    pub session_id: String,
    pub bot_handle: String,
    pub runtime: String,
    pub cwd: String,
    pub pid: u32,
    pub rss_mib: f32,
    pub status: String,
    pub lines: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc_7501_formats_valid_sequence() {
        let seq = Osc7501State::NeedsApproval { count: 2 }.to_escape_sequence();
        assert!(seq.starts_with("\x1b]7501;"));
        assert!(seq.ends_with('\x07'));
        assert!(seq.contains("needs_approval"));
        assert!(seq.contains("\"count\":2"));
    }
}
