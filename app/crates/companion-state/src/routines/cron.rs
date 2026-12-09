#[derive(Debug)]
pub struct Cron {
    fields: Vec<Vec<u32>>,
    any_day: bool,
    any_weekday: bool,
}

impl Cron {
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = match text.trim() {
            "@yearly" | "@annually" => "0 0 1 1 *",
            "@monthly" => "0 0 1 * *",
            "@weekly" => "0 0 * * 0",
            "@daily" | "@midnight" => "0 0 * * *",
            "@hourly" => "0 * * * *",
            other => other,
        };
        let parts: Vec<_> = text.split_whitespace().collect();
        if parts.len() != 5 {
            return Err("Use five cron fields: minute hour day-of-month month weekday.".into());
        }
        let bounds = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 7)];
        let mut fields = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let (min, max) = bounds[index];
            let number = |word: &str| -> Result<u32, String> {
                let names: &[&str] = match index {
                    3 => &["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"],
                    4 => &["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"],
                    _ => &[],
                };
                let value = names
                    .iter()
                    .position(|name| name.eq_ignore_ascii_case(word))
                    .map(|position| position as u32 + min)
                    .or_else(|| word.parse::<u32>().ok())
                    .ok_or_else(|| format!("Invalid cron value: {word}"))?;
                if value < min || value > max {
                    return Err(format!("Cron field {} needs {min}–{max}.", index + 1));
                }
                Ok(value)
            };
            let mut values = Vec::new();
            for entry in part.split(',') {
                let (range, step) = match entry.split_once('/') {
                    Some((range, step)) => (
                        range,
                        step.parse::<u32>()
                            .ok()
                            .filter(|value| *value > 0 && *value <= max + 1)
                            .ok_or("A cron step must be positive and within its field.")?,
                    ),
                    None => (entry, 1),
                };
                let (start, end) = if range == "*" {
                    (min, max)
                } else if let Some((start, end)) = range.split_once('-') {
                    (number(start)?, number(end)?)
                } else {
                    let start = number(range)?;
                    (start, if entry.contains('/') { max } else { start })
                };
                if start > end {
                    return Err("Cron ranges must run from low to high.".into());
                }
                values.extend((start..=end).step_by(step as usize).map(|value| if index == 4 { value % 7 } else { value }));
            }
            values.sort_unstable();
            values.dedup();
            fields.push(values);
        }
        Ok(Self { fields, any_day: parts[2].starts_with('*'), any_weekday: parts[4].starts_with('*') })
    }

    pub fn occurrence(&self, now: u64, offset: i32, forward: bool) -> Option<u64> {
        self.occurrence_with(now, offset, forward, |local| vec![local - i64::from(offset) * 60_000])
    }

    pub fn occurrence_local(&self, now: u64, forward: bool) -> Option<u64> {
        use chrono::{Local, LocalResult, TimeZone, Utc};
        let current = Local.timestamp_millis_opt(now as i64).single()?;
        self.occurrence_with(now, current.offset().local_minus_utc() / 60, forward, |local| {
            let Some(date) = Utc.timestamp_millis_opt(local).single() else { return vec![] };
            match Local.from_local_datetime(&date.naive_utc()) {
                LocalResult::Single(at) => vec![at.timestamp_millis()],
                LocalResult::Ambiguous(first, second) => vec![first.timestamp_millis(), second.timestamp_millis()],
                LocalResult::None => vec![],
            }
        })
    }

    fn occurrence_with(&self, now: u64, offset: i32, forward: bool, resolve: impl Fn(i64) -> Vec<i64>) -> Option<u64> {
        let local = now as i64 + i64::from(offset) * 60_000;
        let today = local.div_euclid(super::DAY_MS as i64);
        for distance in 0..=366 * 8 {
            let day = today + if forward { distance } else { -distance };
            let (month, month_day) = calendar(day);
            if !self.fields[3].contains(&month) {
                continue;
            }
            let day_matches = self.fields[2].contains(&month_day);
            let weekday_matches = self.fields[4].contains(&((day + 4).rem_euclid(7) as u32));
            if !(if self.any_day || self.any_weekday { day_matches && weekday_matches } else { day_matches || weekday_matches }) {
                continue;
            }
            let mut found = None;
            for hour in &self.fields[1] {
                for minute in &self.fields[0] {
                    let local = day * super::DAY_MS as i64 + i64::from(hour * 60 + minute) * 60_000;
                    for at in resolve(local) {
                        if at < 0 {
                            continue;
                        }
                        let at = at as u64;
                        if forward && at > now {
                            found = Some(found.map_or(at, |prior: u64| prior.min(at)));
                        }
                        if !forward && at <= now {
                            found = Some(found.map_or(at, |prior: u64| prior.max(at)));
                        }
                    }
                }
            }
            if found.is_some() {
                return found;
            }
        }
        None
    }
}

