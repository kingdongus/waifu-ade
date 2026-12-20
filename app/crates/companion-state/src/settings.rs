//! The app's own settings: `<waifu home>/app-settings.json`.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::{fs, io};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// Defaults for future randomly spawned companions.
    pub disabled_characters: BTreeSet<String>,
    pub favorite_characters: BTreeSet<String>,
    pub harnesses: BTreeMap<String, HarnessSettings>,
    /// Character-specific defaults for fresh launches; running sessions keep their recorded configuration.
    pub character_harnesses: BTreeMap<String, CharacterHarnessSettings>,
    pub ambient_life: bool,
    pub idle_illumination: bool,
    pub resonance_flow: bool,
    pub weather: bool,
    pub sky_cycles: bool,
    /// Shared sky cadence in minutes; independent of local weather.
    pub sky_cycle_minutes: u32,
    pub weather_cycle_minutes: u32,
    pub lifecycle_effects: bool,
    pub weather_intensity: u32,
    /// Percentage of weather epochs that select mist or a biome event.
    pub weather_frequency: u32,
    /// Floor-area allocation per workspace and companion, relative to the original sizing.
    pub island_growth: u32,
    pub background_depth: bool,
    pub sky_visits_per_hour: u32,
    pub atmospheric_veils: bool,
    pub static_background: bool,
    pub combat_visuals: bool,
    /// Automatically approve new agent memory proposals; existing proposals remain pending.
    pub auto_verify_memories: bool,
    /// Distant scenery still, letters at their endpoints.
    pub reduced_motion: bool,
    /// Glowing motes falling from the islands (and later particle effects). Off by default, and off while
    /// motion is reduced.
    pub particles: bool,
    /// How many particles, in percent of the usual (Settings' slider, 10–400).
    pub particle_density: u32,
    /// The Hub stops walking, flying and drifting while another app has the focus (off: it keeps going).
    pub pause_unfocused: bool,
    /// The bottom menu slides out of the Hub; the camera controls remain visible.
    pub menu_collapsed: bool,
    /// Cosmetic world lighting, independent of all harness/session state.
    pub lighting: LightingSettings,
    /// A chosen biome per project path; absent: the project's hashed default.
    pub biomes: BTreeMap<String, String>,
    /// Companion sessions (`terminal:spawn`) in Ubermode: while one is on the field, the Mac stays awake.
    pub uber: BTreeSet<String>,
    /// What new worktrees start from where a project says nothing: `default` (the remote's default branch,
    /// fetched when the worktree is made; the local one without a remote) or `head` (the checkout the
    /// launch names). `src/worktrees.ts` reads it.
    pub worktree_base: String,
    /// A project's own choice, by project path: `default`, `head` or a branch name. Absent: `worktree_base`.
    pub worktree_bases: BTreeMap<String, String>,
    /// The memory allocation for everything started through the app (sessions and what they run), as a
    /// share of installed memory in percent: work that would go beyond it waits. `src/memory.ts` reads it,
    /// with the same bounds.
    pub memory_percent: u32,
    /// The allocation as an absolute size in GB instead; 0: the share applies.
    pub memory_gb: u32,
    /// The processor allocation for the same, as a share of the Mac's cores in percent: a heavy command
    /// waits until the cores it is expected to keep busy fit. `src/memory.ts` reads it, with the same bounds.
    pub cpu_percent: u32,
    /// The processor allocation as a number of cores instead; 0: the share applies.
    pub cpu_cores: u32,
    /// Coming back to the app after a long while shows what each waifu did meanwhile.
    pub away_digest: bool,
}

/// The bounds of [`AppSettings::memory_percent`].
pub const MEMORY_PERCENT: std::ops::RangeInclusive<u32> = 10..=95;
/// The bounds of [`AppSettings::cpu_percent`].
pub const CPU_PERCENT: std::ops::RangeInclusive<u32> = 10..=100;

/// The remote's default branch, fetched when the worktree is made (the local one without a remote).
pub const BASE_DEFAULT: &str = "default";
/// The checkout the launch names, as it is.
pub const BASE_HEAD: &str = "head";

