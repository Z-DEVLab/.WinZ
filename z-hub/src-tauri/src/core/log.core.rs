use serde::Serialize;
use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

pub const LOG_CAPACITY: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HubLogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubLogEntry {
    pub seq: u64,
    pub timestamp_ms: u64,
    pub level: HubLogLevel,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct LogBuffer {
    entries: VecDeque<HubLogEntry>,
    next_seq: u64,
}

impl LogBuffer {
    pub fn push(&mut self, level: HubLogLevel, message: String) -> HubLogEntry {
        let entry = HubLogEntry {
            seq: self.next_seq,
            timestamp_ms: now_ms(),
            level,
            message,
        };
        self.next_seq += 1;
        if self.entries.len() == LOG_CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(entry.clone());
        entry
    }

    pub fn snapshot(&self) -> Vec<HubLogEntry> {
        self.entries.iter().cloned().collect()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| u64::try_from(elapsed.as_millis()).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_oldest_entries_beyond_capacity() {
        let mut log = LogBuffer::default();
        for index in 0..LOG_CAPACITY + 5 {
            log.push(HubLogLevel::Info, index.to_string());
        }
        let entries = log.snapshot();
        assert_eq!(entries.len(), LOG_CAPACITY);
        assert_eq!(entries[0].seq, 5);
        assert_eq!(entries[LOG_CAPACITY - 1].seq, (LOG_CAPACITY + 4) as u64);
    }
}
