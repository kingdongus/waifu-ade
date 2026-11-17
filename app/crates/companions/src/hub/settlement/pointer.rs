//! Which Hearth building the pointer is on, and which buildings were last drawn outlined.
//!
//! A building answers the pointer through the strips of its silhouette. Strips overlap by a device
//! pixel and buildings can overlap. Resolve occupied strips in paint order so a background
//! strip entering later cannot steal hover from the foreground building.
use companion_hub::hearth::Target;
use std::collections::HashSet;

#[derive(Default)]
pub(in crate::hub) struct Pointer {
    hovered: Option<Target>,
    /// Back to front, matching the building art and interaction layers.
    paint_order: Vec<Target>,
    /// The strips the pointer is in: (building, strip).
    strips: HashSet<(Target, usize)>,
    /// What the cached settlement and the Beacon last painted with an outline.
    outlined: HashSet<Target>,
}

impl Pointer {
    pub fn hovered(&self) -> Option<Target> {
        self.hovered
    }

    pub fn set_paint_order(&mut self, targets: impl IntoIterator<Item = Target>) {
        self.paint_order = targets.into_iter().collect();
    }

    fn resolve(&mut self) -> bool {
        let next = self.paint_order.iter().rev().copied().find(|target| self.strips.iter().any(|(t, _)| t == target));
        self.set(next)
    }

    /// The pointer came into a strip. True when the hovered building changed.
    pub fn enter(&mut self, target: Target, strip: usize) -> bool {
        self.strips.insert((target, strip));
        self.resolve()
    }

    /// The pointer left a strip. True when the hovered building changed.
    pub fn leave(&mut self, target: Target, strip: usize) -> bool {
        self.strips.remove(&(target, strip));
        self.resolve()
    }

    fn set(&mut self, next: Option<Target>) -> bool {
        let changed = self.hovered != next;
        self.hovered = next;
        changed
    }

    /// The Hub was hidden, and a hidden Hub gets no mouse-leave. True when something was hovered,
    /// so the settlement has to be drawn again.
    pub fn forget(&mut self) -> bool {
        let held = self.hovered.take().is_some() || !self.strips.is_empty();
        self.strips.clear();
        // Nothing of the Hearth is on screen now, and it is drawn afresh when it is again.
        self.outlined.clear();
        held
    }

    /// The buildings' art changed (a Beacon stage): the strips are other strips now, and the
    /// Beacon's shape is another shape.
    pub fn art_changed(&mut self) {
        self.strips.clear();
        if self.hovered == Some(Target::Beacon) {
            self.hovered = None;
        }
    }

    /// The Hearth is out of view.
    pub fn out_of_view(&mut self) {
        self.outlined.clear();
        self.strips.clear();
        self.hovered = None;
    }

    /// The settlement is drawn again, with these buildings outlined. The animated Beacon reports
    /// its own outline.
    pub fn settlement_drawn(&mut self, outlined: impl IntoIterator<Item = Target>) {
        self.outlined.retain(|t| *t == Target::Beacon);
        self.outlined.extend(outlined);
    }

    pub fn beacon_drawn(&mut self, outlined: bool) {
        if outlined {
            self.outlined.insert(Target::Beacon);
        } else {
            self.outlined.remove(&Target::Beacon);
        }
    }

