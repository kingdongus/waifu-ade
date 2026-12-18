//! The user's routines: `<waifu home>/routines.json`. A routine is a message one waifu is given on a schedule
//! (a time of day, on chosen weekdays), put in that waifu's chat queue and sent when it is at rest. The app
//! keeps and runs them; nothing runs while it is closed, and a run missed then is given once when it starts
//! again. Times are the Mac's local time.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
mod cron;
pub mod history;

pub const DAY_MS: u64 = 86_400_000;
/// Monday to Friday, as a mask with Monday in the lowest bit.
pub const WEEKDAYS: u8 = 0b001_1111;
pub const EVERY_DAY: u8 = 0b111_1111;
pub const DAY_NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routine {
    #[serde(default)]
    pub cron: String,
    #[serde(default)]
    pub spawn_new: bool,
    #[serde(default)]
    pub terminal: String,
    #[serde(default)]
    pub spawn: String,
    pub id: String,
    /// What the user calls it ("CI on main").
    pub name: String,
    /// Whose: the character, in the project (the waifu on the field there gets it).
    pub character: String,
    pub project: String,
    /// The message.
    pub text: String,
    /// The time of day, `HH:MM`.
    pub at: String,
    /// The weekdays it runs on: a mask, Monday in the lowest bit.
    #[serde(default = "weekdays")]
    pub days: u8,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// When it was made: no run before then is due.
    #[serde(default)]
    pub created: u64,
    /// The scheduled time of the last run given (or missed), in ms.
    #[serde(default)]
    pub last_run: Option<u64>,
    /// The local day (days since 1970) of that run: what decides whether a day's run was given, since a
    /// moment in ms shifts by an hour when the clocks change.
    #[serde(default)]
    pub last_day: Option<i64>,
    /// No run before this time is given (Pause until tomorrow).
    #[serde(default)]
    pub paused_until: Option<u64>,
    /// What became of the last run, when it did not go as planned.
    #[serde(default)]
    pub note: Option<String>,
}

fn weekdays() -> u8 {
    WEEKDAYS
}
fn yes() -> bool {
    true
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    routines: Vec<Routine>,
}

pub fn path(home: &Path) -> PathBuf {
    home.join("routines.json")
}

