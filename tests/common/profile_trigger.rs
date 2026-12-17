use super::Trigger;

#[test]
fn the_next_identified_app_can_apply_its_profile_after_a_manual_change() {
    let mut trigger = Trigger::default();
    assert_eq!(trigger.change(Some("music".into())), Some("music"));
    trigger.manual();
    assert_eq!(trigger.change(Some("game".into())), Some("game"));
    assert_eq!(trigger.change(Some("game".into())), None);
    assert_eq!(trigger.change(None), None);
    assert_eq!(trigger.change(Some("game".into())), None);
}

#[test]
fn observing_the_same_app_first_does_not_change_the_next_rule() {
    let mut trigger = Trigger::default();
    assert_eq!(trigger.change(Some("music".into())), Some("music"));
    trigger.manual();
    assert_eq!(trigger.change(Some("music".into())), None);
    assert_eq!(trigger.change(Some("game".into())), Some("game"));
}

#[test]
fn idle_polls_preserve_manual_choice_until_the_first_identified_app() {
    let mut trigger = Trigger::default();
    trigger.manual();
    assert_eq!(trigger.change(None), None);
    assert_eq!(trigger.change(None), None);
    assert_eq!(trigger.change(Some("music".into())), None);
    assert_eq!(trigger.change(Some("music".into())), None);
    assert_eq!(trigger.change(Some("game".into())), Some("game"));
}
