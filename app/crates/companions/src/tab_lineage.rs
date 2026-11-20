//! A waifu's tab when she has spawned other waifus: her chat on the left, theirs on the right (one row each, or the
//! chosen one's chat as wide as hers), joined by the Hub's dotted lineage lines.
use crate::chat::ChatView;
use crate::lineage_links::LineageLinks;
use crate::ui::{hex, parse_hex};
use crate::{DIM, EDGE, Main, TEXT};
use companion_hub::world::{Member, Pt, basename, worktree_label};
use gpui::prelude::*;
use gpui::{AnyElement, Context, Div, Entity, SharedString, Window, div, img, px};

/// The gap between her chat and theirs, where the lines run.
const GAP: f64 = 56.;
/// How far the lines reach into a chat's own margin on each side, so that they touch its frame.
const REACH: f64 = 24.;
/// The width the lines are drawn in.
const LINES_W: f64 = GAP + 2. * REACH;
/// The rows' column: its padding at the top, its heading, a row and the space between rows.
const TOP: f64 = 16.;
const HEAD: f64 = 28.;
const ROW: f64 = 76.;
const ROW_GAP: f64 = 10.;
/// The strip above a chosen waifu's chat, and the height the line to her chat runs at (about her portrait's).
const STRIP: f64 = 52.;
const CHAT_Y: f64 = 104.;

/// Where the lines run: from her chat to a trunk, and from it to each row; or straight to the chosen one's chat.
/// `scrolled`: how far the rows are scrolled down. Her line meets the trunk at the last row, or at the fourth when
/// there are more, so that it stays near the top of a long list.
pub(crate) fn segments(rows: usize, open: bool, scrolled: f64) -> Vec<(Pt, Pt)> {
    if open {
        return vec![(Pt { x: 0., y: CHAT_Y }, Pt { x: LINES_W, y: CHAT_Y })];
    }
    let ys: Vec<f64> = (0..rows).map(|i| TOP + HEAD + ROW_GAP + i as f64 * (ROW + ROW_GAP) + ROW / 2. - scrolled).collect();
    let (Some(first), Some(last)) = (ys.first().copied(), ys.last().copied()) else { return vec![] };
    let trunk = LINES_W / 2.;
    let stub = ys[rows.min(4) - 1];
    let mut lines = vec![(Pt { x: 0., y: stub }, Pt { x: trunk, y: stub })];
    if rows > 1 {
        // Up and down from where her line meets it.
        lines.push((Pt { x: trunk, y: stub }, Pt { x: trunk, y: first }));
        if last > stub {
            lines.push((Pt { x: trunk, y: stub }, Pt { x: trunk, y: last }));
        }
    }
    lines.extend(ys.iter().map(|y| (Pt { x: trunk, y: *y }, Pt { x: LINES_W, y: *y })));
    lines
}

impl Main {
    /// The waifus `parent` spawned that are on the field now.
    pub(crate) fn spawned_by(&self, parent: &Member, cx: &gpui::App) -> Vec<Member> {
        let key = parent.key();
        self.hub.read(cx).members().iter().filter(|m| m.parent == key && m.key() != key).cloned().collect()
    }

    /// A spawned waifu's chat takes the right side of her parent's tab.
    pub(crate) fn open_child_chat(&mut self, parent: &str, child: Member, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.chat(&child.terminal).unwrap_or_else(|| self.make_chat(&child, window, cx));
        view.update(cx, |v, cx| {
            v.set_terminal(false, cx);
            v.jump_to_bottom(cx);
            v.focus_input(window, cx);
        });
        self.child_chat = Some((parent.to_string(), child, view));
        cx.notify();
    }

    /// The chat shown beside her own in her tab, while that tab is in front (and no panel is in its place).
    pub(crate) fn shown_child_chat(&self) -> Option<&(String, Member, Entity<ChatView>)> {
        let Some(crate::tabs::Tab::Chat { member, terminal: false, .. }) = self.tabs.get(self.active_tab) else { return None };
        if self.chat_beside.as_ref().is_some_and(|(t, _)| *t == member.terminal) {
            return None;
        }
        self.child_chat.as_ref().filter(|(p, ..)| *p == member.terminal)
    }