/// `HH:MM` as minutes after midnight.
pub fn minute_of_day(at: &str) -> Option<u32> {
    let (h, m) = at.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// The local day a moment falls on (days since 1970) and its weekday (Monday 0).
fn local_day(ms: u64, offset_min: i32) -> (i64, u8) {
    let local = ms as i64 + i64::from(offset_min) * 60_000;
    let day = local.div_euclid(DAY_MS as i64);
    // 1 January 1970 was a Thursday.
    (day, (day + 3).rem_euclid(7) as u8)
}

/// The moment a local day's `minute` falls on.
fn moment(day: i64, minute: u32, offset_min: i32) -> i64 {
    day * DAY_MS as i64 + i64::from(minute) * 60_000 - i64::from(offset_min) * 60_000
}

impl Routine {
    pub fn next_local(&self, now: u64, offset_min: i32) -> Option<u64> {
        if self.cron.trim().is_empty() {
            return self.next_scheduled(now, offset_min);
        }
        if !self.enabled {
            return None;
        }
        cron::Cron::parse(&self.cron).ok()?.occurrence_local(now.max(self.paused_until.unwrap_or(0).saturating_sub(1)), true)
    }

    pub fn due_local(&self, now: u64, offset_min: i32) -> Option<(u64, i64)> {
        if self.cron.trim().is_empty() {
            return self.due(now, offset_min);
        }
        if !self.enabled || self.paused_until.is_some_and(|until| until > now) {
            return None;
        }
        let at = cron::Cron::parse(&self.cron).ok()?.occurrence_local(now, false)?;
        (at > self.created && self.last_run.is_none_or(|last| at > last) && self.paused_until.is_none_or(|until| at >= until))
            .then_some((at, local_day(at, offset_min).0))
    }
    pub fn runs_on(&self, weekday: u8) -> bool {
        self.days & (1 << weekday) != 0
    }

    /// The last time it was scheduled for, at `now` or before (within the last week), and its local day.
    pub fn last_scheduled(&self, now: u64, offset_min: i32) -> Option<(u64, i64)> {
        if !self.cron.trim().is_empty() {
            let at = cron::Cron::parse(&self.cron).ok()?.occurrence(now, offset_min, false)?;
            return Some((at, local_day(at, offset_min).0));
        }
        let minute = minute_of_day(&self.at)?;
        let (today, _) = local_day(now, offset_min);
        (0..=7).map(|back| today - back).find_map(|day| {
            let t = moment(day, minute, offset_min);
            let weekday = (day + 3).rem_euclid(7) as u8;
            (t >= 0 && t as u64 <= now && self.runs_on(weekday)).then_some((t as u64, day))
        })
    }

    /// The next time it is scheduled for, after `now`; a pause pushes it past the pause.
    pub fn next_scheduled(&self, now: u64, offset_min: i32) -> Option<u64> {
        if !self.enabled {
            return None;
        }
        if !self.cron.trim().is_empty() {
            return cron::Cron::parse(&self.cron).ok()?.occurrence(
                now.max(self.paused_until.unwrap_or(0).saturating_sub(1)),
                offset_min,
                true,
            );
        }
        let minute = minute_of_day(&self.at)?;
        let from = now.max(self.paused_until.unwrap_or(0).saturating_sub(1));
        let (today, _) = local_day(from, offset_min);
        (0..=8).map(|ahead| today + ahead).find_map(|day| {
            let t = moment(day, minute, offset_min);
            let weekday = (day + 3).rem_euclid(7) as u8;
            (t > from as i64 && self.runs_on(weekday)).then_some(t as u64)
        })
    }

    /// A run due now and not yet given (its scheduled time and local day): the latest one on a day after the
    /// last run's, after the routine was made, and not on a day a pause covered. Runs missed while the app was
    /// closed are given once, as this one. Days, not moments, decide: a moment shifts when the clocks change.
    pub fn due(&self, now: u64, offset_min: i32) -> Option<(u64, i64)> {
        if !self.enabled || self.paused_until.is_some_and(|until| until > now) {
            return None;
        }
        let (t, day) = self.last_scheduled(now, offset_min)?;
        let given = if self.cron.trim().is_empty() {
            self.last_day.is_some_and(|last| day <= last)
        } else {
            self.last_run.is_some_and(|last| t <= last)
        };
        let paused = self.paused_until.is_some_and(|until| day < local_day(until, offset_min).0);
        (!given && !paused && t > self.created).then_some((t, day))
    }

    /// The days it runs on, as the user reads them.
    pub fn days_label(&self) -> String {
        match self.days & EVERY_DAY {
            EVERY_DAY => "every day".into(),
            WEEKDAYS => "weekdays".into(),
            0b110_0000 => "weekends".into(),
            0 => "no day".into(),
            d => (0..7).filter(|i| d & (1 << i) != 0).map(|i| DAY_NAMES[i]).collect::<Vec<_>>().join(", "),
        }
    }
}

/// The start of the next local day: when "Pause until tomorrow" ends.
pub fn tomorrow(now: u64, offset_min: i32) -> u64 {
    let (today, _) = local_day(now, offset_min);
    moment(today + 1, 0, offset_min).max(0) as u64
}

/// What is wrong with a routine as the user wrote it.
pub fn check(r: &Routine) -> Result<(), String> {
    if r.name.trim().is_empty() {
        return Err("A routine needs a name.".into());
    }
    if (!r.spawn_new && r.character.is_empty()) || r.project.is_empty() {
        return Err("Choose the waifu it is for.".into());
    }
    if r.spawn_new && (!Path::new(&r.project).is_absolute() || !Path::new(&r.project).is_dir()) {
        return Err("Choose an existing absolute project folder.".into());
    }
    if r.text.trim().is_empty() {
        return Err("A routine needs a message.".into());
    }
    if !r.cron.trim().is_empty() {
        cron::Cron::parse(&r.cron)?;
    } else if minute_of_day(&r.at).is_none() {
        return Err("The time is hours and minutes, like 09:00.".into());
    }
    if r.cron.trim().is_empty() && r.days & EVERY_DAY == 0 {
        return Err("Choose at least one day.".into());
    }
    Ok(())
}

/// The routines. A missing file is none; one that does not parse is an error, so that nothing writes over it.
pub fn read(home: &Path) -> Result<Vec<Routine>, String> {
    match std::fs::read_to_string(path(home)) {
        Ok(text) => serde_json::from_str::<File>(&text).map(|f| f.routines).map_err(|e| format!("{}: {e}", path(home).display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(format!("{}: {e}", path(home).display())),
    }
}

fn write(home: &Path, routines: &[Routine]) -> Result<(), String> {
    std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(&File { routines: routines.to_vec() }).map_err(|e| e.to_string())?;
    let tmp = path(home).with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600)).map_err(|error| error.to_string())?;
    }
    std::fs::rename(&tmp, path(home)).map_err(|error| error.to_string())
}

