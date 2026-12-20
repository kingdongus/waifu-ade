//! The Hub's frame: the backdrop, the field, the layers over it, and the pointer and scroll input they take.
use super::lighting::lighting_lab;
use super::{EDGE, GOLD, HubView, PANEL, color, part, poly, rgba, size_px};
use crate::ui::hex;
use companion_hub::islands::blend;
use companion_hub::particles::Sprite;
use companion_hub::scene::{abyss_stars, drifting_frame, quiet_opacity, shapes};
use companion_hub::world::{Camera, Pt, Viewport};
use gpui::prelude::*;
use gpui::{
    Bounds, BoxShadow, Context, Corners, DispatchPhase, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent,
    Pixels, ScrollEvent, Window, canvas, div, fill, point, px, size,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The abyss's sixteen bands: the same colours every frame.
pub(super) fn abyss_bands() -> &'static [Hsla; 16] {
    static BANDS: std::sync::OnceLock<[Hsla; 16]> = std::sync::OnceLock::new();
    BANDS.get_or_init(|| std::array::from_fn(|i| color(&blend("#080e19", "#171525", i as f64 / 15.0), 1.0)))
}

pub(super) type Stars = Rc<Vec<(f64, f64, f64, &'static str, f64)>>;

/// The fixed stars for a view of this size: seeded, so recomputed only when the view is resized.
pub(super) fn fixed_stars(w: f64, h: f64) -> Stars {
    thread_local! {
        static STARS: RefCell<Option<((u64, u64), Stars)>> = const { RefCell::new(None) };
    }
    STARS.with_borrow_mut(|cached| {
        let key = (w.to_bits(), h.to_bits());
        match cached {
            Some((k, stars)) if *k == key => stars.clone(),
            _ => {
                let stars = Rc::new(abyss_stars(w, h));
                *cached = Some((key, stars.clone()));
                stars
            }
        }
    })
}

/// A backdrop silhouette's polygons, tessellated once at the origin for its size. The Interstice only
/// translates its features (travel, bobbing, the camera), so each frame moves the vertices; a zoom
/// changes the size and tessellates anew.
pub(super) fn silhouette(f: &companion_hub::scene::Feature) -> Rc<Vec<gpui::Path<Pixels>>> {
    type Sizes = HashMap<(u64, u64), Rc<Vec<gpui::Path<Pixels>>>>;
    thread_local! {
        static PATHS: RefCell<HashMap<String, Sizes>> = RefCell::new(HashMap::new());
    }
    PATHS.with_borrow_mut(|paths| {
        let size = (f.w.to_bits(), f.h.to_bits());
        if let Some(found) = paths.get(f.kind.as_str()).and_then(|sizes| sizes.get(&size)) {
            return found.clone();
        }
        // Sizes are few at a steady zoom; a pinch passes through many.
        if paths.values().map(HashMap::len).sum::<usize>() >= 1024 {
            paths.clear();
        }
        let built: Vec<_> = shapes(&f.kind)
            .iter()
            .filter_map(|shape| {
                let pts: Vec<[f64; 2]> = shape.iter().map(|[x, y]| [x / 100.0 * f.w, y / 100.0 * f.h]).collect();
                poly(&pts, point(px(0.), px(0.)), 1.0)
            })
            .collect();
        let built = Rc::new(built);
        paths.entry(f.kind.clone()).or_default().insert(size, built.clone());
        built
    })
}

pub(super) fn glow(window: &mut Window, origin: gpui::Point<Pixels>, size: f64, biome: &companion_hub::islands::Biome, s: f64) {
    for i in (1..=3).rev() {
        let i = i as f64;
        let b = Bounds::new(
            point(origin.x - px((i * 12.0 * s) as f32), origin.y - px((i * 8.0 * s) as f32)),
            gpui::size(px(((size + i * 24.0) * s) as f32), px(((size + i * 16.0) * s) as f32)),
        );
        window.paint_quad(fill(b, color(&biome.accent, 0.012)).corner_radii(px(((size + i * 16.0) * s / 2.0) as f32)));
    }
}

impl Render for HubView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let started = Instant::now();
        self.note_camera(started);
        // The field is laid out for its own box (measured a frame ago), not the whole window.
        let (mw, mh) = self.measured.get();
        self.viewport = if mw > 0.0 && mh > 0.0 {
            Viewport { width: mw, height: mh }
        } else {
            let vs = window.viewport_size();
            Viewport { width: f64::from(vs.width), height: f64::from(vs.height) }
        };
        let (measured, origin) = (self.measured.clone(), self.origin.clone());
        let ruler = canvas(
            move |b: Bounds<Pixels>, _, _| {
                measured.set((f64::from(b.size.width), f64::from(b.size.height)));
                origin.set((f64::from(b.origin.x), f64::from(b.origin.y)));
            },
            |_, _, _, _| (),
        )
        .absolute()
        .size_full();
        if self.members.is_empty() && self.last_refresh.elapsed() >= Duration::from_secs(1) {
            self.last_refresh = Instant::now();
            self.refresh_members(cx);
            self.refresh_asks();
            self.refresh_news_and_mail();
            self.refresh_members(cx);
            self.refresh_combat();
        }
        self.uber_fx.step(self.watched && self.visible, self.settings.reduced_motion || cx.reduce_motion(), window);
        self.prepare();
        self.prepare_ambient();
        self.sync_hearth_activity(cx);
        self.prepare_terrain(cx);
        self.prepare_scenery(window, cx);
        self.prepare_sky(self.settings.reduced_motion || cx.reduce_motion());
        self.prepare_weather(self.settings.reduced_motion || cx.reduce_motion());
        self.prepare_hearth(window, cx);
        let lighting = self.world_lighting(window);
        let atmosphere = self.atmosphere(window);
        let visitor = self.sky_visitor(window, cx);
        self.animate_next_frame(window, cx);
        let cam = self.camera;
        let s = cam.zoom;
        let viewport = self.viewport;
        let seconds = self.started.elapsed().as_secs_f64().floor();
        // The backdrop's slow travel: continuous, not by the second like its bobbing.
        let travel = self.started.elapsed().as_secs_f64();
        let reduced = self.settings.reduced_motion || cx.reduce_motion();

        // The abyss and the Interstice: one canvas, behind everything.
        let silhouettes = self.layout.clone().filter(|_| !self.settings.background_depth);
        let backdrop = canvas(
            |_, _, _| (),
            // One paint layer: within it GPUI draws the quads (bands, stars) before the paths (the Interstice).
            move |b: Bounds<Pixels>, _, window, _| {
                window.paint_layer(b, |window| {
                    let (w, h) = (f64::from(b.size.width), f64::from(b.size.height));
                    for (i, c) in abyss_bands().iter().enumerate() {
                        let band = Bounds::new(
                            point(b.origin.x, b.origin.y + px((h * i as f64 / 16.0) as f32)),
                            size_px(w, (h / 16.0).ceil() + 1.0),
                        );
                        window.paint_quad(fill(band, *c));
                    }
                    for (x, y, sw, c, o) in fixed_stars(w, h).iter() {
                        window.paint_quad(fill(
                            Bounds::new(point(b.origin.x + px(*x as f32), b.origin.y + px(*y as f32)), size_px(*sw, 1.0)),
                            color(c, *o as f32),
                        ));
                    }
                    let Some(layout) = silhouettes else { return };
                    for layer in drifting_frame(&cam, viewport, seconds, reduced, travel) {
                        for f in &layer.features {
                            let alpha = (if layer.id == "far" { 0.55 } else { 0.65 }) * quiet_opacity(f, &layout.projects, &cam);
                            let (dx, dy) = (b.origin.x + px(f.x as f32), b.origin.y + px(f.y as f32));
                            for outline in silhouette(f).iter() {
                                let mut p = outline.clone();
                                p.bounds.origin.x += dx;
                                p.bounds.origin.y += dy;
                                for v in &mut p.vertices {
                                    v.xy_position.x += dx;
                                    v.xy_position.y += dy;
                                }
                                window.paint_path(p, color(&f.color, alpha as f32));
                            }
                        }
                    }
                })
            },
        )
        .absolute()
        .size_full();

        // Particles: over the field (motes leave the plateau's rim and fall down its rock face), outside the
        // field's drawing. Glows first, then cores, so each kind draws as one batch.
        {
            let mut buf = self.sprites.borrow_mut();
            if self.particles_on() {
                // Drawn sizes do not follow the zoom all the way down (see the canvas), so a mote's halo can
                // reach further than its world size says: the view gets a margin of 48 px either side.
                let (mut view, m) = (self.world_view(), (48.0 / self.camera.zoom) as f32);
                (view.x, view.y, view.w, view.h) = (view.x - m, view.y - m, view.w + 2.0 * m, view.h + 2.0 * m);
                self.particles.sprites(view, &mut buf);
            } else {
                buf.clear();
            }
        }
        let sprites = self.sprites.clone();
        let motes = canvas(
            |_, _, _| (),
            move |b: Bounds<Pixels>, _, window, _| {
                let buf = sprites.borrow();
                if buf.is_empty() {
                    return;
                }
                let (s, cx0, cy0) = (s as f32, cam.x as f32, cam.y as f32);
                let at = |p: &Sprite, d: f32| {
                    Bounds::new(
                        point(b.origin.x + px(p.x * s - cx0 - d / 2.0), b.origin.y + px(p.y * s - cy0 - d / 2.0)),
                        size(px(d), px(d)),
                    )
                };
                // Sizes follow the zoom more slowly below 100 %, so a zoomed-out field still shows its motes.
                let k = if s < 1.0 { s.sqrt() } else { s };
                let diameter = |p: &Sprite| (p.size * k).max(1.2);
                // One paint layer: GPUI orders it once, not per mote, and inside it draws every glow (shadows)
                // before every core (quads). Particle count costs a push per primitive, nothing more.
                window.paint_layer(b, |window| {
                    for p in buf.iter().filter(|p| p.glow > 0.0) {
                        let d = diameter(p);
                        window.paint_drop_shadows(
                            at(p, d),
                            Corners::all(px(d / 2.0)),
                            &[BoxShadow {
                                color: rgba(p.glow_color, p.alpha * p.glow_alpha),
                                offset: point(px(0.), px(0.)),
                                // A blurred dot this small would vanish: the halo starts at twice the core's size.
                                blur_radius: px((p.glow * k).max(2.0)),
                                spread_radius: px(d / 2.0),
                                inset: false,
                            }],
                        );
                    }
                    for p in buf.iter() {
                        let d = diameter(p);
                        window.paint_quad(fill(at(p, d), rgba(p.color, p.alpha)).corner_radii(px(d / 2.0)));
                    }
                });
            },
        )
        .absolute()
        .size_full();

        // Keep the animated parent uncached. GPUI refreshes every descendant when a cached parent
        // is invalidated, which would defeat the independently retained scenery and Hearth layers.
        let field = self.field.clone();

        let control = |id: &'static str, label: String| {
            div()
                .id(id)
                .px(px(9.))
                .py(px(5.))
                .text_size(px(12.))
                .border_1()
                .border_color(hex(EDGE))
                .bg(hex(PANEL))
                .text_color(hex(GOLD))
                .cursor_pointer()
                .hover(|d| d.bg(hex(0x303029)))
                .child(label)
        };
        let awake_plaque = self.awake_plaque(window, cx);
        let controls = div()
            .absolute()
            .right(px(12.))
            .bottom(px((self.menu_inset + if self.viewport.width < 600. { 36. } else { 12. }) as f32))
            .flex()
            .gap(px(4.))
            .child(control("cam-hearth", "⌂ Hearth".into()).on_click(cx.listener(|h, _, _, cx| h.focus_hearth(cx))))
            .child(control("cam-out", "−".into()).on_click(cx.listener(|h, _, _, cx| h.zoom_at_centre(h.camera.zoom / 1.2, cx))))
            .child(control("cam-reset", format!("{}%", (s * 100.0).round())).on_click(cx.listener(|h, _, _, cx| h.zoom_at_centre(1.0, cx))))
            .child(control("cam-in", "+".into()).on_click(cx.listener(|h, _, _, cx| h.zoom_at_centre(h.camera.zoom * 1.2, cx))))
            .child(control("cam-fit", "Fit".into()).on_click(cx.listener(|h, _, _, cx| h.fit(cx))));

        let down = self.core.read(cx).down.clone();
        // The core's state shows whatever is on the field: a dead line must not look like a quiet camp.
        let banner = down
            .as_ref()
            .map(|why| div().absolute().left(px(20.)).top(px(20.)).text_color(hex(0xaaa999)).child(format!("The core: {why}")));
        let quiet = (self.members.is_empty() && down.is_none()).then(|| {
            div().absolute().left(px(20.)).top(px(20.)).text_color(hex(0xaaa999)).child("The camp is quiet. Launch a waifu to begin.")
        });
        // While a pan or a sprite drag is under way the pointer may cross a floating chat, which occludes
        // this view: window-level hooks keep the motion going and end it on release wherever that lands.
        let hooks = self.gestures.active().then(|| {
            let weak = cx.entity().downgrade();
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let (w1, w2) = (weak.clone(), weak);
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            let _ = w1.update(cx, |h, cx| h.mouse_move(ev.position, cx));
                        }
                    });
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            let _ = w2.update(cx, |h, cx| h.mouse_up(cx));
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        });

        let el = div()
            .id("hub")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(hex(0x090f19))
            .font_family("Helvetica Neue")
            .text_color(hex(0xeee5d3))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|h, ev: &MouseDownEvent, _, _| {
                    let at = (f32::from(ev.position.x), f32::from(ev.position.y));
                    // Shift and a drag draws a box to pick waifus with; without it, the field pans.
                    if ev.modifiers.shift { h.gestures.press_marquee(at) } else { h.gestures.press_ground(at, h.camera) }
                }),
            )
            .on_mouse_move(cx.listener(|h, ev: &MouseMoveEvent, _, cx| h.mouse_move(ev.position, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|h, _: &MouseUpEvent, _, cx| h.mouse_up(cx)))
            // Trackpad pinch: the magnification is a fraction per event (0.1 = 10 % in), around the fingers.
            .on_pinch(cx.listener(|h, ev: &PinchEvent, _, cx| {
                let anchor = Pt { x: f64::from(ev.position.x), y: f64::from(ev.position.y) };
                let factor = (1.0 + f64::from(ev.delta)).clamp(0.5, 2.0);
                let c = h.camera.zoomed(h.camera.zoom * factor, anchor);
                h.set_camera(c);
                h.redraw(cx);
            }))
            .on_scroll(cx.listener(|h, ev: &ScrollEvent, _, cx| {
                let d = ev.delta.pixel_delta(px(20.));
                let (dx, dy) = (f64::from(d.x), f64::from(d.y));
                if ev.modifiers.control {
                    let anchor = Pt { x: f64::from(ev.position.x), y: f64::from(ev.position.y) };
                    let c = h.camera.zoomed(h.camera.zoom * (-dy * 0.004).exp(), anchor);
                    h.set_camera(c);
                } else if ev.modifiers.shift && dx == 0.0 {
                    let c = Camera { x: h.camera.x - dy, ..h.camera };
                    h.set_camera(c);
                } else {
                    let c = Camera { x: h.camera.x - dx, y: h.camera.y - dy, zoom: h.camera.zoom };
                    h.set_camera(c);
                }
                h.redraw(cx);
            }))
            .child(ruler)
            .child(part("backdrop", backdrop))
            .child(part("atmosphere", atmosphere))
            .children(visitor)
            .child(part("uber", self.uber_fx.distant(viewport, reduced)))
            .child(part("field", field))
            .child(part("effects", self.sanctuary_effects()))
            .child(part("flow", self.draw_flow(window)))
            .child(self.hearth_guides())
            .child(part("lighting", lighting))
            .child(part("motes", motes))
            .child(part("uber", self.uber_fx.edge(viewport, self.menu_inset, reduced)))
            .children(banner)
            .children(quiet)
            .children(hooks)
            // The selection box while Shift+drag draws it, in the field's own coordinates.
            .children(self.gestures.marquee().map(|(a, b)| {
                let (ox, oy) = self.origin.get();
                let (x, y) = (f64::from(a.0.min(b.0)) - ox, f64::from(a.1.min(b.1)) - oy);
                let (w, h) = (f64::from((a.0 - b.0).abs()), f64::from((a.1 - b.1).abs()));
                div()
                    .absolute()
                    .left(px(x as f32))
                    .top(px(y as f32))
                    .w(px(w as f32))
                    .h(px(h as f32))
                    .border_1()
                    .border_color(hex(0xe8c46a))
                    .bg(gpui::hsla(0.12, 0.7, 0.65, 0.08))
            }))
            .children((self.settings.lighting.debug && lighting_lab()).then(|| {
                div()
                    .absolute()
                    .left(px(12.))
                    .top(px(10.))
                    .max_w(px(760.))
                    .px(px(10.))
                    .py(px(6.))
                    .bg(hex(0x101415))
                    .text_color(hex(GOLD))
                    .text_size(px(12.))
                    .child(self.lighting_debug())
            }))
            .child(part("controls", controls))
            .child(awake_plaque);
        if self.frame_times.len() >= 256 {
            self.frame_times.remove(0);
        }
        self.frame_times.push(started.elapsed());
        el
    }
}
