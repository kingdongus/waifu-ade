//! Islands that stand for no project: made in the Workshop to see how the field looks with a
//! given number of waifus, fights and weather. To the Hub's drawing their waifus are members like
//! any other; nothing is behind them (no terminal, no session) and nothing about them is saved.
use companion_hub::world::Member;

/// What every debug island's project path starts with. No real path does.
pub const PREFIX: &str = "debug://";

pub const MAX_WAIFUS: u32 = 60;
pub const MAX_WORKTREES: u32 = 8;

/// Whether the project (or worktree) path is a debug island's.
pub fn is_debug(path: &str) -> bool {
    path.starts_with(PREFIX)
}

/// The weather a debug island is held in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Weather {
    /// Whatever the island's own cycle selects, as on any island.
    #[default]
    Natural,
    Calm,
    Mist,
    Event,
}

impl Weather {
    pub const ALL: [Weather; 4] = [Weather::Natural, Weather::Calm, Weather::Mist, Weather::Event];

    pub fn id(self) -> &'static str {
        match self {
            Weather::Natural => "natural",
            Weather::Calm => "calm",
            Weather::Mist => "mist",
            Weather::Event => "event",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Weather::Natural => "Natural cycle",
            Weather::Calm => "Always calm",
            Weather::Mist => "Always mist",
            Weather::Event => "Always a weather event",
        }
    }

    /// One word for it, where there is no room for the title.
    pub fn short(self) -> &'static str {
        match self {
            Weather::Natural => "Natural",
            Weather::Calm => "Calm",
            Weather::Mist => "Mist",
            Weather::Event => "Event",
        }
    }

    pub fn from_id(id: &str) -> Weather {
        Weather::ALL.into_iter().find(|w| w.id() == id).unwrap_or_default()
    }

    /// The chances of calm, mist and an event that replace the cycle's own; none for the cycle.
    pub fn weights(self) -> Option<[f64; 3]> {
        match self {
            Weather::Natural => None,
            Weather::Calm => Some([1., 0., 0.]),
            Weather::Mist => Some([0., 1., 0.]),
            Weather::Event => Some([0., 0., 1.]),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Island {
    pub id: u32,
    /// Its project path, which no real project has.
    pub project: String,
    pub waifus: u32,
    /// How many of the waifus are working, and so fighting where combat is shown.
    pub fighting: u32,
    /// The clearings the waifus are spread over: the main checkout and worktrees off it.
    pub worktrees: u32,
    pub weather: Weather,
    /// The biome chosen for it; none for the one its name gives it.
    pub biome: Option<String>,
}

impl Island {
    pub fn title(&self) -> String {
        format!("Debug island {}", self.id)
    }
}

/// A count the settings step up and down: its key, title, value, least and most, and the change
/// that sets it.
pub type Count = (&'static str, &'static str, u32, u32, u32, fn(u32) -> Change);

impl Island {
    /// The island's counts, in the order the settings show them.
    pub fn counts(&self) -> [Count; 3] {
        [
            ("waifus", "Waifus", self.waifus, 1, MAX_WAIFUS, Change::Waifus),
            ("working", "Working (fighting)", self.fighting, 0, self.waifus, Change::Fighting),
            ("worktrees", "Worktrees", self.worktrees, 1, MAX_WORKTREES.min(self.waifus), Change::Worktrees),
        ]
    }
}

/// One thing about a debug island set to a new value.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Waifus(u32),
    Fighting(u32),
    Worktrees(u32),
    Weather(Weather),
    Biome(Option<String>),
}

#[derive(Default)]
pub struct DebugIslands {
    islands: Vec<Island>,
    made: u32,
    /// The roster, in a fixed order: who the islands' waifus are drawn from.
    characters: Vec<String>,
    /// The islands' waifus as members, made again when an island changes.
    members: Vec<Member>,
    /// The biomes chosen for islands since removed, which are on the field until they have faded.
    left: Vec<(String, String)>,
}

impl DebugIslands {
    pub fn islands(&self) -> &[Island] {
        &self.islands
    }

    pub fn new(characters: Vec<String>) -> Self {
        DebugIslands { characters, ..Default::default() }
    }

    /// A new island with a handful of waifus, two of them fighting. Returns its id.
    pub fn add(&mut self) -> u32 {
        self.made += 1;
        self.islands.push(Island {
            id: self.made,
            project: format!("{PREFIX}debug-{}", self.made),
            waifus: 6,
            fighting: 2,
            worktrees: 2,
            weather: Weather::Natural,
            biome: None,
        });
        self.remake();
        self.made
    }

    /// Applies the change within what an island can hold. False when there is no such island or
    /// nothing changed.
    pub fn change(&mut self, id: u32, change: Change) -> bool {
        let Some(island) = self.islands.iter_mut().find(|i| i.id == id) else { return false };
        let was = island.clone();
        match change {
            Change::Waifus(n) => island.waifus = n.clamp(1, MAX_WAIFUS),
            Change::Fighting(n) => island.fighting = n,
            Change::Worktrees(n) => island.worktrees = n,
            Change::Weather(weather) => island.weather = weather,
            Change::Biome(biome) => island.biome = biome,
        }
        island.fighting = island.fighting.min(island.waifus);
        island.worktrees = island.worktrees.clamp(1, MAX_WORKTREES.min(island.waifus));
        let changed = *island != was;
        if changed {
            self.remake();
        }
        changed
    }

    pub fn remove(&mut self, id: u32) -> bool {
        let Some(at) = self.islands.iter().position(|i| i.id == id) else { return false };
        let island = self.islands.remove(at);
        self.left.extend(island.biome.map(|biome| (island.project, biome)));
        self.remake();
        true
    }

    pub fn clear(&mut self) -> bool {
        let any = !self.islands.is_empty();
        for island in std::mem::take(&mut self.islands) {
            self.left.extend(island.biome.map(|biome| (island.project, biome)));
        }
        self.remake();
        any
    }

    fn of(&self, project: &str) -> Option<&Island> {
        if !is_debug(project) {
            return None;
        }
        self.islands.iter().find(|i| i.project == project)
    }

    /// The debug island a member's event is about, by its project or one of its worktrees.
    pub fn id_of(&self, path: &str) -> Option<u32> {
        self.islands
            .iter()
            .find(|i| path.strip_prefix(i.project.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
            .map(|i| i.id)
    }

    pub fn weather(&self, project: &str) -> Option<[f64; 3]> {
        self.of(project).and_then(|i| i.weather.weights())
    }

    /// The biome chosen for the island, which it keeps while it fades after its removal.
    pub fn biome(&self, project: &str) -> Option<&str> {
        if !is_debug(project) {
            return None;
        }
        match self.islands.iter().find(|i| i.project == project) {
            Some(island) => island.biome.as_deref(),
            None => self.left.iter().find(|(p, _)| p == project).map(|(_, biome)| biome.as_str()),
        }
    }

    /// The islands' waifus as members.
    pub fn members(&self) -> &[Member] {
        &self.members
    }

    /// Makes the members again. The first `fighting` of an island work; the others rest. They
    /// are dealt round the island's worktrees, the first of which is the main checkout. Each has
    /// a harness, so that its clearing has the buttons any clearing has.
    fn remake(&mut self) {
        self.members.clear();
        if self.characters.is_empty() {
            return;
        }
        for island in &self.islands {
            let project = &island.project;
            let start = companion_hub::js::hash_seed(project) as usize;
            for n in 0..island.waifus {
                let tree = n % island.worktrees;
                self.members.push(Member {
                    terminal: format!("debug-{}-{n}", island.id),
                    spawn: "debug".into(),
                    character: self.characters[(start + n as usize) % self.characters.len()].clone(),
                    state: Some(if n < island.fighting { "working" } else { "idle" }.into()),
                    news: false,
                    project: project.clone(),
                    worktree: if tree == 0 { project.clone() } else { format!("{project}/worktree-{tree}") },
                    name: if tree == 0 { String::new() } else { format!("worktree-{tree}") },
                    parent: String::new(),
                    agent: ["claude", "codex", "opencode"][n as usize % 3].into(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn islands() -> DebugIslands {
        DebugIslands::new(["mina", "miso", "boggi", "vera"].map(String::from).to_vec())
    }

    #[test]
    fn a_new_island_has_waifus_some_of_them_working_on_paths_no_project_has() {
        let mut debug = islands();
        let id = debug.add();
        let members = debug.members().to_vec();
        assert_eq!(members.len(), 6);
        assert_eq!(members.iter().filter(|m| m.state.as_deref() == Some("working")).count(), 2);
        assert!(members.iter().all(|m| is_debug(&m.project) && is_debug(&m.worktree)));
        // Two clearings: the main checkout and one worktree.
        let mut trees: Vec<_> = members.iter().map(|m| m.worktree.clone()).collect();
        trees.sort();
        trees.dedup();
        assert_eq!(trees.len(), 2);
        assert_eq!(debug.id_of(&trees[0]), Some(id));
        assert_eq!(debug.id_of(&trees[1]), Some(id));
        assert_eq!(debug.id_of("/Users/me/project"), None);
        // Every member has its own key.
        let mut keys: Vec<_> = members.iter().map(Member::key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), 6);
    }

    #[test]
    fn changes_stay_within_what_an_island_can_hold() {
        let mut debug = islands();
        let id = debug.add();
        assert!(debug.change(id, Change::Waifus(500)));
        assert_eq!(debug.islands()[0].waifus, MAX_WAIFUS);
        assert!(debug.change(id, Change::Fighting(500)));
        assert_eq!(debug.islands()[0].fighting, MAX_WAIFUS);
        // Fewer waifus: no more of them can fight or have a clearing of their own.
        assert!(debug.change(id, Change::Worktrees(8)));
        assert!(debug.change(id, Change::Waifus(3)));
        let island = &debug.islands()[0];
        assert_eq!((island.waifus, island.fighting, island.worktrees), (3, 3, 3));
        assert!(debug.change(id, Change::Waifus(0)));
        assert_eq!(debug.islands()[0].waifus, 1, "an island with nobody on it would not be drawn");
        assert!(!debug.change(id, Change::Waifus(1)), "nothing changed");
        assert!(!debug.change(99, Change::Waifus(4)), "no such island");
    }

    #[test]
    fn weather_and_biome_are_the_islands_own() {
        let mut debug = islands();
        let (a, b) = (debug.add(), debug.add());
        debug.change(a, Change::Weather(Weather::Event));
        debug.change(b, Change::Biome(Some("volcano".into())));
        let (pa, pb) = (debug.islands()[0].project.clone(), debug.islands()[1].project.clone());
        assert_eq!(debug.weather(&pa), Some([0., 0., 1.]));
        assert_eq!(debug.weather(&pb), None, "the natural cycle");
        assert_eq!(debug.biome(&pb), Some("volcano"));
        assert_eq!(debug.biome(&pa), None);
        assert_eq!(debug.weather("/a/real/project"), None);
        // Removed, an island keeps its biome while it fades from the field; its weather is its cycle's.
        debug.remove(b);
        assert_eq!(debug.biome(&pb), Some("volcano"));
        assert_eq!(debug.weather(&pb), None);
        for weather in Weather::ALL {
            assert_eq!(Weather::from_id(weather.id()), weather);
        }
    }

    #[test]
    fn removing_leaves_the_others_and_ids_are_not_reused() {
        let mut debug = islands();
        let (a, b) = (debug.add(), debug.add());
        assert!(debug.remove(a));
        assert!(!debug.remove(a));
        assert_eq!(debug.islands().iter().map(|i| i.id).collect::<Vec<_>>(), vec![b]);
        assert_ne!(debug.add(), a);
        assert!(debug.clear());
        assert!(debug.members().is_empty());
        assert!(DebugIslands::default().members().is_empty(), "no roster, nobody");
        assert!(!debug.clear());
    }
}
