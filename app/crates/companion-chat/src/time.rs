//! Turn labels: "14:03" today, "Nov 6, 14:03" otherwise.
//! Local time is passed as an offset east of UTC, so no time library is needed.

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// (year, month 1–12, day) from days since 1970-01-01 (Howard Hinnant's algorithm).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}

pub fn turn_label(ts_ms: u64, now_ms: u64, utc_offset_min: i64) -> String {
    let local = |ms: u64| ms as i64 + utc_offset_min * 60_000;
    let (t, n) = (local(ts_ms), local(now_ms));
    let day = |ms: i64| ms.div_euclid(86_400_000);
    let mins = t.rem_euclid(86_400_000) / 60_000;
    let time = format!("{:02}:{:02}", mins / 60, mins % 60);
    if day(t) == day(n) {
        return time;
    }
    let (_, m, d) = civil(day(t));
    format!("{} {d}, {time}", MONTHS[m as usize - 1])
}

/// How long something has gone on, for a line of text: "under a minute", "4 min", "1 h 5 min".
pub fn span(ms: u64) -> String {
    let mins = ms / 60_000;
    match mins {
        0 => "under a minute".into(),
        m if m < 60 => format!("{m} min"),
        m if m % 60 == 0 => format!("{} h", m / 60),
        m => format!("{} h {} min", m / 60, m % 60),
    }
}

/// This machine's current offset from UTC in minutes (macOS/Linux `localtime_r`).
pub fn local_utc_offset_min() -> i64 {
    #[repr(C)]
    struct Tm {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
        tm_mday: i32,
        tm_mon: i32,
        tm_year: i32,
        tm_wday: i32,
        tm_yday: i32,
        tm_isdst: i32,
        tm_gmtoff: std::os::raw::c_long,
        tm_zone: *const std::os::raw::c_char,
    }
    unsafe extern "C" {
        fn time(t: *mut i64) -> i64;
        fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    }
    // SAFETY: both calls only write to the buffers we pass.
    unsafe {
        let now = time(std::ptr::null_mut());
        let mut tm: Tm = std::mem::zeroed();
        if localtime_r(&now, &mut tm).is_null() {
            return 0;
        }
        tm.tm_gmtoff as i64 / 60
    }
}

/// Full local calendar timestamp using the offset that applied at the event (including DST).
pub fn full_local_label(ts_ms: u64) -> String {
    #[repr(C)]
    struct Tm {
        sec: i32,
        min: i32,
        hour: i32,
        day: i32,
        month: i32,
        year: i32,
        weekday: i32,
        yearday: i32,
        dst: i32,
        offset: std::os::raw::c_long,
        zone: *const std::os::raw::c_char,
    }
    unsafe extern "C" {
        fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    }
    let seconds = (ts_ms / 1000) as i64;
    // SAFETY: POSIX localtime_r writes only to our correctly laid-out tm structure.
    unsafe {
        let mut tm: Tm = std::mem::zeroed();
        if localtime_r(&seconds, &mut tm).is_null() {
            return "Not recorded".into();
        }
        format!("{:04}-{:02}-{:02} {:02}:{:02}", tm.year + 1900, tm.month + 1, tm.day, tm.hour, tm.min)
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn spans_read_in_minutes_and_hours() {
        assert_eq!(span(59_999), "under a minute");
        assert_eq!(span(4 * 60_000 + 30_000), "4 min");
        assert_eq!(span(60 * 60_000), "1 h");
        assert_eq!(span(65 * 60_000), "1 h 5 min");
    }

    use super::*;

    #[test]
    fn offsets_shift_the_day() {
        let now = 1_794_249_000_000; // 2026-11-09 18:30 UTC
        assert_eq!(turn_label(now, now, 0), "18:30");
        assert_eq!(turn_label(now, now, 330), "00:00"); // +05:30
        // 23:30 UTC on the 8th is the 9th in UTC+2: same day as now there.
        assert_eq!(turn_label(1_794_180_600_000, now, 120), "01:30");
        assert_eq!(turn_label(1_794_180_600_000, now, 0), "Nov 8, 23:30");
    }
}