    /// Her tab with the waifus she spawned beside her chat.
    pub(crate) fn lineage_body(
        &mut self,
        chat: Div,
        parent: &Member,
        children: Vec<Member>,
        links: Entity<LineageLinks>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // A chosen waifu who has left the field takes her chat with her.
        if self.child_chat.as_ref().is_some_and(|(p, m, _)| *p == parent.terminal && !children.iter().any(|c| c.terminal == m.terminal)) {
            self.child_chat = None;
        }
        let open = self.child_chat.as_ref().filter(|(p, ..)| *p == parent.terminal).map(|(_, m, v)| (m.clone(), v.clone()));
        let plate = self.roster.characters.get(&parent.character).map_or(gpui::rgb(0xd9a25b), |c| parse_hex(&c.plate));
        let reduced = self.settings.reduced_motion;
        let scrolled = -f64::from(self.lineage_scroll.offset().y);
        links.update(cx, |v, _| v.set(segments(children.len(), open.is_some(), scrolled), plate, reduced));
        let name = self.roster.characters.get(&parent.character).map_or(parent.character.clone(), |c| c.name.clone());
        let n = children.len();
        // Over both chats' outer margins, so that the lines reach their frames.
        let lines =
            div().id("lineage-links").w(px(LINES_W as f32)).ml(px(-REACH as f32)).mr(px(-REACH as f32)).h_full().flex_none().child(links);
        let right = match open {
            Some((_, view)) => div()
                .id("lineage-child")
                .h_full()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .child(
                    div().h(px(STRIP as f32)).flex_none().flex().items_center().px(px(8.)).child(
                        crate::panels::button("lineage-back".into(), format!("← Spawned by {name} · {n}"))
                            .relative()
                            .children(crate::probe::mark("lineage-back"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.child_chat = None;
                                cx.notify();
                            })),
                    ),
                )
                .child(div().flex_1().min_h_0().child(view.cached(gpui::StyleRefinement::default().size_full())))
                .into_any_element(),
            None => {
                let mut rows = div()
                    .id("lineage-rows")
                    .h_full()
                    .w(gpui::relative(0.38))
                    .flex_none()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.lineage_scroll)
                    .pt(px(TOP as f32))
                    .pr(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(ROW_GAP as f32))
                    .child(
                        div()
                            .h(px(HEAD as f32))
                            .flex_none()
                            .flex()
                            .items_center()
                            .text_color(hex(DIM))
                            .child(format!("Spawned by {name} · {n}")),
                    );
                for child in children {
                    rows = rows.child(self.lineage_row(&parent.terminal, child, cx));
                }
                rows.into_any_element()
            }
        };
        div().size_full().min_w_0().min_h_0().flex().child(chat).child(lines).child(right).into_any_element()
    }

    fn lineage_row(&self, parent: &str, child: Member, cx: &mut Context<Self>) -> AnyElement {
        let (label, face) = crate::party_cards::status(&child);
        let character = self.roster.characters.get(&child.character);
        let name = character.map_or(child.character.clone(), |c| c.name.clone());
        let plate = character.map_or(gpui::rgb(0xd9a25b), |c| parse_hex(&c.plate));
        let place = if child.name.is_empty() { worktree_label(basename(&child.worktree)).to_string() } else { child.name.clone() };
        let (parent, id) = (parent.to_string(), format!("lineage-row-{}", child.terminal));
        div()
            .id(SharedString::from(id.clone()))
            .relative()
            .h(px(ROW as f32))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(hex(EDGE))
            .bg(hex(0x1b1929))
            .hover(|d| d.bg(hex(0x26223a)))
            .cursor_pointer()
            .children(crate::probe::mark(&id))
            .child(img(crate::ui::portrait_path(&self.repo, &child.character, face, true)).size(px(52.)).rounded(px(6.)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_color(plate).text_size(px(15.)).truncate().child(name))
                    .child(div().text_color(hex(DIM)).text_size(px(12.)).truncate().child(format!("{label} · {place}"))),
            )
            .child(div().text_color(hex(TEXT)).child("›"))
            .on_click(cx.listener(move |this, _, window, cx| this.open_child_chat(&parent, child.clone(), window, cx)))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_run_from_her_chat_to_each_row_or_to_the_chosen_chat() {
        let three = segments(3, false, 0.);
        // A stub from her chat at the last row, the trunk up to the first, and a branch to each row.
        assert_eq!(three.len(), 5);
        assert_eq!(three[0].0.x, 0.);
        assert_eq!(three[0].1.x, LINES_W / 2.);
        let rows: Vec<f64> = three[2..].iter().map(|(a, _)| a.y).collect();
        assert_eq!(rows.len(), 3);
        assert!(rows.windows(2).all(|w| (w[1] - w[0] - (ROW + ROW_GAP)).abs() < 1e-9), "one branch per row, a row apart");
        assert!(three[2..].iter().all(|(_, b)| b.x == LINES_W), "each branch reaches the rows' side");
        assert_eq!(segments(1, false, 0.).len(), 2, "one row: no trunk");
        assert_eq!(segments(0, false, 0.).len(), 0);
        assert_eq!(segments(3, true, 0.), vec![(Pt { x: 0., y: CHAT_Y }, Pt { x: LINES_W, y: CHAT_Y })]);
        // Many rows: her line meets the trunk at the fourth, which runs up and down from there; scrolled, all move up.
        let ten = segments(10, false, 0.);
        // Her line, the trunk up and the trunk down, then the branches: the fourth branch is where her line is.
        assert_eq!(ten.len(), 3 + 10);
        assert_eq!(ten[0].0.y, ten[3 + 3].0.y);
        let scrolled = segments(10, false, 50.);
        assert!(ten.iter().zip(&scrolled).all(|(a, b)| (a.0.y - b.0.y - 50.).abs() < 1e-9));
    }
}