fn calendar(day: i64) -> (u32, u32) {
    let shifted = day + 719468;
    let era = shifted.div_euclid(146097);
    let era_day = shifted - era * 146097;
    let year = (era_day - era_day / 1460 + era_day / 36524 - era_day / 146096) / 365;
    let year_day = era_day - (365 * year + year / 4 - year / 100);
    let month_index = (5 * year_day + 2) / 153;
    let month_day = year_day - (153 * month_index + 2) / 5 + 1;
    let month = month_index + if month_index < 10 { 3 } else { -9 };
    (month as u32, month_day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    const MONDAY: u64 = 1_764_547_200_000;
    #[test]
    fn steps_lists_names_and_multiple_occurrences() {
        let cron = Cron::parse("*/15 9-17 * JAN,DEC MON-FRI").unwrap();
        let first = MONDAY + 9 * 3_600_000;
        assert_eq!(cron.occurrence(MONDAY, 0, true), Some(first));
        assert_eq!(cron.occurrence(first, 0, true), Some(first + 900_000));
        assert_eq!(cron.occurrence(first + 999_999, 0, false), Some(first + 900_000));
    }
    #[test]
    fn month_days_use_cron_or_rule_and_leap_years() {
        let cron = Cron::parse("0 0 2 * MON").unwrap();
        assert_eq!(cron.occurrence(MONDAY - 1, 0, true), Some(MONDAY));
        assert_eq!(cron.occurrence(MONDAY, 0, true), Some(MONDAY + super::super::DAY_MS));
        let leap = Cron::parse("0 0 29 FEB *").unwrap().occurrence(MONDAY, 0, true).unwrap();
        assert_eq!(calendar((leap / super::super::DAY_MS) as i64), (2, 29));
        assert!(Cron::parse("0 0 31 FEB *").unwrap().occurrence(MONDAY, 0, true).is_none());
    }
    #[test]
    fn invalid_expressions_and_macros() {
        for text in ["* * *", "60 * * * *", "*/0 * * * *", "0 4-2 * * *", "0 0 * * FUNDAY", "0 0 * * 8"] {
            assert!(Cron::parse(text).is_err(), "{text}");
        }
        assert_eq!(Cron::parse("@hourly").unwrap().occurrence(MONDAY, 0, true), Some(MONDAY + 3_600_000));
    }

    #[test]
    fn missing_and_repeated_local_minutes_resolve_in_timestamp_order() {
        let cron = Cron::parse("15,30 1 * * *").unwrap();
        let hour = 3_600_000;
        let first = MONDAY + hour + 15 * 60_000;
        let repeated = |local: i64| vec![local, local + hour as i64];
        assert_eq!(cron.occurrence_with(first, 0, true, repeated), Some(MONDAY + hour + 30 * 60_000));
        assert_eq!(cron.occurrence_with(MONDAY + hour + 30 * 60_000, 0, true, repeated), Some(first + hour));
        let missing =
            |local: i64| if local >= MONDAY as i64 && local < (MONDAY + super::super::DAY_MS) as i64 { vec![] } else { vec![local] };
        assert_eq!(cron.occurrence_with(MONDAY, 0, true, missing), Some(first + super::super::DAY_MS));
    }
}
