//! 双拼首码修复: 快速接续输入且首对码不合法时, 额外提供一条跳过首码的候选.

mod candidate;
mod timing;

#[cfg(test)]
mod tests;

pub(super) use candidate::RepairCandidate;
pub(super) use timing::KeyTiming;

use super::Engine;
use crate::candidate::{Candidate, CandidateKind};
use crate::shuangpin::Decoded;
use std::time::Instant;

impl Engine {
    /// 壳在每次按键按下时调用一次, 包括选词键; 抬键和轮询不调用.
    pub fn note_key_event(&mut self) {
        self.key_timing.note_key(Instant::now());
    }

    /// 0 关闭; 其余为从 1 开始的位置, 由壳结合每页候选数限制上限.
    pub fn set_shuangpin_repair_position(&mut self, position: usize) {
        self.shuangpin_repair_position = position.min(5);
        *self.repair_candidate.borrow_mut() = None;
    }

    pub(super) fn find_shuangpin_repair(&self) -> Option<RepairCandidate> {
        let scheme = self.shuangpin?;
        if self.shuangpin_repair_position == 0
            || !self.key_timing.rapid_start
            || !self.phonetic
            || self.english_mode
            || self.zhuyin
            || self.raw_mode()
            || self.expression_mode()
            || self.question_mode()
        {
            return None;
        }
        let keys = self.composition.scope();
        let mut chars = keys.chars();
        let first = chars.next()?;
        let second = chars.next()?;
        if !scheme.is_key(first)
            || !scheme.is_key(second)
            || scheme.syllable(first, second).is_some()
        {
            return None;
        }
        let remaining = &keys[first.len_utf8()..];
        let decoded = scheme.decode(remaining);
        decoded.segmentation()?;
        let query = self
            .query_phonetic(remaining, String::new(), Instant::now())
            .ok()?;
        let candidate = query.candidates.items.into_iter().find(|candidate| {
            matches!(
                candidate.kind,
                CandidateKind::Chinese | CandidateKind::Sentence
            ) && !candidate.syllables.is_empty()
        })?;
        Some(RepairCandidate {
            scope: keys.to_owned(),
            candidate,
            decoded,
            timings: query.timings,
        })
    }

    pub(super) fn insert_repair_candidate(
        &self,
        items: &mut Vec<Candidate>,
        repair: RepairCandidate,
    ) {
        let target = self.shuangpin_repair_position;
        // 布局会把自定义短语放回固定格, 因此按目标之前的普通格数插入, 冲突时自动顺延.
        let fixed_before = items.iter().filter(|candidate| {
            matches!(candidate.kind, CandidateKind::Custom(position) if position < target)
        }).count();
        let normal_before = (target - 1).saturating_sub(fixed_before);
        let index = items
            .iter()
            .enumerate()
            .filter(|(_, candidate)| !matches!(candidate.kind, CandidateKind::Custom(_)))
            .nth(normal_before)
            .map_or(items.len(), |(index, _)| index);
        items.insert(index, repair.candidate.clone());
        *self.repair_candidate.borrow_mut() = Some(repair);
    }

    pub(super) fn repaired_decoding(&self, candidate: &Candidate) -> Option<Decoded> {
        self.repair_candidate
            .borrow()
            .as_ref()
            .filter(|repair| repair.matches(self.composition.scope(), candidate))
            .map(|repair| repair.decoded.clone())
    }
}