    /// Pointer state and what was last painted, for the self-test.
    pub fn debug(&self) -> String {
        let outlined: Vec<_> = Target::ALL.into_iter().filter(|t| self.outlined.contains(t)).map(Target::id).collect();
        format!(
            "hovered={} outlined={}",
            self.hovered.map_or("none", Target::id),
            if outlined.is_empty() { "none".into() } else { outlined.join(",") }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Target::{Archive, Beacon, Tavern};

    fn pointer() -> Pointer {
        let mut p = Pointer::default();
        p.set_paint_order([Beacon, Tavern, Archive]);
        p
    }

    #[test]
    fn entering_claims_and_the_last_strip_left_gives_up() {
        let mut p = pointer();
        assert!(p.enter(Tavern, 0));
        assert!(!p.enter(Tavern, 1), "a second strip of the same building changes nothing");
        assert!(!p.leave(Tavern, 0), "one strip is still under the pointer");
        assert_eq!(p.hovered(), Some(Tavern));
        assert!(p.leave(Tavern, 1));
        assert_eq!(p.hovered(), None);
    }

    /// Strips of two buildings overlap: the pointer enters the next building before the leave of
    /// the last one arrives. The late leave must not take the hover from the building entered.
    #[test]
    fn a_late_leave_keeps_the_building_just_entered() {
        let mut p = pointer();
        p.enter(Tavern, 3);
        assert!(p.enter(Archive, 0));
        assert!(!p.leave(Tavern, 3));
        assert_eq!(p.hovered(), Some(Archive));
    }

    /// The other order: the leave arrives first, then the enter.
    #[test]
    fn leave_then_enter_moves_the_hover() {
        let mut p = pointer();
        p.enter(Tavern, 3);
        assert!(p.leave(Tavern, 3));
        assert!(p.enter(Archive, 0));
        assert_eq!(p.hovered(), Some(Archive));
    }

    #[test]
    fn overlapping_buildings_keep_foreground_hover_across_strip_changes() {
        let mut p = pointer();
        p.enter(Tavern, 0);
        p.enter(Archive, 0);
        assert!(!p.enter(Tavern, 1), "background strip cannot steal hover");
        assert!(!p.leave(Tavern, 0));
        assert!(!p.enter(Archive, 1));
        assert!(!p.leave(Archive, 0));
        assert_eq!(p.hovered(), Some(Archive));
        assert!(p.leave(Archive, 1));
        assert_eq!(p.hovered(), Some(Tavern), "exiting foreground reveals occupied background");
    }

    #[test]
    fn foreground_wins_regardless_of_enter_order() {
        for order in [[Tavern, Archive], [Archive, Tavern]] {
            let mut p = pointer();
            for target in order {
                p.enter(target, 0);
            }
            assert_eq!(p.hovered(), Some(Archive));
        }
    }

    #[test]
    fn a_hidden_hub_forgets_the_hover_and_the_outlines() {
        let mut p = pointer();
        assert!(!p.forget(), "nothing was hovered");
        p.enter(Archive, 2);
        p.settlement_drawn([Archive]);
        assert_eq!(p.debug(), "hovered=archive outlined=archive");
        assert!(p.forget());
        assert_eq!(p.debug(), "hovered=none outlined=none");
        // The strip's leave never arrives; the next enter starts clean.
        assert!(p.enter(Tavern, 0));
        assert!(p.leave(Tavern, 0));
        assert_eq!(p.hovered(), None);
    }

    #[test]
    fn a_new_beacon_stage_drops_its_hover_but_not_a_buildings() {
        let mut p = pointer();
        p.enter(Beacon, 5);
        p.art_changed();
        assert_eq!(p.hovered(), None);
        p.enter(Tavern, 1);
        p.art_changed();
        assert_eq!(p.hovered(), Some(Tavern));
        // Its old strip is gone, so the first strip left gives the hover up.
        p.enter(Tavern, 4);
        assert!(p.leave(Tavern, 4));
    }

    #[test]
    fn the_beacon_keeps_its_own_outline_across_a_settlement_drawing() {
        let mut p = pointer();
        p.enter(Beacon, 0);
        p.beacon_drawn(true);
        p.settlement_drawn([]);
        assert_eq!(p.debug(), "hovered=beacon outlined=beacon");
        p.enter(Tavern, 0);
        p.settlement_drawn([Tavern]);
        assert_eq!(p.debug(), "hovered=tavern outlined=tavern,beacon");
        p.beacon_drawn(false);
        assert_eq!(p.debug(), "hovered=tavern outlined=tavern");
        p.out_of_view();
        assert_eq!(p.debug(), "hovered=none outlined=none");
    }
}
