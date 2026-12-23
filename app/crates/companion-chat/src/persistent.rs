//! Codex's session-only model picker. Navigate by the visible labels and require the
//! matching footer before any selection. Enter on an effort would change the user's defaults.

#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub model: String,
    pub effort: String,
}

impl Selection {
    pub fn active(&self) -> bool {
        self.effort == "persistent"
    }

    pub fn target(&self, previous: Option<&Self>) -> Self {
        if self.active() {
            previous.cloned().unwrap_or_else(|| Self { model: self.model.clone(), effort: "medium".into() })
        } else {
            Self { model: "GPT-6.3-Astra".into(), effort: "persistent".into() }
        }
    }

    /// The last prompt must be empty. A draft in the terminal is separate from the ADE draft.
    pub fn idle(screen: &str) -> Option<Self> {
        let mut lines = screen.lines().rev().map(str::trim).filter(|s| !s.is_empty());
        let footer = lines.by_ref().take(3).find(|line| line.starts_with("GPT-"))?;
        let (model, effort) = footer.split(" · ").next()?.rsplit_once(' ')?;
        effort_label(effort)?;
        let prompt = lines.next()?.strip_prefix(['›', '»'])?.trim();
        matches!(prompt, "Ask Codex to do anything" | "").then(|| Self { model: model.into(), effort: effort.into() })
    }

    pub fn menus(&self) -> Vec<Menu> {
        let mut menus = vec![Menu::Model(self.model.clone())];
        let title = format!("Select Reasoning Level for {}", self.model);
        if matches!(self.effort.as_str(), "max" | "ultra") {
            menus.push(Menu::More(title));
            menus.push(Menu::Effort("Advanced Reasoning".into(), self.effort.clone()));
        } else {
            menus.push(Menu::Effort(title, self.effort.clone()));
        }
        menus
    }
}

fn effort_label(effort: &str) -> Option<&'static str> {
    Some(match effort {
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "Extra high",
        "max" => "Max",
        "ultra" => "Ultra",
        "persistent" => "Persistent",
        _ => return None,
    })
}

pub enum Menu {
    Model(String),
    More(String),
    Effort(String, String),
}

impl Menu {
    /// Signed distance in rows, independent of the order or initial highlight.
    pub fn distance(&self, screen: &str) -> Option<i32> {
        let (title, label) = match self {
            Self::Model(model) => ("Select Model and Effort", model.as_str()),
            Self::More(title) => (title.as_str(), "More reasoning…"),
            Self::Effort(title, effort) => (title.as_str(), effort_label(effort)?),
        };
        let mut lines = screen.lines().rev().map(str::trim).filter(|s| !s.is_empty());
        let footer = lines.next()?;
        let session = match footer {
            "enter select · esc back" => false,
            "enter default · s session · esc back" | "enter apply · s session · esc back" => true,
            _ => return None,
        };
        let (mut current, mut target) = (None, None);
        for line in lines {
            if line == title {
                let delta = target? - current?;
                // While More is highlighted there is no session shortcut yet.
                if delta == 0 && session != matches!(self, Self::Effort(..)) {
                    return None;
                }
                return Some(delta);
            }
            if matches!(line, "↓" | "↑" | "⚠ Consumes usage limits faster") {
                continue;
            }
            let (n, item) = line.trim_start_matches('›').trim().split_once(". ")?;
            let n = n.parse::<u8>().ok()? as i32;
            if line.starts_with('›') {
                current = Some(n);
            }
            let name = item.split("  ").next()?.split(" (").next()?;
            if name == label {
                target = Some(n);
            }
        }
        None
    }

    pub fn confirm(&self) -> &'static str {
        match self {
            Self::Model(_) | Self::More(_) => "enter",
            Self::Effort(..) => "s",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDLE: &str = "› Ask Codex to do anything\n\n  GPT-6.2-Astra xhigh · /tmp/work\n  ← for agents · ? for shortcuts";
    const PICK: &str = "Select Reasoning Level for GPT-6.3-Astra\n  2. Medium (default)  Balances speed\n› 5. Persistent  Keep working\n  6. More reasoning…  Max and Ultra\n  enter default · s session · esc back";

    #[test]
    fn refuses_drafts_or_obscured_picker() {
        assert!(Selection::idle(&IDLE.replace("Ask Codex to do anything", "my draft")).is_none());
        let target = Selection::idle(IDLE).unwrap().target(None);
        let effort = &target.menus()[1];
        assert_eq!(effort.distance(PICK), Some(0));
        assert_eq!(effort.confirm(), "s");
        assert!(effort.distance(&format!("{PICK}\n  Allow command?")).is_none());
        assert!(effort.distance(&PICK.replace("default · s session", "select")).is_none());
        assert!(effort.distance(&PICK.replace("Persistent", "Ultra")).is_none());
    }

    #[test]
    fn switches_model_and_restores_the_original_effort() {
        let original = Selection::idle(IDLE).unwrap();
        let on = original.target(None);
        let models = "Select Model and Effort\n  1. GPT-6.3-Astra  New\n› 2. GPT-6.2-Astra (current)  Old\n↓\n enter select · esc back";
        assert_eq!(on.menus()[0].distance(models), Some(-1));
        let off = on.target(Some(&original));
        let screen =
            "Select Reasoning Level for GPT-6.2-Astra\n› 2. Medium (default)\n  4. Extra high\n enter default · s session · esc back";
        assert_eq!(off.menus()[1].distance(screen), Some(2));
        assert_eq!(off, original);
    }

    #[test]
    fn advanced_effort_only_uses_enter_to_open_the_submenu() {
        let advanced = Selection::idle("» Ask Codex to do anything\n  GPT-6.3-Astra ultra · /tmp").unwrap().menus();
        let more = PICK.replace("› 5.", "  5.").replace("  6.", "› 6.").replace("default · s session", "select");
        assert_eq!(advanced[1].distance(PICK), Some(1));
        assert_eq!(advanced[1].distance(&more), Some(0));
        assert_eq!(advanced[1].confirm(), "enter");
        assert_eq!(advanced[2].distance("Advanced Reasoning\n› 1. Max\n  2. Ultra\n enter default · s session · esc back"), Some(1));
        assert_eq!(advanced[2].distance("Advanced Reasoning\n  1. Max\n› 2. Ultra\n enter apply · s session · esc back"), Some(0));
        assert_eq!(advanced[2].confirm(), "s");
    }
}
