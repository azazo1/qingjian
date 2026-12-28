//! 首码修复在协议按键和候选上屏之间的闭环.

use super::support::{
    KeyEvent, KeyOutcome, RouterConfig, Scheme, ShuangpinScheme, candidate_texts, press,
    router_with, type_letters,
};

#[test]
fn shuangpin_repair_requires_recent_keydown_and_commits_without_the_prefix() {
    let mut router = router_with(RouterConfig {
        scheme: Scheme::Shuangpin(ShuangpinScheme::Xiaohe),
        ..RouterConfig::default()
    });
    let (_, _, cold) = type_letters(&mut router, "fkdfa");
    assert!(!candidate_texts(&cold).contains(&"开发"));
    press(&mut router, KeyEvent::new(0x1B, None, Default::default()));
    // 空格透传也记录时间, 不要求前面上屏过文字.
    press(
        &mut router,
        KeyEvent::new(0x20, Some(' '), Default::default()),
    );
    let (_, _, rapid) = type_letters(&mut router, "fkdfa");
    assert_eq!(candidate_texts(&rapid)[0], "开发");
    let (outcome, commit, frame) = press(
        &mut router,
        KeyEvent::new(0x20, Some(' '), Default::default()),
    );
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert_eq!(commit.as_deref(), Some("开发"));
    assert!(frame.is_empty());
}
