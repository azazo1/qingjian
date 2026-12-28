//! 首码修复的时间门槛, 候选位置和上屏回归.

use super::timing::KeyTiming;
use crate::engine::{Engine, EngineSession};
use crate::shuangpin::Scheme;
use crate::{Candidate, CandidateKind, CandidateLayout, CustomPhrase, FuzzyRules};
use qingjian_dictionary::Dictionary;
use std::time::{Duration, Instant};

fn engine() -> Engine {
    let dictionary = Dictionary::parse(
        "和\the\t100\n朋友\tpeng you\t100\n出去\tchu qu\t100\n玩\twan\t100\n开发\tkai fa\t100\n",
    )
    .unwrap();
    let mut engine = Engine::new(dictionary);
    engine.set_shuangpin(Some(Scheme::Xiaohe));
    engine
}

fn type_after(engine: &mut Engine, keys: &str, gap_ms: u64) {
    let now = Instant::now();
    engine
        .key_timing
        .note_key(now - Duration::from_millis(gap_ms));
    engine.key_timing.note_key(now);
    for key in keys.chars() {
        engine.push(key);
    }
}

#[test]
fn timing_is_fixed_at_the_first_key_and_uses_a_strict_500ms_boundary() {
    let now = Instant::now();
    for (gap, expected) in [(499, true), (500, false), (501, false)] {
        let mut timing = KeyTiming::default();
        timing.note_key(now);
        timing.note_key(now + Duration::from_millis(gap));
        timing.push(true, now + Duration::from_millis(gap));
        assert_eq!(timing.rapid_start, expected);
        timing.note_key(now + Duration::from_secs(10));
        timing.push(false, now + Duration::from_secs(10));
        assert_eq!(timing.rapid_start, expected);
    }
    let mut timing = KeyTiming::default();
    timing.push(true, now);
    timing.push(false, now + Duration::from_millis(1));
    assert!(!timing.rapid_start);
}

#[test]
fn repairs_the_example_and_leaves_previously_committed_text_alone() {
    let mut engine = engine();
    engine.set_input("h");
    let he = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(engine.commit(&he), "和");
    type_after(&mut engine, "epgyziuquwj", 100);
    let query = engine.query().unwrap();
    assert_eq!(query.text, "epgyziuquwj");
    let repaired = &query.candidates.items[0];
    assert_eq!(repaired.text, "朋友出去玩");
    assert_eq!(engine.commit(repaired), "朋友出去玩");
    assert!(engine.composition().is_empty());
    assert!(
        engine
            .recent_commits
            .last()
            .unwrap()
            .same_input("pengyouchuquwan")
    );
}

#[test]
fn cold_or_slow_input_does_not_become_eligible_from_fast_later_keys() {
    let mut cold = engine();
    for key in "epgyziuquwj".chars() {
        cold.push(key);
    }
    assert!(cold.find_shuangpin_repair().is_none());
    let mut slow = engine();
    type_after(&mut slow, "epgyziuquwj", 500);
    assert!(slow.find_shuangpin_repair().is_none());
}

#[test]
fn requires_an_invalid_pair_not_a_vowel_and_honors_disable() {
    let mut engine = engine();
    type_after(&mut engine, "fkdfa", 100);
    let repaired = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(repaired.text, "开发");
    assert_eq!(engine.commit(&repaired), "开发");
    engine.clear();
    type_after(&mut engine, "kdfa", 100);
    assert!(engine.find_shuangpin_repair().is_none());
    engine.clear();
    engine.set_shuangpin_repair_position(0);
    type_after(&mut engine, "fkdfa", 100);
    assert!(engine.find_shuangpin_repair().is_none());
}

#[test]
fn partial_commit_consumes_the_skipped_key_and_backspace_restores_it() {
    let mut engine = engine();
    type_after(&mut engine, "fkdfabl", 100);
    let repaired = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(repaired.text, "开发");
    assert_eq!(engine.commit(&repaired), "");
    assert_eq!(engine.composition().text(), "bl");
    assert_eq!(engine.pending_text(), "开发");
    assert!(!engine.key_timing.rapid_start);
    assert!(engine.backspace());
    assert_eq!(engine.composition().text(), "fkdfabl");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "开发");
}

#[test]
fn fuzzy_shuangpin_repair_consumes_the_skipped_key_and_matched_syllables() {
    let mut engine = Engine::new(Dictionary::parse("临\tlin\t50\n临港\tlin gang\t100\n").unwrap());
    engine.set_shuangpin(Some(Scheme::Xiaohe));
    engine.set_fuzzy(FuzzyRules {
        in_ing: true,
        ..FuzzyRules::default()
    });
    for (input, word) in [("elk", "临"), ("elkgh", "临港")] {
        type_after(&mut engine, input, 100);
        let query = engine.query().unwrap();
        assert_eq!(engine.commit(&query.candidates.items[0]), word);
    }
}

#[test]
fn position_preserves_other_candidates_and_clamps_to_the_available_end() {
    let mut engine = engine();
    engine
        .set_custom_phrases(vec![CustomPhrase {
            code: "fkdfa".into(),
            text: "固定短语".into(),
            position: 1,
            enabled: true,
        }])
        .unwrap();
    type_after(&mut engine, "fkdfa", 100);
    for position in [1, 2, 5] {
        engine.set_shuangpin_repair_position(position);
        let layout = CandidateLayout::new(engine.query().unwrap().candidates.items, 5);
        assert_eq!(layout.len(), 2);
        assert_eq!(layout.candidate(0).unwrap().text, "固定短语");
        assert_eq!(layout.candidate(1).unwrap().text, "开发");
    }
    let query = engine.query().unwrap();
    assert_eq!(engine.commit(&query.candidates.items[0]), "固定短语");
    assert!(engine.composition().is_empty());
}

#[test]
fn repair_position_skips_fixed_cells_without_counting_them_twice() {
    let mut engine = engine();
    type_after(&mut engine, "fkdfa", 100);
    let original = Candidate {
        text: "原候选".into(),
        kind: CandidateKind::Chinese,
        syllables: vec![],
        reading: None,
        translation: None,
        aux_code: None,
    };
    for (position, expected) in [(1, 0), (2, 3), (3, 3), (4, 3), (5, 4)] {
        engine.set_shuangpin_repair_position(position);
        let repair = engine.find_shuangpin_repair().unwrap();
        let mut items = vec![original.clone(); 6];
        items.extend([2, 3].map(|position| Candidate {
            kind: CandidateKind::Custom(position),
            ..original.clone()
        }));
        engine.insert_repair_candidate(&mut items, repair);
        let layout = CandidateLayout::new(items, 5);
        assert_eq!(layout.candidate(expected).unwrap().text, "开发");
        for index in [1, 2] {
            assert_eq!(
                layout.candidate(index).unwrap().kind,
                CandidateKind::Custom(index + 1)
            );
        }
    }
}

#[test]
fn cold_set_input_and_other_sessions_do_not_inherit_eligibility() {
    let mut engine = engine();
    type_after(&mut engine, "fkdfa", 100);
    assert!(engine.find_shuangpin_repair().is_some());
    let mut session = EngineSession::default();
    engine.swap_session(&mut session);
    for key in "fkdfa".chars() {
        engine.push(key);
    }
    assert!(engine.find_shuangpin_repair().is_none());
    engine.swap_session(&mut session);
    assert!(engine.find_shuangpin_repair().is_some());
    engine.set_input("fkdfa");
    assert!(engine.find_shuangpin_repair().is_none());
}
