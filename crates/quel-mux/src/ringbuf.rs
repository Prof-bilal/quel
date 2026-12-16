use std::collections::VecDeque;

/// Hard 64 KiB cap per PTY / command stream so runaway output can never OOM an 8 GB host.
pub const MAX_RING_BYTES: usize = 65_536;

#[derive(Debug, Clone)]
pub struct RingBuf64K {
    buf: VecDeque<u8>,
    capacity: usize,
    total_bytes_seen: u64,
    dropped_bytes: u64,
}

impl Default for RingBuf64K {
    fn default() -> Self {
        Self::new(MAX_RING_BYTES)
    }
}

impl RingBuf64K {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.clamp(256, MAX_RING_BYTES);
        Self {
            buf: VecDeque::with_capacity(cap.min(4096)),
            capacity: cap,
            total_bytes_seen: 0,
            dropped_bytes: 0,
        }
    }

    pub fn push(&mut self, data: &[u8]) {
        self.total_bytes_seen = self.total_bytes_seen.saturating_add(data.len() as u64);
        if data.len() >= self.capacity {
            let overflow = (self.buf.len() + data.len() - self.capacity) as u64;
            self.dropped_bytes = self.dropped_bytes.saturating_add(overflow);
            self.buf.clear();
            let tail = &data[data.len() - self.capacity..];
            self.buf.extend(tail.iter().copied());
            return;
        }
        let needed = self.buf.len() + data.len();
        if needed > self.capacity {
            let to_drop = needed - self.capacity;
            self.buf.drain(..to_drop);
            self.dropped_bytes = self.dropped_bytes.saturating_add(to_drop as u64);
        }
        self.buf.extend(data.iter().copied());
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn total_bytes_seen(&self) -> u64 {
        self.total_bytes_seen
    }

    pub fn dropped_bytes(&self) -> u64 {
        self.dropped_bytes
    }

    /// Convert current buffer to a valid UTF-8 string, advancing up to 3 bytes past
    /// any split multi-byte UTF-8 character at the truncation boundary.
    pub fn to_utf8_string(&self) -> String {
        let mut bytes: Vec<u8> = self.buf.iter().copied().collect();
        let mut start = 0;
        while start < bytes.len() && start < 4 && (bytes[start] & 0b1100_0000) == 0b1000_0000 {
            start += 1;
        }
        if start > 0 {
            bytes.drain(..start);
        }
        let body = String::from_utf8_lossy(&bytes).into_owned();
        if self.dropped_bytes > 0 {
            format!("[... truncated {} bytes ...]\n{body}", self.dropped_bytes)
        } else {
            body
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_64k_hard_cap_and_utf8_boundary() {
        let mut ring = RingBuf64K::new(512);
        let chunk = "🦀".repeat(200); // 800 bytes
        ring.push(chunk.as_bytes());
        assert_eq!(ring.len(), 512);
        assert!(ring.dropped_bytes() > 0);
        let s = ring.to_utf8_string();
        assert!(s.starts_with("[... truncated"));
        assert!(s.contains('🦀'));
    }
}