/// A branch, `remote/branch`, full ref or commit that git cannot read as an option or a revision
/// expression. The same rule as `validBase` in `src/worktrees.ts`.
pub fn valid_base(base: &str) -> bool {
    let plain = |c: char| !c.is_whitespace() && !c.is_control() && !"~^:?*[\\".contains(c);
    !base.is_empty() && !base.starts_with('-') && base.chars().all(plain) && !base.contains("..") && !base.contains("@{")
}

impl AppSettings {
    /// What new worktrees of a project start from: its own choice, or the general one.
    pub fn worktree_base_for(&self, project: &str) -> &str {
        self.worktree_bases.get(project).map(String::as_str).filter(|b| !b.trim().is_empty()).unwrap_or(&self.worktree_base)
    }
}

impl Default for AppSettings {
    fn default() -> AppSettings {
        AppSettings {
            disabled_characters: BTreeSet::new(),
            favorite_characters: BTreeSet::new(),
            harnesses: BTreeMap::new(),
            character_harnesses: BTreeMap::new(),
            ambient_life: true,
            idle_illumination: true,
            resonance_flow: true,
            weather: true,
            sky_cycles: true,
            sky_cycle_minutes: 12,
            weather_cycle_minutes: 15,
            lifecycle_effects: true,
            weather_intensity: 100,
            weather_frequency: 40,
            island_growth: 150,
            background_depth: true,
            sky_visits_per_hour: 2,
            atmospheric_veils: true,
            static_background: false,
            combat_visuals: true,
            auto_verify_memories: false,
            reduced_motion: false,
            particles: false,
            particle_density: 100,
            pause_unfocused: false,
            menu_collapsed: false,
            lighting: LightingSettings::default(),
            biomes: BTreeMap::new(),
            uber: BTreeSet::new(),
            worktree_base: BASE_DEFAULT.into(),
            worktree_bases: BTreeMap::new(),
            memory_percent: 60,
            memory_gb: 0,
            cpu_percent: 60,
            cpu_cores: 0,
            away_digest: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterHarnessSettings {
    pub harness: String,
    pub model: String,
    pub efforts: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HarnessSettings {
    pub enabled: bool,
    pub model: String,
    pub efforts: BTreeMap<String, String>,
}
impl Default for HarnessSettings {
    fn default() -> Self {
        Self { enabled: true, model: String::new(), efforts: BTreeMap::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightingSettings {
    pub enabled: bool,
    pub ambient_only: bool,
    pub preset: String,
    pub system_clock: bool,
    pub frozen: bool,
    pub brightness: u32,
    pub resolution: u32,
    pub max_lights: u32,
    pub debug: bool,
    pub test_light: bool,
    pub test_intensity: u32,
    pub test_radius: u32,
}
impl Default for LightingSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            ambient_only: false,
            preset: "day".into(),
            system_clock: false,
            frozen: false,
            brightness: 100,
            resolution: 50,
            max_lights: 32,
            debug: false,
            test_light: false,
            test_intensity: 100,
            test_radius: 180,
        }
    }
}
impl LightingSettings {
    pub fn normalize(&mut self) {
        if !["morning", "day", "dusk", "night"].contains(&self.preset.as_str()) {
            self.preset = "day".into();
        }
        self.brightness = self.brightness.clamp(40, 160);
        self.resolution = self.resolution.clamp(25, 100);
        self.max_lights = self.max_lights.clamp(1, 128);
        self.test_intensity = self.test_intensity.min(300);
        self.test_radius = self.test_radius.clamp(20, 600);
    }
}

pub fn settings_path(app_home: &Path) -> PathBuf {
    app_home.join("app-settings.json")
}

/// A missing file reads as the defaults; a file that is there but does not parse is an error,
/// so a caller never writes defaults over a user's choices.
pub fn read_settings(app_home: &Path) -> Result<AppSettings, String> {
    match fs::read_to_string(settings_path(app_home)) {
        Ok(text) => {
            let mut s: AppSettings = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", settings_path(app_home).display()))?;
            // A hand-edited density stays within the slider's range.
            s.particle_density = s.particle_density.clamp(10, 400);
            s.lighting.normalize();
            s.sky_visits_per_hour = s.sky_visits_per_hour.min(6);
            // The general base is one of the two rules; a branch belongs to a project.
            if s.worktree_base != BASE_HEAD {
                s.worktree_base = BASE_DEFAULT.into();
            }
            s.worktree_bases.retain(|_, base| valid_base(base));
            s.memory_percent = s.memory_percent.clamp(*MEMORY_PERCENT.start(), *MEMORY_PERCENT.end());
            s.cpu_percent = s.cpu_percent.clamp(*CPU_PERCENT.start(), *CPU_PERCENT.end());
            Ok(s)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(AppSettings::default()),
        Err(e) => Err(format!("{}: {e}", settings_path(app_home).display())),
    }
}

pub fn write_settings(app_home: &Path, settings: &AppSettings) -> io::Result<()> {
    let path = settings_path(app_home);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let mut file =
        std::os::unix::fs::OpenOptionsExt::mode(fs::OpenOptions::new().write(true).create(true).truncate(true), 0o600).open(&tmp)?;
    io::Write::write_all(&mut file, serde_json::to_string_pretty(settings)?.as_bytes())?;
    fs::rename(&tmp, &path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_launch_settings_survive_round_trip_without_enabling_the_harness() {
        let saved: AppSettings = serde_json::from_str(r#"{"harnesses":{"codex":{"enabled":false}},"character_harnesses":{"stonksworth":{"harness":"codex","model":"astra-6","efforts":{"astra-6":"medium"}}}}"#).unwrap();
        assert!(!saved.harnesses["codex"].enabled);
        assert_eq!(saved.character_harnesses["stonksworth"].efforts["astra-6"], "medium");
        assert_eq!(serde_json::from_str::<AppSettings>(&serde_json::to_string(&saved).unwrap()).unwrap(), saved);
        assert!(serde_json::from_str::<AppSettings>("{}").unwrap().character_harnesses.is_empty());
    }

    #[test]
    fn the_memory_allocation_round_trips_and_stays_in_bounds() {
        let home = std::env::temp_dir().join(format!("settings-memory-{}", std::process::id()));
        assert_eq!((AppSettings::default().memory_percent, AppSettings::default().memory_gb), (60, 0));
        let s = AppSettings { memory_percent: 45, memory_gb: 24, ..AppSettings::default() };
        write_settings(&home, &s).unwrap();
        let back = read_settings(&home).unwrap();
        assert_eq!((back.memory_percent, back.memory_gb), (45, 24));
        fs::write(settings_path(&home), r#"{"memory_percent":3}"#).unwrap();
        assert_eq!(read_settings(&home).unwrap().memory_percent, 10);
        fs::write(settings_path(&home), r#"{"memory_percent":400}"#).unwrap();
        assert_eq!(read_settings(&home).unwrap().memory_percent, 95);
        let _ = fs::remove_dir_all(home);
    }

    #[test]
    fn the_processor_allocation_round_trips_and_stays_in_bounds() {
        let home = std::env::temp_dir().join(format!("settings-cpu-{}", std::process::id()));
        assert_eq!((AppSettings::default().cpu_percent, AppSettings::default().cpu_cores), (60, 0));
        let s = AppSettings { cpu_percent: 75, cpu_cores: 8, ..AppSettings::default() };
        write_settings(&home, &s).unwrap();
        let back = read_settings(&home).unwrap();
        assert_eq!((back.cpu_percent, back.cpu_cores), (75, 8));
        fs::write(settings_path(&home), r#"{"cpu_percent":3}"#).unwrap();
        assert_eq!(read_settings(&home).unwrap().cpu_percent, 10);
        fs::write(settings_path(&home), r#"{"cpu_percent":400}"#).unwrap();
        assert_eq!(read_settings(&home).unwrap().cpu_percent, 100);
        let _ = fs::remove_dir_all(home);
    }

    #[test]
    fn round_trips_and_defaults() {
        let home = std::env::temp_dir().join(format!("settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        assert_eq!(read_settings(&home).unwrap(), AppSettings::default());
        let s = AppSettings {
            disabled_characters: BTreeSet::new(),
            favorite_characters: BTreeSet::new(),
            harnesses: BTreeMap::new(),
            character_harnesses: BTreeMap::new(),
            ambient_life: false,
            idle_illumination: false,
            resonance_flow: false,
            weather: false,
            sky_cycles: false,
            sky_cycle_minutes: 27,
            weather_cycle_minutes: 32,
            lifecycle_effects: false,
            weather_intensity: 65,
            weather_frequency: 75,
            island_growth: 225,
            background_depth: false,
            sky_visits_per_hour: 5,
            atmospheric_veils: false,
            static_background: true,
            combat_visuals: false,
            auto_verify_memories: true,
            reduced_motion: true,
            particles: true,
            particle_density: 250,
            pause_unfocused: true,
            menu_collapsed: true,
            lighting: LightingSettings { preset: "night".into(), system_clock: true, ..LightingSettings::default() },
            biomes: BTreeMap::from([("/p".to_string(), "forest".to_string())]),
            uber: BTreeSet::from(["t1:abcd1234".to_string()]),
            worktree_base: BASE_HEAD.into(),
            worktree_bases: BTreeMap::from([("/p".to_string(), "origin/release".to_string())]),
            memory_percent: 50,
            memory_gb: 0,
            cpu_percent: 80,
            cpu_cores: 0,
            away_digest: false,
        };
        write_settings(&home, &s).unwrap();
        assert_eq!(read_settings(&home).unwrap(), s);
        fs::write(settings_path(&home), r#"{"biomes":{"/q":"desert"},"unknown":1}"#).unwrap();
        let r = read_settings(&home).unwrap();
        assert!(!r.auto_verify_memories);
        assert!(r.ambient_life && r.combat_visuals, "older settings retain the full scene");
        assert!(!r.reduced_motion);
        assert!(r.away_digest, "an older file reads as the card on");
        assert!(!r.particles, "an older file reads as particles off");
        assert_eq!(r.particle_density, 100, "and at the usual density");
        assert!(!r.pause_unfocused, "and animating in the background");
        assert!(!r.menu_collapsed, "older settings keep the menu expanded");
        assert_eq!(r.lighting, LightingSettings::default(), "older files receive the normal daytime lighting");
        assert!(r.uber.is_empty(), "and nobody in Ubermode");
        assert_eq!(
            (r.worktree_base.as_str(), r.worktree_base_for("/q")),
            (BASE_DEFAULT, BASE_DEFAULT),
            "and new worktrees from the remote's default branch"
        );
        fs::write(
            settings_path(&home),
            r#"{"worktree_base":"release","worktree_bases":{"/a":"head","/b":"--upload-pack=x","/c":"feature/x","/d":""}}"#,
        )
        .unwrap();
        let bases = read_settings(&home).unwrap();
        assert_eq!(bases.worktree_base, BASE_DEFAULT, "the general base is a rule, not a branch");
        assert_eq!(bases.worktree_bases.keys().collect::<Vec<_>>(), ["/a", "/c"], "what git could misread is dropped");
        assert_eq!(
            (bases.worktree_base_for("/a"), bases.worktree_base_for("/c"), bases.worktree_base_for("/b")),
            (BASE_HEAD, "feature/x", BASE_DEFAULT)
        );
        for bad in ["", "-x", "a b", "main..other", "main~1", "main@{1}", "a:b"] {
            assert!(!valid_base(bad), "{bad}");
        }
        assert!(["main", "origin/main", "refs/heads/main", "feature/#12", "v1.2"].iter().all(|b| valid_base(b)));
        fs::write(settings_path(&home), r#"{"particle_density":100000}"#).unwrap();
        assert_eq!(read_settings(&home).unwrap().particle_density, 400, "clamped to the slider's range");
        fs::write(settings_path(&home), r#"{"particle_density":0}"#).unwrap();
        assert_eq!(read_settings(&home).unwrap().particle_density, 10);
        fs::write(settings_path(&home), r#"{"lighting":{"preset":"invalid","resolution":0,"max_lights":10000,"brightness":900}}"#).unwrap();
        let light = read_settings(&home).unwrap().lighting;
        assert_eq!((light.preset.as_str(), light.resolution, light.max_lights, light.brightness), ("day", 25, 128, 160));
        assert_eq!(r.biomes.get("/q").map(String::as_str), Some("desert"));
        fs::write(settings_path(&home), r#"{"hearth_layout":"retired","reduced_motion":true}"#).unwrap();
        let migrated = read_settings(&home).unwrap();
        assert!(migrated.reduced_motion);
        write_settings(&home, &migrated).unwrap();
        assert!(!fs::read_to_string(settings_path(&home)).unwrap().contains("hearth_layout"));
        fs::write(settings_path(&home), "{not json").unwrap();
        assert!(read_settings(&home).is_err(), "a broken file is reported, not replaced by defaults");
        let _ = fs::remove_dir_all(&home);
    }
}
