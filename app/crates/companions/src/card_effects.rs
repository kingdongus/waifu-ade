//! Inert procedural edge effects shared by every card surface.
//! Coordinates follow hearth_card_effects; no gameplay or power-management state.
use companion_hub::card_effects as model;
use gpui::{AnyElement, App, Bounds, ContentMask, FocusHandle, PathBuilder, Pixels, Window, canvas, point, prelude::*, px, size};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Instant};
pub struct Motion {
    pub focus: FocusHandle,
    pub pointer: bool,
    gain: f32,
    time: f32,
    last: Instant,
    active: bool,
}
#[derive(Clone)]
struct Visible {
    id: String,
    b: Bounds<Pixels>,
    priority: bool,
    uber: bool,
}
#[derive(Default)]
struct Registry {
    states: HashMap<String, Rc<RefCell<Motion>>>,
    visible: Vec<Visible>,
    painted: bool,
    reduced: bool,
    budgets: Vec<usize>,
    particles: usize,
    frames: u64,
}
thread_local! {static REGISTRY:RefCell<Registry>=RefCell::new(Registry::default());}
/// Respect the macOS accessibility preference as well as the in-app switch.
/// Cache the native query briefly; visual frames never spawn helper processes.
#[cfg(target_os = "macos")]
fn system_reduced_motion() -> bool {
    use std::ffi::{c_char, c_void};
    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }
    thread_local! {static PREF:RefCell<Option<(Instant,bool)>>=const{RefCell::new(None)};}
    PREF.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((at, value)) = *cache
            && at.elapsed().as_millis() < 500
        {
            return value;
        }
        // NSWorkspace is AppKit's process-wide singleton; both methods are
        // available on every macOS version supported by this application.
        let value = unsafe {
            let cls = objc_getClass(c"NSWorkspace".as_ptr());
            if cls.is_null() {
                false
            } else {
                let send: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                let workspace = send(cls, sel_registerName(c"sharedWorkspace".as_ptr()));
                let flag: unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool =
                    std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                !workspace.is_null() && flag(workspace, sel_registerName(c"accessibilityDisplayShouldReduceMotion".as_ptr()))
            }
        };
        *cache = Some((Instant::now(), value));
        value
    })
}
#[cfg(not(target_os = "macos"))]
fn system_reduced_motion() -> bool {
    false
}
pub fn configure(reduced: bool) {
    REGISTRY.with(|r| r.borrow_mut().reduced = reduced);
}
pub fn state(id: &str, cx: &App) -> Rc<RefCell<Motion>> {
    REGISTRY.with(|r| {
        let mut r = r.borrow_mut();
        if r.states.len() > 512 {
            r.states.retain(|_, s| s.borrow().last.elapsed().as_secs() < 60);
        }
        r.states
            .entry(id.into())
            .or_insert_with(|| {
                Rc::new(RefCell::new(Motion {
                    focus: cx.focus_handle(),
                    pointer: false,
                    gain: 0.,
                    time: 0.,
                    last: Instant::now(),
                    active: false,
                }))
            })
            .clone()
    })
}
fn color(rgb: u32, a: f32) -> gpui::Rgba {
    let mut c = gpui::rgb(rgb);
    c.a = a.clamp(0., 1.);
    c
}
fn edge(w: &mut Window, b: Bounds<Pixels>, inset: f32, stroke: f32, rgb: u32, alpha: f32, blur: f32) {
    if alpha < 0.002 {
        return;
    }
    type Key = (u32, u32, u32, u32, u32);
    type Paths = Vec<(gpui::Path<Pixels>, f32)>;
    thread_local! {static PATHS:RefCell<HashMap<Key,Paths>>=RefCell::new(HashMap::new());}
    let key = (f32::from(b.size.width).to_bits(), f32::from(b.size.height).to_bits(), inset.to_bits(), stroke.to_bits(), blur.to_bits());
    PATHS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() > 128 {
            cache.clear();
        }
        let paths = cache.entry(key).or_insert_with(|| {
            let x = inset;
            let y = inset;
            let width = f32::from(b.size.width) - 2. * inset;
            let h = f32::from(b.size.height) - 2. * inset;
            let c = 7.0f32.min(width / 4.).min(h / 4.);
            let points = [
                (x + c, y),
                (x + width - c, y),
                (x + width, y + c),
                (x + width, y + h - c),
                (x + width - c, y + h),
                (x + c, y + h),
                (x, y + h - c),
                (x, y + c),
            ];
            [(blur, 0.035), (blur * 0.55, 0.065), (blur * 0.22, 0.11), (0., 1.)]
                .into_iter()
                .filter_map(|(extra, gain)| {
                    let mut path = PathBuilder::stroke(px(stroke + extra));
                    path.move_to(point(px(points[0].0), px(points[0].1)));
                    for (x, y) in &points[1..] {
                        path.line_to(point(px(*x), px(*y)));
                    }
                    path.close();
                    path.build().ok().map(|p| (p, gain))
                })
                .collect()
        });
        for (path, gain) in paths {
            let mut path = path.clone();
            path.bounds.origin += b.origin;
            for vertex in &mut path.vertices {
                vertex.xy_position += b.origin;
            }
            w.paint_path(path, color(rgb, alpha * *gain));
        }
    });
}

