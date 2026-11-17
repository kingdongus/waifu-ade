//! When the field is laid out again. Packing the islands is costly, so it is done only when the
//! field's shape changes: the window's size in coarse steps, the projects, their worktrees, and
//! which characters stand in each. A companion changing state or a worktree being renamed keeps
//! the shape.
use companion_hub::world::{Group, Viewport};

/// The window's size in 16 px steps: a live resize packs the field again a few times, not at
/// every pixel.
pub(super) fn steps(viewport: Viewport) -> [i64; 2] {
    [(viewport.width / 16.0).round() as i64, (viewport.height / 16.0).round() as i64]
}

/// A worktree's folder and the characters standing in it.
type Clearing = (String, Vec<String>);

/// Who stands where: the projects, their worktrees and the characters in each, in the order they
/// are grouped. With the window's size this is what the packing is keyed by. The packing reads
/// more than this (the sprites' bounds, the island growth setting, each island's biome and its
/// life): a change to one of those has to ask for a new packing with `Staleness::pack_again`.
/// Two shapes are not compared with each other: `describes` is the one definition of sameness.
#[derive(Clone, Debug)]
pub(super) struct Shape(Vec<(String, Vec<Clearing>)>);

impl Shape {
    pub fn of(groups: &[Group]) -> Self {
        Self(
            groups
                .iter()
                .map(|g| {
                    let camps = g.camps.iter().map(|c| (c.path.clone(), c.members.iter().map(|m| m.character.clone()).collect()));
                    (g.project.clone(), camps.collect())
                })
                .collect(),
        )
    }

    /// Whether this is the shape of `groups`, without building theirs.
    fn describes(&self, groups: &[Group]) -> bool {
        self.0.len() == groups.len()
            && self.0.iter().zip(groups).all(|((project, camps), g)| {
                *project == g.project
                    && camps.len() == g.camps.len()
                    && camps.iter().zip(&g.camps).all(|((path, characters), c)| {
                        *path == c.path
                            && characters.len() == c.members.len()
                            && characters.iter().zip(&c.members).all(|(character, m)| *character == m.character)
                    })
            })
    }
}

/// What of the prepared field is out of date.
pub(super) struct Staleness {
    /// The companions, a setting or an island's life changed: the field is prepared again.
    world: bool,
    /// The islands' terrain moved: the field is prepared again, in the shape it has.
    geometry: bool,
    /// The window's size the field was last prepared for, and with that packed for.
    size: [i64; 2],
    /// The shape the field was last packed in; none forces packing.
    shape: Option<Shape>,
}

impl Default for Staleness {
    fn default() -> Self {
        Self { world: true, geometry: false, size: [0; 2], shape: None }
    }
}

impl Staleness {
    /// The companions or what is shown of them changed.
    pub fn world_changed(&mut self) {
        self.world = true;
    }

    /// Something the packing depends on beyond its shape changed (an island reseeded or born,
    /// growth switched, a biome chosen): pack again whatever the shape.
    pub fn pack_again(&mut self) {
        self.world = true;
        self.shape = None;
    }

    pub fn geometry_changed(&mut self) {
        self.geometry = true;
    }

    /// Whether the field has to be prepared for a window of this size. `more` is any other reason
    /// the caller has.
    pub fn due(&self, viewport: Viewport, more: bool) -> bool {
        self.world || self.geometry || steps(viewport) != self.size || more
    }

    /// Whether the field has to be packed for these groups in a window of this size. Asked while
    /// preparing, before `prepared`.
    pub fn packing_due(&self, groups: &[Group], viewport: Viewport) -> bool {
        steps(viewport) != self.size || !self.shape.as_ref().is_some_and(|shape| shape.describes(groups))
    }

    /// The field was packed in this shape.
    pub fn packed(&mut self, shape: Shape) {
        self.shape = Some(shape);
    }

