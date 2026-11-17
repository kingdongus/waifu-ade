//! Persistent shared sky clock. Rendering reuses atmosphere textures and the lightmap.
use super::HubView;
use companion_hub::sky::{
    Clock, Sample,
    events::{Events, Kind},
};
use std::{
    path::{Path, PathBuf},
    time::Instant,
};
pub(super) struct Sky {
    clock: Clock,
    events: Events,
    pub event: Option<(Kind, f64, f64)>,
    path: PathBuf,
    last: Instant,
    saved: Instant,
    pub sample: Sample,
    pub enabled: bool,
}
impl Sky {
    pub fn new(home: &Path) -> Self {
        let path = home.join("sky-cycle-v1.json");
        let mut clock: Clock = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        clock.advance(0., 12, false);
        let events: Option<Events> =
            std::fs::read(home.join("exceptional-skies-v1.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let events = if let Some(events) = events {
            // The event checkpoint owns its matching phase atomically. A crash between
            // the two file renames must not rewind phase and reopen a consumed lottery.
            clock.phase = events.previous_phase;
            clock.advance(0., 12, false);
            events
        } else {
            Events { previous_phase: clock.phase, ..Default::default() }
        };
        Self { clock, events, event: None, path, last: Instant::now(), saved: Instant::now(), sample: clock.sample(), enabled: false }
    }
    fn save(&self) {
        if let Ok(bytes) = serde_json::to_vec(&self.events) {
            let path = self.path.with_file_name("exceptional-skies-v1.json");
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
        if let Ok(bytes) = serde_json::to_vec(&self.clock) {
            let tmp = self.path.with_extension("json.tmp");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(tmp, &self.path);
            }
        }
    }
    pub fn diagnostic(&self) -> serde_json::Value {
        serde_json::json!({"enabled":self.enabled,"phase":self.clock.phase,"gathering":self.sample.gathering,"shadow":self.sample.shadow,"clearing":self.sample.clearing,"event":self.event,"scheduler":self.events})
    }
}
impl Drop for Sky {
    fn drop(&mut self) {
        self.save();
    }
}
impl HubView {
    pub(super) fn prepare_sky(&mut self, reduced: bool) {
        let dt = self.sky.last.elapsed().as_secs_f64();
        self.sky.last = Instant::now();
        self.sky.enabled = self.settings.sky_cycles && self.settings.weather;
        let running = self.sky.enabled
            && self.watched
            && self.visible
            && !reduced
            && !self.settings.static_background
            && !self.settings.lighting.frozen;
        self.sky.clock.advance(dt, self.settings.sky_cycle_minutes, running);
        let changed = self.sky.events.advance(
            dt,
            self.sky.clock.phase,
            self.settings.sky_cycle_minutes,
            if self.settings.lighting.system_clock {
                let h = super::lighting::local_clock_hour();
                !(7. ..18.).contains(&h)
            } else {
                matches!(self.settings.lighting.preset.as_str(), "dusk" | "night")
            },
            running,
        );
        self.sky.event = self.sky.events.sample();
        if cfg!(feature = "selftest")
            && let Ok(spec) = std::env::var("WAIFU_TEST_SKY_EVENT")
        {
            let mut parts = spec.split(':');
            let kind = match parts.next() {
                Some("moon") => Some(Kind::Moon),
                Some("silver") => Some(Kind::Silver),
                Some("aurora") => Some(Kind::Aurora),
                _ => None,
            };
            let t = parts.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(52.);
            self.sky.event = kind.map(|kind| {
                let e = Events { active: Some(companion_hub::sky::events::Active { kind, elapsed: t * 2. }), ..Default::default() };
                e.sample().unwrap()
            });
        }
        if changed {
            self.sky.save();
        }
        self.sky.sample = self.sky.clock.sample();
        if cfg!(feature = "selftest")
            && let Ok(t) = std::env::var("WAIFU_TEST_SKY").and_then(|s| s.parse::<f64>().map_err(|_| std::env::VarError::NotPresent))
        {
            self.sky.sample = Clock { phase: t / 90. }.sample();
        }
        if !self.sky.enabled {
            self.sky.sample = Sample::default();
            self.sky.event = None;
        }
        if self.sky.saved.elapsed().as_secs() >= 10 {
            self.sky.save();
            self.sky.saved = Instant::now();
        }
    }
}