fn diamond(w: &mut Window, x: f32, y: f32, width: f32, height: f32, rgb: u32, a: f32) {
    let mut path = PathBuilder::fill();
    let c = std::f32::consts::FRAC_1_SQRT_2;
    for (i, (dx, dy)) in
        [(-width / 2., -height / 2.), (width / 2., -height / 2.), (width / 2., height / 2.), (-width / 2., height / 2.)].iter().enumerate()
    {
        let p = point(px(x + (dx - dy) * c), px(y + (dx + dy) * c));
        if i == 0 { path.move_to(p) } else { path.line_to(p) }
    }
    path.close();
    if let Ok(p) = path.build() {
        w.paint_path(p, color(rgb, a));
    }
}
/// The effects of a party card: its hover edges and, in Ubermode, the red frame and embers.
pub fn layer(id: String, state: Rc<RefCell<Motion>>, uber: bool) -> AnyElement {
    layer_of(id, state, uber, true)
}

/// The same effects around a plain box (a row of a list), which has no name plate or portrait frame to edge.
pub fn row_layer(id: String, state: Rc<RefCell<Motion>>, uber: bool) -> AnyElement {
    layer_of(id, state, uber, false)
}

fn layer_of(id: String, state: Rc<RefCell<Motion>>, uber: bool, card: bool) -> AnyElement {
    let pre_id = id.clone();
    let pre_state = state.clone();
    canvas(
        move |b, window, cx| {
            let visible = b.intersect(&window.content_mask().bounds);
            if visible.size.width <= px(0.) || visible.size.height <= px(0.) {
                return false;
            }
            let priority = {
                let mut s = pre_state.borrow_mut();
                // A row takes the pointer from where it is: a row that went away under it leaves nothing behind.
                if !card {
                    s.pointer = b.contains(&window.mouse_position());
                }
                s.pointer || s.focus.contains_focused(window, cx)
            };
            REGISTRY.with(|r| {
                let mut r = r.borrow_mut();
                if r.painted {
                    r.visible.clear();
                    r.particles = 0;
                    r.frames += 1;
                    r.painted = false;
                }
                r.visible.push(Visible { id: pre_id.clone(), b, priority, uber });
            });
            true
        },
        move |b, visible, window, cx| {
            if !visible {
                return;
            }
            let (reduced, budget, clip) = REGISTRY.with(|r| {
                let mut r = r.borrow_mut();
                if !r.painted {
                    let priorities: Vec<_> = r.visible.iter().filter(|v| v.uber).map(|v| v.priority).collect();
                    let counts = model::budgets(&priorities);
                    let mut i = 0;
                    r.budgets = r
                        .visible
                        .iter()
                        .map(|v| {
                            if v.uber {
                                let n = counts[i];
                                i += 1;
                                n
                            } else {
                                0
                            }
                        })
                        .collect();
                    r.painted = true;
                }
                let i = r.visible.iter().position(|v| v.id == id);
                let budget = i.map_or(0, |i| r.budgets[i]);
                // A row has neighbours this registry does not know (a heading, a detail): it keeps to its own box.
                let mut clip = if card { b.dilate(px(24.)) } else { b };
                // Divide narrow gutters at their midpoint. Nothing crosses another card's
                // content; existing scroll masks and higher windows retain normal occlusion.
                for other in &r.visible {
                    if other.id == id {
                        continue;
                    }
                    let o = other.b;
                    if o.origin.y < b.bottom() && o.bottom() > b.origin.y {
                        if o.right() <= b.origin.x {
                            let left = (o.right() + b.origin.x) / 2.;
                            let right = clip.right();
                            clip.origin.x = clip.origin.x.max(left);
                            clip.size.width = right - clip.origin.x;
                        }
                        if o.origin.x >= b.right() {
                            clip.size.width = clip.size.width.min((o.origin.x + b.right()) / 2. - clip.origin.x);
                        }
                    }
                    if o.origin.x < b.right() && o.right() > b.origin.x {
                        if o.bottom() <= b.origin.y {
                            let top = (o.bottom() + b.origin.y) / 2.;
                            let bottom = clip.bottom();
                            clip.origin.y = clip.origin.y.max(top);
                            clip.size.height = bottom - clip.origin.y;
                        }
                        if o.origin.y >= b.bottom() {
                            clip.size.height = clip.size.height.min((o.origin.y + b.bottom()) / 2. - clip.origin.y);
                        }
                    }
                }
                (r.reduced || system_reduced_motion(), budget, clip)
            });
            let active = window.is_window_active() || crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed);
            let mut s = state.borrow_mut();
            let now = Instant::now();
            let elapsed = now.duration_since(s.last).as_secs_f32();
            let dt = if active && s.active && elapsed < 0.2 { elapsed } else { 0. };
            s.last = now;
            s.active = active;
            let target = s.pointer || s.focus.contains_focused(window, cx);
            s.gain = model::hover(s.gain, target, dt, reduced);
            if !uber {
                s.time = 0.;
            } else if !reduced {
                s.time += dt;
            }
            let gain = s.gain;
            let time = s.time;
            drop(s);
            if active && !reduced && (uber || (gain - if target { 1. } else { 0. }).abs() > 0.002) {
                window.request_animation_frame();
            }
            let pulse = model::pulse(time, reduced);
            let width = f32::from(b.size.width);
            let height = f32::from(b.size.height);
            window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
                if uber && card {
                    // Soft underlight stays outside content, clipped by the local gutter.
                    let under = Bounds::new(point(b.origin.x - px(15.), b.bottom() - px(6.)), size(b.size.width + px(30.), px(3.)));
                    window.paint_drop_shadows(
                        under,
                        px(12.).into(),
                        &[gpui::BoxShadow {
                            color: color(0xd82647, 0.32).into(),
                            offset: point(px(0.), px(0.)),
                            blur_radius: px(18.),
                            spread_radius: px(0.),
                            inset: false,
                        }],
                    );
                }
                if uber {
                    edge(window, b, 3., 2.3, 0xd84659, 0.82 * pulse, 14.);
                    edge(window, b, 6., 1., 0xff7981, 0.38 * pulse, 4.);
                    // Sparse pale diagonal corner incisions, not another full ivory frame.
                    for (x, y, dx, dy) in
                        [(3., 10., 7., -7.), (width - 10., 3., 7., 7.), (width - 3., height - 10., -7., 7.), (10., height - 3., -7., -7.)]
                    {
                        let mut p = PathBuilder::stroke(px(2.));
                        p.move_to(point(b.origin.x + px(x), b.origin.y + px(y)));
                        p.line_to(point(b.origin.x + px(x + dx), b.origin.y + px(y + dy)));
                        if let Ok(p) = p.build() {
                            window.paint_path(p, color(0xffd6c2, 0.85 * pulse));
                        }
                    }
                    if !reduced {
                        for i in 0..if card { budget } else { budget.min(model::ROW_EMBERS) } {
                            let p = if card {
                                model::ember(i, time, width, height, gain)
                            } else {
                                model::row_ember(i, time, width, height, gain)
                            };
                            if p.alpha < 0.02 {
                                continue;
                            }
                            REGISTRY.with(|r| r.borrow_mut().particles += 1);
                            let x = f32::from(b.origin.x) + p.x;
                            let y = f32::from(b.origin.y) + p.y;
                            diamond(window, x, y, p.width + 4., p.height + 4., 0xe33b59, p.alpha * 0.10);
                            diamond(window, x, y, p.width, p.height, if p.ivory { 0xf0dfc2 } else { 0xf46a7c }, p.alpha);
                        }
                    }
                }
                edge(window, b, 3., 1.4, 0xf0dfc2, 0.8 * gain, 10.);
                if card {
                    let name = Bounds::new(b.origin, size(b.size.width, px(54.)));
                    let portrait = Bounds::new(point(b.origin.x, b.origin.y + px(50.)), size(b.size.width, b.size.width));
                    edge(window, name, 3., 1.2, 0xe3d7a3, 0.6 * gain, 5.);
                    edge(window, portrait, 3., 1.2, 0xe3d7a3, 0.6 * gain, 5.);
                }
            });
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

#[cfg(feature = "selftest")]
pub fn debug() -> String {
    REGISTRY.with(|r| {
        let r = r.borrow();
        format!(
            "card-fx: visible={} uber={} slots={} particles={} hover={} reduced={} frames={}",
            r.visible.len(),
            r.visible.iter().filter(|v| v.uber).count(),
            r.budgets.iter().sum::<usize>(),
            r.particles,
            r.visible.iter().filter(|v| v.priority).count(),
            r.reduced,
            r.frames
        )
    })
}