    /// The field was prepared for a window of this size.
    pub fn prepared(&mut self, viewport: Viewport) {
        self.world = false;
        self.geometry = false;
        self.size = steps(viewport);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_hub::world::{self, Member};

    const VIEW: Viewport = Viewport { width: 1200., height: 800. };

    fn member(terminal: &str, character: &str, project: &str, worktree: &str) -> Member {
        serde_json::from_value(serde_json::json!({
            "terminal": terminal, "character": character, "project": project, "worktree": worktree
        }))
        .unwrap()
    }

    fn shape(members: &[Member]) -> Shape {
        Shape::of(&world::group(members))
    }

    #[test]
    fn state_news_and_names_keep_the_shape() {
        let a = [member("t1", "mina", "/p", "/p"), member("t2", "boggi", "/p", "/p/w")];
        let mut b = a.clone();
        b[0].state = Some("working".into());
        b[0].news = true;
        b[1].name = "renamed".into();
        b[1].spawn = "s2".into();
        assert!(shape(&a).describes(&world::group(&b)));
    }

    #[test]
    fn who_stands_where_is_the_shape() {
        let a = [member("t1", "mina", "/p", "/p"), member("t2", "boggi", "/p", "/p/w")];
        let base = shape(&a);
        let others: [Vec<Member>; 5] = [
            // Another character in the same place: a larger sprite needs a larger clearing.
            vec![member("t1", "yuki", "/p", "/p"), a[1].clone()],
            // One more companion, another worktree, another project, one fewer.
            vec![a[0].clone(), a[1].clone(), member("t3", "mina", "/p", "/p")],
            vec![a[0].clone(), member("t2", "boggi", "/p", "/p/other")],
            vec![a[0].clone(), member("t2", "boggi", "/q", "/q")],
            a[..1].to_vec(),
        ];
        for other in &others {
            assert!(shape(other).describes(&world::group(other)), "a shape describes what it was made of");
            assert!(!base.describes(&world::group(other)));
        }
    }

    #[test]
    fn the_window_counts_in_16_px_steps() {
        assert_eq!(steps(VIEW), steps(Viewport { width: 1207., height: 795. }));
        assert_ne!(steps(VIEW), steps(Viewport { width: 1216., height: 800. }));
        assert_eq!(steps(Viewport { width: 1208., height: 792. }), [76, 50], "halves round away from zero");
    }

    #[test]
    fn the_field_is_prepared_first_and_then_only_for_a_reason() {
        let mut stale = Staleness::default();
        assert!(stale.due(VIEW, false));
        stale.prepared(VIEW);
        assert!(!stale.due(VIEW, false));
        assert!(stale.due(VIEW, true), "the caller's own reason");
        assert!(!stale.due(Viewport { width: 1203., height: 800. }, false), "within a step");
        assert!(stale.due(Viewport { width: 1300., height: 800. }, false));
        stale.world_changed();
        assert!(stale.due(VIEW, false));
        stale.prepared(VIEW);
        stale.geometry_changed();
        assert!(stale.due(VIEW, false));
    }

    #[test]
    fn the_field_is_packed_for_a_new_shape_a_new_size_and_when_asked_to() {
        let a = world::group(&[member("t1", "mina", "/p", "/p")]);
        let b = world::group(&[member("t1", "mina", "/p", "/p"), member("t2", "boggi", "/p", "/p")]);
        let mut stale = Staleness::default();
        // As `prepare` does it: asked while preparing, recorded once packed.
        let prepare = |stale: &mut Staleness, groups: &[world::Group], viewport| {
            let pack = stale.packing_due(groups, viewport);
            if pack {
                stale.packed(Shape::of(groups));
            }
            stale.prepared(viewport);
            pack
        };
        assert!(prepare(&mut stale, &a, VIEW));
        assert!(!prepare(&mut stale, &a, VIEW));
        // A world change alone keeps the packing.
        stale.world_changed();
        assert!(!prepare(&mut stale, &a, VIEW));
        assert!(prepare(&mut stale, &b, VIEW));
        // A resize within a step keeps it; across one it does not.
        assert!(!prepare(&mut stale, &b, Viewport { width: 1203., height: 800. }));
        assert!(prepare(&mut stale, &b, Viewport { width: 900., height: 600. }));
        // An island reseeded: same shape, packed again.
        stale.pack_again();
        assert!(stale.due(Viewport { width: 900., height: 600. }, false));
        assert!(prepare(&mut stale, &b, Viewport { width: 900., height: 600. }));
    }

    /// A shape is recorded only once the field is packed in it: a packing that did not happen is
    /// still due.
    #[test]
    fn a_packing_that_was_not_recorded_stays_due() {
        let a = world::group(&[member("t1", "mina", "/p", "/p")]);
        let mut stale = Staleness::default();
        stale.prepared(VIEW);
        assert!(stale.packing_due(&a, VIEW));
        assert!(stale.packing_due(&a, VIEW));
        stale.packed(Shape::of(&a));
        assert!(!stale.packing_due(&a, VIEW));
    }

    /// The size the field is packed for is the size it was last prepared for, so the packing is
    /// asked about before a preparation is recorded, as `prepare` does.
    #[test]
    fn a_resize_is_seen_until_the_preparation_is_recorded() {
        let a = world::group(&[member("t1", "mina", "/p", "/p")]);
        let wide = Viewport { width: 1600., height: 800. };
        let mut stale = Staleness::default();
        stale.packed(Shape::of(&a));
        stale.prepared(VIEW);
        assert!(stale.due(wide, false));
        assert!(stale.packing_due(&a, wide));
        stale.prepared(wide);
        assert!(!stale.packing_due(&a, wide));
    }
}
