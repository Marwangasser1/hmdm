use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::db::QueueRecord;

/// Parses a 24-hour `HH:MM` (or `H:MM`) clock string into minutes since midnight (`0..1440`).
pub fn parse_hh_mm(raw: &str) -> Option<u16> {
    let trimmed = raw.trim();
    let (h_str, m_str) = trimmed.split_once(':')?;
    if h_str.is_empty()
        || h_str.len() > 2
        || m_str.len() != 2
        || !h_str.bytes().all(|b| b.is_ascii_digit())
        || !m_str.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }

    let hours: u16 = h_str.parse().ok()?;
    let minutes: u16 = m_str.parse().ok()?;
    if hours >= 24 || minutes >= 60 {
        return None;
    }
    Some(hours * 60 + minutes)
}

fn day_allowed(days_mask: i64, weekday_bit: u8) -> bool {
    (days_mask & i64::from(weekday_bit)) != 0
}

fn prev_day_bit(weekday_bit: u8) -> u8 {
    if weekday_bit == 1 {
        1 << 6
    } else {
        weekday_bit >> 1
    }
}

/// Evaluates whether a queue's schedule window is active at the given local weekday bit
/// (`1 << 0` = Sunday .. `1 << 6` = Saturday) and minute of day (`0..1440`).
pub fn is_within_schedule_window(weekday_bit: u8, now_minutes: u16, queue: &QueueRecord) -> bool {
    if !queue.schedule_enabled
        || weekday_bit == 0
        || weekday_bit > (1 << 6)
        || !weekday_bit.is_power_of_two()
        || now_minutes >= 1440
    {
        return false;
    }

    let start_raw = queue
        .start_time
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let stop_raw = queue
        .stop_time
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let Some(start_str) = start_raw else {
        return false;
    };
    let Some(start) = parse_hh_mm(start_str) else {
        return false;
    };

    match stop_raw {
        None => day_allowed(queue.days_mask, weekday_bit) && now_minutes >= start,
        Some(stop_str) => {
            let Some(stop) = parse_hh_mm(stop_str) else {
                return false;
            };
            if start < stop {
                day_allowed(queue.days_mask, weekday_bit)
                    && now_minutes >= start
                    && now_minutes < stop
            } else if start > stop {
                (day_allowed(queue.days_mask, weekday_bit) && now_minutes >= start)
                    || (day_allowed(queue.days_mask, prev_day_bit(weekday_bit))
                        && now_minutes < stop)
            } else {
                false
            }
        }
    }
}

/// Returns the current local `(weekday_bit, minutes_since_midnight)` using Win32 `GetLocalTime`.
/// `weekday_bit` uses bit 0 = Sunday (`1 << 0`) through bit 6 = Saturday (`1 << 6`).
pub fn current_local_weekday_bit_and_minutes() -> (u8, u16) {
    // SAFETY: Win32 GetLocalTime writes to an internal stack SYSTEMTIME and has no preconditions.
    let st = unsafe { GetLocalTime() };
    let day = u8::try_from(st.wDayOfWeek.min(6)).unwrap_or(0);
    let weekday_bit = 1u8 << day;
    let minutes = st.wHour.min(23) * 60 + st.wMinute.min(59);
    (weekday_bit, minutes)
}

/// Selects the next queued download IDs to start without exceeding `queue.max_concurrent`.
pub fn select_next_queued_ids(
    queue: &QueueRecord,
    active_in_queue: usize,
    queued_ids: &[i64],
) -> Vec<i64> {
    let max_concurrent = usize::try_from(queue.max_concurrent.max(0)).unwrap_or(0);
    let available = max_concurrent.saturating_sub(active_in_queue);
    queued_ids.iter().copied().take(available).collect()
}