/// Changes the routines in the file: read, changed by `f`, written back.
pub fn update(home: &Path, f: impl FnOnce(&mut Vec<Routine>)) -> Result<Vec<Routine>, String> {
    std::fs::create_dir_all(home).map_err(|error| error.to_string())?;
    let lock_path = home.join("routine-settings.sqlite3");
    let mut db = rusqlite::Connection::open(&lock_path).map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(lock_path, std::fs::Permissions::from_mode(0o600)).map_err(|error| error.to_string())?;
    }
    db.busy_timeout(std::time::Duration::from_millis(250)).map_err(|error| error.to_string())?;
    let transaction = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|error| error.to_string())?;
    let mut all = read(home)?;
    f(&mut all);
    write(home, &all)?;
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(all)
}

/// Adds a routine, or replaces the one with its id. `Err` says what is wrong with it.
pub fn save(home: &Path, routine: Routine) -> Result<(), String> {
    check(&routine)?;
    update(home, |all| match all.iter_mut().find(|r| r.id == routine.id) {
        Some(r) => *r = routine,
        None => all.push(routine),
    })
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: u64 = 3_600_000;
    const M: u64 = 60_000;
    /// Monday 1 December 2025, 00:00 UTC.
    const MONDAY: u64 = 1_764_547_200_000;

    #[test]
    fn app_updates_respect_the_cli_settings_lock_and_preserve_new_routines() {
        let home = std::env::temp_dir().join(format!("routine-lock-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let db = rusqlite::Connection::open(home.join("routine-settings.sqlite3")).unwrap();
        db.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(update(&home, |_| panic!("must not edit while another writer holds the lock")).is_err());
        assert!(!path(&home).exists());
        write(&home, &[routine("09:00", WEEKDAYS)]).unwrap();
        db.execute_batch("COMMIT").unwrap();
        update(&home, |all| all.push(Routine { id: "second".into(), ..routine("10:00", WEEKDAYS) })).unwrap();
        let all = read(&home).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, "r1");
        assert_eq!(all[1].id, "second");
        drop(db);
        std::fs::remove_dir_all(home).unwrap();
    }

    fn routine(at: &str, days: u8) -> Routine {
        Routine {
            cron: String::new(),
            spawn_new: false,
            terminal: String::new(),
            spawn: String::new(),
            id: "r1".into(),
            name: "CI".into(),
            character: "mina".into(),
            project: "/p".into(),
            text: "Check CI".into(),
            at: at.into(),
            days,
            enabled: true,
            created: MONDAY - 7 * DAY_MS,
            last_run: None,
            last_day: None,
            paused_until: None,
            note: None,
        }
    }

    #[test]
    fn cron_delivers_multiple_runs_per_day_without_replaying_and_honors_pause() {
        let mut scheduled = routine("09:00", WEEKDAYS);
        scheduled.cron = "*/15 * * * *".into();
        let first = MONDAY + 9 * H;
        assert_eq!(scheduled.due(first, 0).unwrap().0, first);
        scheduled.last_run = Some(first);
        scheduled.last_day = Some((MONDAY / DAY_MS) as i64);
        assert!(scheduled.due(first + 14 * M, 0).is_none());
        assert_eq!(scheduled.due(first + 15 * M, 0).unwrap().0, first + 15 * M);
        assert_eq!(scheduled.due(first + 3 * H + M, 0).unwrap().0, first + 3 * H);
        scheduled.paused_until = Some(MONDAY + DAY_MS);
        assert!(scheduled.due(first + 3 * H, 0).is_none());
    }

    #[test]
    fn times_are_read_as_hours_and_minutes() {
        assert_eq!(minute_of_day("09:00"), Some(540));
        assert_eq!(minute_of_day("9:05"), Some(545));
        assert_eq!(minute_of_day("23:59"), Some(1439));
        assert_eq!(minute_of_day("24:00"), None);
        assert_eq!(minute_of_day("9"), None);
        assert_eq!(minute_of_day("09:5x"), None);
    }

    /// Gives the run due at `now`, as the app records it.
    fn give(r: &mut Routine, now: u64, offset: i32) -> Option<u64> {
        let (t, day) = r.due(now, offset)?;
        r.last_run = Some(t);
        r.last_day = Some(day);
        Some(t)
    }

    #[test]
    fn a_run_is_due_once_at_its_time_in_local_time_on_its_days() {
        let mut r = routine("09:00", WEEKDAYS);
        // Berlin in winter: UTC+1. Monday 09:00 there is 08:00 UTC.
        let offset = 60;
        assert_eq!(give(&mut r, MONDAY + 7 * H + 59 * M, offset), Some(MONDAY - 3 * DAY_MS + 8 * H), "before 9: Friday's run, never given");
        assert_eq!(r.due(MONDAY + 7 * H + 59 * M, offset), None);
        assert_eq!(give(&mut r, MONDAY + 8 * H, offset), Some(MONDAY + 8 * H), "at 9");
        assert_eq!(r.due(MONDAY + 12 * H, offset), None, "given once");
        assert_eq!(r.next_scheduled(MONDAY + 12 * H, offset), Some(MONDAY + DAY_MS + 8 * H), "tomorrow at 9");
        // Friday 9:00 given; the weekend passes with the app closed: Monday morning has nothing to catch up.
        r.last_run = Some(MONDAY + 4 * DAY_MS + 8 * H);
        r.last_day = Some(local_day(MONDAY + 4 * DAY_MS + 8 * H, offset).0);
        assert_eq!(r.due(MONDAY + 7 * DAY_MS + 7 * H, offset), None);
        assert_eq!(r.next_scheduled(MONDAY + 4 * DAY_MS + 12 * H, offset), Some(MONDAY + 7 * DAY_MS + 8 * H), "after the weekend");
    }

    #[test]
    fn the_clocks_going_back_does_not_give_a_run_twice() {
        let mut r = routine("09:00", EVERY_DAY);
        // Saturday 09:00 in summer time (UTC+2) is given; then the clocks go back to UTC+1.
        let saturday = MONDAY + 5 * DAY_MS;
        assert_eq!(give(&mut r, saturday + 7 * H, 120), Some(saturday + 7 * H));
        assert_eq!(
            r.due(saturday + DAY_MS + 2 * H, 60),
            None,
            "Sunday 03:00: Saturday's run reads an hour later now, and is not given again"
        );
        assert_eq!(give(&mut r, saturday + DAY_MS + 8 * H, 60), Some(saturday + DAY_MS + 8 * H), "Sunday's is");
    }

    #[test]
    fn runs_missed_while_the_app_was_closed_are_given_once() {
        let mut r = routine("09:00", EVERY_DAY);
        assert_eq!(give(&mut r, MONDAY + 9 * H, 0), Some(MONDAY + 9 * H));
        // Closed from Monday noon to Thursday 10:00 UTC: three runs missed, one given.
        let thursday = MONDAY + 3 * DAY_MS + 10 * H;
        assert_eq!(give(&mut r, thursday, 0), Some(MONDAY + 3 * DAY_MS + 9 * H), "the latest one only");
        assert_eq!(r.due(thursday, 0), None);
    }

    #[test]
    fn a_new_routine_does_not_run_for_a_time_before_it_was_made_and_a_pause_skips_runs() {
        let mut r = routine("09:00", EVERY_DAY);
        r.created = MONDAY + 10 * H;
        assert_eq!(r.due(MONDAY + 11 * H, 0), None, "made at 10: today's 9:00 is not due");
        assert_eq!(r.due(MONDAY + DAY_MS + 9 * H, 0).map(|d| d.0), Some(MONDAY + DAY_MS + 9 * H));
        // Paused until tomorrow on Tuesday at 8:00: Tuesday's 9:00 is skipped, Wednesday's is given.
        r.paused_until = Some(tomorrow(MONDAY + DAY_MS + 8 * H, 0));
        assert_eq!(r.paused_until, Some(MONDAY + 2 * DAY_MS));
        assert_eq!(r.due(MONDAY + DAY_MS + 9 * H, 0), None);
        assert_eq!(r.due(MONDAY + 2 * DAY_MS + H, 0), None, "Tuesday's run is not caught up after the pause");
        assert_eq!(r.next_scheduled(MONDAY + DAY_MS + 8 * H, 0), Some(MONDAY + 2 * DAY_MS + 9 * H));
        assert_eq!(r.due(MONDAY + 2 * DAY_MS + 9 * H, 0).map(|d| d.0), Some(MONDAY + 2 * DAY_MS + 9 * H));
        // A routine at midnight runs on the day the pause ends.
        let mut midnight = routine("00:00", EVERY_DAY);
        midnight.paused_until = Some(MONDAY + DAY_MS);
        assert_eq!(midnight.due(MONDAY + DAY_MS, 0).map(|d| d.0), Some(MONDAY + DAY_MS));
        r.enabled = false;
        assert_eq!(r.due(MONDAY + 2 * DAY_MS + 9 * H, 0), None);
        assert_eq!(r.next_scheduled(MONDAY, 0), None);
    }

    #[test]
    fn days_are_said_as_the_user_reads_them() {
        assert_eq!(routine("09:00", WEEKDAYS).days_label(), "weekdays");
        assert_eq!(routine("09:00", EVERY_DAY).days_label(), "every day");
        assert_eq!(routine("09:00", 0b110_0000).days_label(), "weekends");
        assert_eq!(routine("09:00", 0b000_0101).days_label(), "Mon, Wed");
    }

    #[test]
    fn routines_are_saved_checked_and_read_back() {
        let home = std::env::temp_dir().join(format!("routines-{}", std::process::id()));
        assert_eq!(read(&home).unwrap(), vec![]);
        save(&home, routine("09:00", WEEKDAYS)).unwrap();
        assert!(save(&home, Routine { at: "9am".into(), ..routine("09:00", WEEKDAYS) }).unwrap_err().contains("hours and minutes"));
        assert!(save(&home, Routine { days: 0, ..routine("09:00", WEEKDAYS) }).is_err());
        save(&home, Routine { name: "CI on main".into(), ..routine("10:30", WEEKDAYS) }).unwrap();
        let all = read(&home).unwrap();
        assert_eq!((all.len(), all[0].name.as_str(), all[0].at.as_str()), (1, "CI on main", "10:30"), "replaced by its id");
        std::fs::write(path(&home), "not json").unwrap();
        assert!(read(&home).is_err(), "a broken file is not written over");
        let _ = std::fs::remove_dir_all(home);
    }
}
