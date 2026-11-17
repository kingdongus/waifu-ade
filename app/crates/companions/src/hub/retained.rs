//! Parts of the field that look the same from one frame to the next: a worktree's pill, a project's
//! title. The field is redrawn while anything walks; each of these is a view of its own, built from
//! a key. While the key stands still GPUI replays the view's last drawing instead of constructing,
//! laying out and painting its elements anew. The frame a key changes in, the part is drawn in the
//! field's own layout as it would be without this, so nothing is ever shown late.
//!
//! A part's key is all its builder gets to see. The builder cannot read the Hub: for its buttons
//! it is handed a `Wire`, which only turns an input event into a `HubEvent`. Whatever a part shows
//! therefore has to be in its key, and a key that leaves something out does not compile.
use super::{HubEvent, HubView, OpenPill};
use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Div, Entity, Pixels, StyleRefinement, WeakEntity, Window, div, px};
use std::collections::HashMap;
use std::rc::Rc;

/// What a part's builder may do with the Hub: have it emit an event when something is clicked,
/// and show or hide a pill's buttons.
pub(super) struct Wire<'a, 'b>(&'a Context<'b, HubView>);

impl Wire<'_, '_> {
    /// A listener that emits what `event` makes of the input.
    pub fn emits<E: ?Sized>(&self, event: impl Fn(&E) -> HubEvent + 'static) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        self.0.listener(move |_, input: &E, _, cx| cx.emit(event(input)))
    }

    /// A listener that shows the buttons of `pill`, or hides them if they show.
    pub fn toggles<E: ?Sized>(&self, pill: OpenPill) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        self.0.listener(move |hub, _: &E, _, cx| {
            hub.open_pill = if hub.open_pill.as_ref() == Some(&pill) { None } else { Some(pill.clone()) };
            cx.notify();
        })
    }

    /// A listener that hides the buttons of `pill`, if it is the one showing them.
    pub fn closes<E: ?Sized>(&self, pill: OpenPill) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        self.0.listener(move |hub, _: &E, _, cx| {
            if hub.open_pill.as_ref() == Some(&pill) {
                hub.open_pill = None;
                cx.notify();
            }
        })
    }
}

/// A part is built from its key alone. It returns its outermost box unplaced: where and how large
/// it is drawn is the caller's.
type Build = Rc<dyn Fn(&Wire) -> Div>;

/// GPUI snaps each box's edges to device pixels in the coordinates of its layout root, rounding
/// halves toward zero. A retained view is its own root, so content that overhangs its box (a glyph
/// taller than its button, centred) would sit at negative coordinates there and round the other way
/// than it does in the window. The view therefore starts this far up and left of the box, a whole
/// number of device pixels at any scale in use, and everything in it keeps positive coordinates.
const MARGIN: f32 = 64.;

pub(super) struct Retained {
    hub: WeakEntity<HubView>,
    build: Build,
    /// The box the content is laid out in: its width, and its height where the part has a fixed one.
    size: (Pixels, Option<Pixels>),
    /// How far into the view the box starts: `MARGIN` when retained, nothing when drawn in place.
    margin: f32,
}

impl Render for Retained {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let build = self.build.clone();
        let content = self.hub.update(cx, |_, cx| build(&Wire(cx))).unwrap_or_else(|_| div());
        boxed(content, (px(self.margin), px(self.margin)), self.size)
    }
}

/// A part's outermost box, placed.
fn boxed(content: Div, at: (Pixels, Pixels), size: (Pixels, Option<Pixels>)) -> Div {
    let content = content.absolute().left(at.0).top(at.1).w(size.0);
    match size.1 {
        Some(height) => content.h(height),
        None => content,
    }
}

/// One retained part and the key it was last built from.
struct Part<K> {
    view: Entity<Retained>,
    key: K,
    used: u64,
}

/// The retained parts of one kind, by name (a worktree's path, a project).
pub(super) struct Parts<K> {
    parts: HashMap<String, Part<K>>,
    frame: u64,
}

impl<K> Default for Parts<K> {
    fn default() -> Self {
        Self { parts: HashMap::new(), frame: 0 }
    }
}

impl<K: Clone + PartialEq + 'static> Parts<K> {
    /// A new field drawing begins: parts not asked for in the last one are dropped.
    pub fn begin(&mut self) {
        let frame = self.frame;
        self.parts.retain(|_, p| p.used == frame);
        self.frame += 1;
    }

    /// The part `name` showing `key`, as an absolutely placed box at `at` of `size` (no height: as tall
    /// as its content). With the key of the last frame the view is retained: GPUI replays it, or
    /// draws it again at once if its box moved or changed size. With a new key it is drawn in place,
    /// uncached; GPUI keeps no earlier drawing of a view across such a frame, so the next one starts
    /// from what is shown now.
    #[allow(clippy::too_many_arguments)]
    pub fn element(
        &mut self,
        name: &str,
        key: K,
        build: fn(&K, &Wire) -> Div,
        at: (Pixels, Pixels),
        size: (Pixels, Option<Pixels>),
        cx: &mut Context<HubView>,
    ) -> AnyElement {
        let frame = self.frame;
        let builder = |key: K| -> Build { Rc::new(move |wire| build(&key, wire)) };
        let (view, steady) = match self.parts.get_mut(name) {
            Some(part) => {
                part.used = frame;
                let steady = part.key == key;
                if !steady {
                    part.key = key.clone();
                }
                // No notification: an unchanged view is replayed whatever its fields say, and a
                // changed one is drawn in place below.
                part.view.update(cx, |v, _| {
                    v.size = size;
                    v.margin = if steady { MARGIN } else { 0. };
                    if !steady {
                        v.build = builder(key);
                    }
                });
                (part.view.clone(), steady)
            }
            None => {
                let hub = cx.weak_entity();
                let view = cx.new(|_| Retained { hub, build: builder(key.clone()), size, margin: MARGIN });
                self.parts.insert(name.to_owned(), Part { view: view.clone(), key, used: frame });
                (view, true)
            }
        };
        let place = div().absolute().left(at.0).top(at.1);
        if steady {
            let (w, h) = (size.0 + px(2. * MARGIN), size.1.unwrap_or(px(0.)) + px(2. * MARGIN));
            place.child(view.cached(StyleRefinement::default().absolute().left(px(-MARGIN)).top(px(-MARGIN)).w(w).h(h)))
        } else {
            place.child(view)
        }
        .into_any_element()
    }
}
