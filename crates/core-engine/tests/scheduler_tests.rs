use core_engine::db::QueueRecord;
use core_engine::power::{execute_system_power_action, PostAction};
use core_engine::scheduler::{
    current_local_weekday_bit_and_minutes, is_within_schedule_window, parse_hh_mm,
    select_next_queued_ids,
};

fn sample_queue(
    schedule_enabled: bool,
    start_time: Option<&str>,
    stop_time: Option<&str>,
    days_mask: i64,
    max_concurrent: i64,
) -> QueueRecord {
    QueueRecord {
        id: "main".to_string(),
        name: "Main Queue".to_string(),
        max_concurrent,
        schedule_enabled,
        start_time: start_time.map(str::to_string),
        stop_time: stop_time.map(str::to_string),
        post_action: None,
        days_mask,
        retry_count: 3,
        move_failed_to_end: true,
    }
}

#[test]
fn parse_hh_mm_accepts_valid_and_rejects_invalid() {
    assert_eq!(parse_hh_mm("00:00"), Some(0));
    assert_eq!(parse_hh_mm("09:05"), Some(9 * 60 + 5));
    assert_eq!(parse_hh_mm("9:05"), Some(9 * 60 + 5));
    assert_eq!(parse_hh_mm(" 23:59 "), Some(23 * 60 + 59));

    assert_eq!(parse_hh_mm(""), None);
    assert_eq!(parse_hh_mm("24:00"), None);
    assert_eq!(parse_hh_mm("12:60"), None);
    assert_eq!(parse_hh_mm("09:5"), None);
    assert_eq!(parse_hh_mm("09:05:00"), None);
    assert_eq!(parse_hh_mm("-1:00"), None);
    assert_eq!(parse_hh_mm("ab:cd"), None);
}

#[test]
fn schedule_window_disabled_always_false() {
    let q = sample_queue(false, Some("00:00"), Some("23:59"), 127, 3);
    assert!(!is_within_schedule_window(1 << 1, 12 * 60, &q));
}

#[test]
fn schedule_window_normal_daytime_and_weekday_mask() {
    // Mon (bit 1) + Wed (bit 3)
    let mask = (1 << 1) | (1 << 3);
    let q = sample_queue(true, Some("09:00"), Some("17:00"), mask, 3);

    assert!(!is_within_schedule_window(1 << 1, 8 * 60 + 59, &q));
    assert!(is_within_schedule_window(1 << 1, 9 * 60, &q));
    assert!(is_within_schedule_window(1 << 1, 16 * 60 + 59, &q));
    assert!(!is_within_schedule_window(1 << 1, 17 * 60, &q));

    // Tuesday (bit 2) is not in mask
    assert!(!is_within_schedule_window(1 << 2, 12 * 60, &q));
    // Wednesday (bit 3) is in mask
    assert!(is_within_schedule_window(1 << 3, 12 * 60, &q));
}

#[test]
fn schedule_window_overnight_and_day_wraparound() {
    // Only Friday (bit 5) enabled, 23:00 -> 06:00
    let fri_only = 1 << 5;
    let q_fri = sample_queue(true, Some("23:00"), Some("06:00"), fri_only, 3);

    assert!(!is_within_schedule_window(1 << 5, 22 * 60 + 59, &q_fri));
    assert!(is_within_schedule_window(1 << 5, 23 * 60, &q_fri));
    assert!(is_within_schedule_window(1 << 5, 23 * 60 + 59, &q_fri));
    // Saturday early morning belongs to Friday's overnight window
    assert!(is_within_schedule_window(1 << 6, 0, &q_fri));
    assert!(is_within_schedule_window(1 << 6, 5 * 60 + 59, &q_fri));
    assert!(!is_within_schedule_window(1 << 6, 6 * 60, &q_fri));
    // Saturday night is NOT enabled
    assert!(!is_within_schedule_window(1 << 6, 23 * 60 + 30, &q_fri));
    // Friday early morning does NOT match because Thursday isn't in mask
    assert!(!is_within_schedule_window(1 << 5, 2 * 60, &q_fri));

    // Wraparound: Saturday (bit 6) overnight into Sunday (bit 0)
    let sat_only = 1 << 6;
    let q_sat = sample_queue(true, Some("22:30"), Some("04:00"), sat_only, 3);
    assert!(is_within_schedule_window(1 << 6, 22 * 60 + 30, &q_sat));
    assert!(is_within_schedule_window(1 << 0, 3 * 60 + 59, &q_sat));
    assert!(!is_within_schedule_window(1 << 0, 4 * 60, &q_sat));
    assert!(!is_within_schedule_window(1 << 1, 2 * 60, &q_sat));
}

#[test]
fn schedule_window_start_only() {
    let q = sample_queue(true, Some("10:30"), None, 1 << 2, 3);
    assert!(!is_within_schedule_window(1 << 2, 10 * 60 + 29, &q));
    assert!(is_within_schedule_window(1 << 2, 10 * 60 + 30, &q));
    assert!(is_within_schedule_window(1 << 2, 23 * 60 + 59, &q));
    assert!(!is_within_schedule_window(1 << 3, 12 * 60, &q));
}

#[test]
fn current_local_weekday_and_minutes_are_in_valid_range() {
    let (weekday_bit, minutes) = current_local_weekday_bit_and_minutes();
    assert!(weekday_bit.is_power_of_two());
    assert!((1..=64).contains(&weekday_bit));
    assert!(minutes < 1440);
}

#[test]
fn select_next_queued_ids_respects_max_concurrent() {
    let q = sample_queue(false, None, None, 127, 3);
    assert_eq!(
        select_next_queued_ids(&q, 0, &[10, 20, 30, 40]),
        vec![10, 20, 30]
    );
    assert_eq!(select_next_queued_ids(&q, 2, &[10, 20, 30]), vec![10]);
    assert!(select_next_queued_ids(&q, 3, &[10, 20]).is_empty());
    assert!(select_next_queued_ids(&q, 5, &[10]).is_empty());

    let q_zero = sample_queue(false, None, None, 127, 0);
    assert!(select_next_queued_ids(&q_zero, 0, &[10, 20]).is_empty());
}

#[test]
fn post_action_roundtrip_and_non_power_actions() {
    let all = [
        (PostAction::None, "none"),
        (PostAction::OpenFile, "open_file"),
        (PostAction::OpenFolder, "open_folder"),
        (PostAction::Lock, "lock"),
        (PostAction::Sleep, "sleep"),
        (PostAction::Hibernate, "hibernate"),
        (PostAction::Shutdown, "shutdown"),
    ];

    for (variant, expected_str) in all {
        assert_eq!(variant.as_str(), expected_str);
        assert_eq!(PostAction::from_str_opt(Some(expected_str)), variant);
        let json = serde_json::to_string(&variant).expect("serialize");
        assert_eq!(json, format!("\"{expected_str}\""));
        let decoded: PostAction = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded, variant);
    }

    assert_eq!(PostAction::from_str_opt(None), PostAction::None);
    assert_eq!(PostAction::from_str_opt(Some("")), PostAction::None);
    assert_eq!(
        PostAction::from_str_opt(Some(" SHUTDOWN ")),
        PostAction::Shutdown
    );
    assert_eq!(
        PostAction::from_str_opt(Some("unknown_action")),
        PostAction::None
    );

    assert!(execute_system_power_action(PostAction::None, 30).is_ok());
    assert!(execute_system_power_action(PostAction::OpenFile, 30).is_ok());
    assert!(execute_system_power_action(PostAction::OpenFolder, 30).is_ok());
}
