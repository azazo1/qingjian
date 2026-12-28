//! 敲键时间记录, 在新段首码到来时固定快速接续状态.

use std::time::{Duration, Instant};

const RAPID_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(in crate::engine) struct KeyTiming {
    last: Option<Instant>,

    pending: Option<bool>,

    pub rapid_start: bool,
}

impl KeyTiming {
    pub fn note_key(&mut self, now: Instant) {
        self.pending = Some(self.last.is_some_and(|last| {
            now.checked_duration_since(last)
                .is_some_and(|elapsed| elapsed < RAPID_INTERVAL)
        }));
        self.last = Some(now);
    }

    pub fn push(&mut self, starts_buffer: bool, now: Instant) {
        // 壳已报告的同一次按键不重复计时; CLI 直接 push 时自行记录.
        if self.pending.is_none() {
            self.note_key(now);
        }
        let rapid = self.pending.take().unwrap_or(false);
        if starts_buffer {
            self.rapid_start = rapid;
        }
    }
}
