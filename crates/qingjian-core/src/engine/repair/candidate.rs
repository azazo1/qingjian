//! 修复候选的来源记录, 避免普通候选错误消费被跳过的首码.

use crate::candidate::Candidate;
use crate::engine::Timings;
use crate::shuangpin::Decoded;

pub(in crate::engine) struct RepairCandidate {
    pub scope: String,

    pub candidate: Candidate,

    pub decoded: Decoded,

    pub timings: Timings,
}

impl RepairCandidate {
    pub fn matches(&self, scope: &str, candidate: &Candidate) -> bool {
        self.scope == scope
            && self.candidate.text == candidate.text
            && self.candidate.kind == candidate.kind
            && self.candidate.syllables == candidate.syllables
    }
}
