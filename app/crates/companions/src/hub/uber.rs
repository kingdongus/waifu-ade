//! Bounded, unlit Uber artwork. No authority over sessions or system power.
use crate::hub::HubView;
use crate::ui::hex;
use companion_hub::world::{Pt, Viewport};
use gpui::prelude::*;
use gpui::{AnyElement, Hsla, Window, div, img, px};
use image::{
    Frame, RgbaImage,
    imageops::{FilterType, overlay, resize},
};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

pub(super) struct Effects {
    pub state: companion_hub::uber::State,
    last: Instant,
    images: HashMap<String, Arc<gpui::RenderImage>>,
    ground: RgbaImage,
    clipped: HashMap<String, (Vec<[i32; 2]>, Arc<gpui::RenderImage>)>,
    pub held: bool,
    pub failed: bool,
    pub target: Option<String>,
    cycled: bool,
    pub focus: gpui::FocusHandle,
    pub eligible: HashSet<String>,
    pub visible: usize,
    pub particles: usize,
}
fn tint(mut im: RgbaImage, color: u32, alpha: f32) -> RgbaImage {
    for p in im.pixels_mut() {
        p[0] = (color >> 16) as u8;
        p[1] = (color >> 8) as u8;
        p[2] = color as u8;
        p[3] = (p[3] as f32 * alpha) as u8;
    }
    im
}
fn render(mut im: RgbaImage) -> Arc<gpui::RenderImage> {
    for p in im.pixels_mut() {
        p.0.swap(0, 2);
    }
    Arc::new(gpui::RenderImage::new(vec![Frame::new(im)]))
}
fn picture(im: Arc<gpui::RenderImage>, r: [f64; 4], alpha: f64) -> AnyElement {
    div()
        .absolute()
        .left(px(r[0] as f32))
        .top(px(r[1] as f32))
        .w(px(r[2] as f32))
        .h(px(r[3] as f32))
        .opacity(alpha.clamp(0., 1.) as f32)
        .child(img(im).size_full().object_fit(gpui::ObjectFit::Fill))
        .into_any_element()
}
impl Effects {
    pub fn new(repo: &std::path::Path, focus: gpui::FocusHandle) -> Self {
        let mut images = HashMap::new();
        let root = repo.join("app/assets/uber");
        for (file, color) in [
            ("effects/ground_sigil", 0xd84659),
            ("effects/sigil_core", 0xf0dfc2),
            ("effects/aura_arcs", 0xd84659),
            ("effects/particle_shard", 0xf0dfc2),
            ("effects/particle_ember", 0xd84659),
            ("effects/bottom_glow", 0x731b34),
            ("effects/ground_spill", 0xd84659),
            ("effects/lightning_01", 0xd84659),
            ("effects/lightning_02", 0xd84659),
            ("effects/lightning_03", 0xd84659),
            ("ui/awake_sigil", 0xf0dfc2),
        ] {
            if let Ok(im) = image::open(root.join(format!("{file}.png"))) {
                let colored = tint(im.into_rgba8(), color, 1.);
                let mut glow = image::imageops::blur(&colored, 2.0);
                overlay(&mut glow, &colored, 0, 0);
                images.insert(file.into(), render(glow));
            }
        }
        // Compose one ground pass, then clip its coverage to the actual projected island polygon.
        let mut ground = RgbaImage::new(180, 90);
        for (file, color, alpha, w, h, x, y) in [
            ("ground_spill", 0xd84659, 0.48, 180, 90, 0, 0),
            ("ground_sigil", 0xd84659, 1., 144, 72, 18, 9),
            ("sigil_core", 0xf0dfc2, 1., 144, 72, 18, 9),
        ] {
            if let Ok(im) = image::open(root.join(format!("effects/{file}.png"))) {
                let colored = resize(&tint(im.into_rgba8(), color, alpha), w, h, FilterType::Triangle);
                if file != "ground_spill" {
                    overlay(&mut ground, &image::imageops::blur(&colored, 2.), x, y);
                }
                overlay(&mut ground, &colored, x, y);
            }
        }
        Self {
            state: Default::default(),
            last: Instant::now(),
            images,
            ground,
            clipped: HashMap::new(),
            held: false,
            failed: false,
            target: None,
            cycled: false,
            focus,
            eligible: HashSet::new(),
            visible: 0,
            particles: 0,
        }
    }
    pub fn set(&mut self, ids: BTreeSet<String>, reduced: bool) {
        self.state.set(ids, reduced);
        if self.target.as_ref().is_none_or(|id| !self.state.ids.contains(id)) {
            self.target = self.state.ids.first().cloned();
            self.cycled = false;
        }
    }
    pub fn step(&mut self, shown: bool, reduced: bool, window: &mut Window) {
        let dt = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        if shown {
            self.state.step(dt, reduced);
        }
        self.visible = 0;
        self.particles = 0;
        self.clipped.retain(|id, (_, im)| {
            if self.state.local(id, reduced) > 0. {
                true
            } else {
                let _ = window.drop_image(im.clone());
                false
            }
        });
    }
    pub fn retain_visible(&mut self, window: &mut Window) {
        self.clipped.retain(|id, (_, im)| {
            if self.eligible.contains(id) {
                true
            } else {
                let _ = window.drop_image(im.clone());
                false
            }
        });
    }
    fn draw(&self, name: &str, r: [f64; 4], alpha: f64) -> AnyElement {
        self.images.get(name).filter(|_| alpha > 0.).map_or_else(|| div().into_any_element(), |im| picture(im.clone(), r, alpha))
    }
    #[allow(clippy::too_many_arguments)]
    pub fn local(
        &mut self,
        id: &str,
        foot: Pt,
        polygon: Vec<[i32; 2]>,
        scale: f64,
        projection: f64,
        unit: f64,
        reduced: bool,
        window: &mut Window,
    ) -> AnyElement {
        let g = self.state.local(id, reduced);
        if g <= 0. || self.visible >= 8 {
            return div().into_any_element();
        }
        self.visible += 1;
        let at = [
            (foot.x - 90. * unit) * scale,
            (foot.y - 90. * unit * projection) * scale,
            180. * unit * scale,
            180. * unit * projection * scale,
        ];
        let im = if let Some((old, im)) = self.clipped.get(id).filter(|(old, _)| old == &polygon) {
            let _ = old;
            im.clone()
        } else {
            let mut im = self.ground.clone();
            let mut xs = Vec::with_capacity(polygon.len());
            for y in 0..im.height() {
                companion_hub::uber::ground_spans(&polygon, y as f64 + 0.5, &mut xs);
                for x in 0..im.width() {
                    if !xs.as_chunks::<2>().0.iter().any(|span| x as f64 + 0.5 >= span[0] && x as f64 + 0.5 < span[1]) {
                        im.get_pixel_mut(x, y)[3] = 0;
                    }
                }
            }
            let im = render(im);
            if let Some((_, old)) = self.clipped.insert(id.into(), (polygon, im.clone())) {
                let _ = window.drop_image(old);
            }
            im
        };
        let arcs = if reduced { 0.35 } else { 0.55 + 0.15 * (self.state.seconds * 1.4).sin() };
        div()
            .absolute()
            .size_0()
            .child(picture(im, at, g))
            .child(self.draw(
                "effects/aura_arcs",
                [(foot.x - 64. * unit) * scale, (foot.y - 182. * unit) * scale, 128. * unit * scale, 192. * unit * scale],
                g * arcs,
            ))
            .into_any_element()
    }
    pub fn sparks(&mut self, id: &str, foot: Pt, scale: f64, unit: f64, reduced: bool) -> AnyElement {
        let g = self.state.local(id, reduced);
        let mut out = div().absolute().size_0();
        if reduced || g <= 0. {
            return out.into_any_element();
        }
        let seed = id.bytes().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) as f64 / 4294967296.;
        let n = (36 / self.eligible.len().max(1)).min(18).min(36usize.saturating_sub(self.particles)); // reserve twelve edge embers
        for i in 0..n {
            let u = (self.state.seconds / 2.6 + i as f64 * 0.618 + seed).fract();
            let x = foot.x + (i as f64 * 2.399 + seed).sin() * 38. * unit * (1. - u * 0.4);
            let y = foot.y - 24. * unit - u * 148. * unit;
            let shard = i % 4 == 0;
            out = out.child(self.draw(
                if shard { "effects/particle_shard" } else { "effects/particle_ember" },
                [x * scale, y * scale, if shard { 6. } else { 2. } * scale, 8. * scale],
                (u * std::f64::consts::PI).sin() * g * 0.8,
            ));
        }
        self.particles += n;
        out.into_any_element()
    }
    pub fn distant(&self, view: Viewport, reduced: bool) -> AnyElement {
        let a = self.state.lightning(reduced);
        let variant = 1 + (self.state.seconds / 6.) as usize % 3;
        div()
            .absolute()
            .size_full()
            .child(self.draw(
                &format!("effects/lightning_{variant:02}"),
                [view.width * 0.02, view.height * 0.08, view.width * 0.39, view.width * 0.195],
                a * 0.6,
            ))
            .child(self.draw("effects/lightning_02", [view.width * 0.58, view.height * 0.18, view.width * 0.39, view.width * 0.195], a))
            .into_any_element()
    }
    pub fn edge(&self, view: Viewport, inset: f64, reduced: bool) -> AnyElement {
        let g = self.state.gain(reduced);
        let bottom = view.height - inset;
        let height = view.height * 0.18;
        let mut out = div()
            .absolute()
            .size_full()
            .child(self.draw("effects/bottom_glow", [0., bottom - height, view.width, height], g * 0.58))
            .child(self.draw("effects/ground_spill", [-view.width * 0.2, bottom - height * 0.6, view.width * 0.5, height * 0.6], g * 0.18))
            .child(self.draw("effects/ground_spill", [view.width * 0.7, bottom - height * 0.6, view.width * 0.5, height * 0.6], g * 0.18))
            .child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px((bottom - 2.) as f32))
                    .w(px(view.width as f32))
                    .h(px(2.))
                    .bg(Hsla { a: (g * 0.95) as f32, ..hex(0xd84659).into() }),
            );
        if !reduced && g > 0. {
            for i in 0..12 {
                let u = (self.state.seconds * 0.22 + i as f64 * 0.173).fract();
                out = out.child(self.draw(
                    "effects/particle_ember",
                    [(i as f64 * 113. + 17.) % view.width, bottom - 5. - u * height * 0.65, 2., 6.],
                    (u * std::f64::consts::PI).sin() * g * 0.45,
                ));
            }
        }
        out.into_any_element()
    }
    fn panel(&mut self, repo: &std::path::Path, w: u32, h: u32, window: &mut Window) -> AnyElement {
        let d = window.scale_factor();
        let key = format!("panel:{w}:{h}:{d}");
        if !self.images.contains_key(&key) {
            let path = repo.join("app/assets/uber/ui");
            let mut im = companion_hub::rpg_ui::light_slice(
                &image::open(path.join("awake_panel.png")).unwrap().into_rgba8(),
                w,
                h,
                [16; 4],
                (8. * d).round() as u32,
                true,
            );
            let seam = companion_hub::rpg_ui::light_slice(
                &image::open(path.join("awake_seam_crimson.png")).unwrap().into_rgba8(),
                w,
                h,
                [16; 4],
                (8. * d).round() as u32,
                false,
            );
            overlay(&mut im, &seam, 0, 0);
            self.images.retain(|k, im| {
                if !k.starts_with("panel:") {
                    true
                } else {
                    let _ = window.drop_image(im.clone());
                    false
                }
            });
            self.images.insert(key.clone(), render(im));
        }
        picture(self.images[&key].clone(), [0., 0., w as f64 / d as f64, h as f64 / d as f64], 1.)
    }
}
impl HubView {
    pub(super) fn cycle_awake(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<_> = self.uber_fx.state.ids.iter().cloned().collect();
        if ids.is_empty() {
            return;
        }
        let at = self.uber_fx.target.as_ref().and_then(|t| ids.iter().position(|id| id == t)).unwrap_or(0);
        let id = ids[(at + usize::from(self.uber_fx.cycled)) % ids.len()].clone();
        self.uber_fx.target = Some(id.clone());
        self.uber_fx.cycled = true;
        if let Some(m) = self.members.iter().find(|m| m.key() == id) {
            let t = m.terminal.clone();
            self.focus_member(&t, cx);
        }
    }
    pub(super) fn awake_plaque(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(id) = self.uber_fx.target.clone() else {
            return div().into_any_element();
        };
        let Some(m) = self.members.iter().find(|m| m.key() == id) else {
            return div().into_any_element();
        };
        let name = self.roster.characters.get(&m.character).map_or(m.character.clone(), |c| c.name.clone());
        let n = self.uber_fx.state.ids.len();
        // One source is named; several are counted, and activating the plaque visits them in turn.
        let label = if n > 1 { format!("{n} sources") } else { name.clone() };
        let status = if self.uber_fx.held {
            "System sleep prevented"
        } else if self.uber_fx.failed {
            "Sleep prevention unavailable"
        } else {
            "Sleep prevention pending"
        };
        // One size whatever it says: a long name is cut short rather than widening or wrapping the plaque.
        let w = 220_f64.min((self.viewport.width - 24.).max(1.));
        // That sleep is held off is what Ubermode is, and is said in the tooltip; only a state that is not that
        // has a line of its own.
        let shown = (!self.uber_fx.held).then_some(status);
        // Padding 2 × 16 inside the frame, the title's line (20) and the label's (17); a status line adds 16.
        // The words are centred in that height, so the frame's edge never crowds them.
        let h = 32. + 20. + 17. + if shown.is_some() { 16. } else { 0. };
        let d = window.scale_factor();
        let panel = self.uber_fx.panel(&self.repo, (w * d as f64).round() as u32, (h * d as f64).round() as u32, window);
        let icon = self.uber_fx.draw("ui/awake_sigil", [0., 0., 32., 32.], 1.);
        let narrow = self.viewport.width < 540.;
        div()
            .id("cam-awake")
            .absolute()
            .left(px(12.))
            .bottom(px((self.menu_inset + if narrow { 82. } else { 12. }) as f32))
            .w(px(w as f32))
            .min_h(px(h as f32))
            .cursor_pointer()
            .aria_label(if n > 1 {
                format!("Ubermode on. {status}. {n} sources: locate them in turn.")
            } else {
                format!("Ubermode on. {status}. Locate {name}.")
            })
            .track_focus(&self.uber_fx.focus)
            .tab_index(0)
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(hex(0xf0dfc2)))
            .opacity(0.94)
            .hover(|d| d.opacity(1.))
            .active(|d| d.opacity(0.88))
            .tooltip(move |window, cx| {
                gpui_component::tooltip::Tooltip::new(if n > 1 {
                    format!("Ubermode on. {status}. {n} sources: click to locate them in turn.")
                } else {
                    format!("Ubermode on. {status}. Locate {name}.")
                })
                .build(window, cx)
            })
            .child(panel)
            .child(
                div()
                    .relative()
                    .h(px(h as f32))
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(div().relative().w(px(32.)).h(px(32.)).flex_shrink_0().child(icon))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .text_color(hex(0xf0dfc2))
                            .child(div().text_size(px(15.)).child("UBER MODE"))
                            .children(shown.map(|status| div().text_size(px(11.)).child(status)))
                            .child(div().text_size(px(12.)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(label)),
                    ),
            )
            .on_click(cx.listener(|h, ev: &gpui::ClickEvent, window, cx| {
                if ev.is_keyboard() {
                    return; // Enter and Space act as they go down: not again as they come up.
                }
                h.uber_fx.focus.focus(window, cx);
                h.cycle_awake(cx)
            }))
            .on_key_down(cx.listener(|h, ev: &gpui::KeyDownEvent, _, cx| {
                if matches!(ev.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    h.cycle_awake(cx);
                }
            }))
            .into_any_element()
    }
}
