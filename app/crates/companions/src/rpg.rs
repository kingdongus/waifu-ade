//! Shared RPG skin primitives. Only the chrome is rasterized; controls/text stay
//! native and accessible. Device-size nine-slice rasters are bounded and reused.
use gpui::{
    AnyElement, App, Bounds, Div, MouseButton, RenderImage, Role, SharedString, Stateful, Window, canvas, div, point, prelude::*, px, size,
};
use image::RgbaImage;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, OnceLock},
};

pub fn color(name: &str) -> gpui::Rgba {
    static TOKENS: OnceLock<serde_json::Value> = OnceLock::new();
    let tokens = TOKENS.get_or_init(|| serde_json::from_str(include_str!("../../../assets/ui/design_tokens.json")).expect("UI tokens"));
    crate::ui::parse_hex(tokens["colors"][name].as_str().unwrap_or("#E7E0D0"))
}

/// Variants marked `expect(dead_code)`, here and in `Surface`, have their art but no view that
/// draws them yet; the mark fails the build once one is drawn, so it is removed then.
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub enum Skin {
    Completion(Theme, Surface),
    Window,
    ChatFrame,
    ChatUberFrame,
    PartyCard,
    PartyName,
    PartyPortrait,
    PartyAction,
    PartyActionHover,
    PartyActionPressed,
    PartyActionDisabled,
    #[expect(dead_code)]
    PartyUber,
    FocusedWindow,
    Panel,
    Card,
    #[expect(dead_code)]
    HoverCard,
    SelectedCard,
    Button,
    HoverButton,
    PressedButton,
    SelectedHover,
    SelectedPressed,
    #[allow(dead_code)] // Supplied disabled skin, ready for other menus.
    DisabledButton,
    Tab,
    #[expect(dead_code)]
    HoverTab,
    ActiveTab,
    Header,
    Hall,
    HallDetail,
    HallLeader,
    #[expect(dead_code)]
    HallHover,
    #[expect(dead_code)]
    HallSelected,
    #[expect(dead_code)]
    HallFirst,
    #[expect(dead_code)]
    HallSecond,
    #[expect(dead_code)]
    HallThird,
    #[expect(dead_code)]
    HallRow,
    #[expect(dead_code)]
    HallRowHover,
}
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub enum Theme {
    Questboard,
    Dispatch,
    Library,
    Workshop,
}
impl Theme {
    pub fn name(self) -> &'static str {
        match self {
            Self::Questboard => "questboard",
            Self::Dispatch => "dispatch",
            Self::Library => "library",
            Self::Workshop => "workshop",
        }
    }
}
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub enum Surface {
    #[expect(dead_code)]
    Screen,
    Card,
    #[expect(dead_code)]
    Hover,
    Selected,
    Control,
    #[expect(dead_code)]
    ControlHover,
    #[expect(dead_code)]
    ControlSelected,
}
impl Skin {
    fn light(self) -> Self {
        match self {
            Self::Completion(_, Surface::Screen) | Self::Window | Self::FocusedWindow => Self::Window,
            Self::Completion(_, Surface::Card) | Self::Card | Self::Panel | Self::Header | Self::Hall | Self::HallDetail => Self::Panel,
            Self::Completion(_, Surface::Selected | Surface::ControlSelected)
            | Self::SelectedCard
            | Self::ActiveTab
            | Self::HallSelected => Self::SelectedCard,
            Self::Completion(_, Surface::Hover | Surface::ControlHover)
            | Self::HoverCard
            | Self::HoverTab
            | Self::HallHover
            | Self::HallRowHover => Self::HoverButton,
            Self::Completion(_, Surface::Control)
            | Self::Tab
            | Self::HallLeader
            | Self::HallFirst
            | Self::HallSecond
            | Self::HallThird
            | Self::HallRow => Self::Button,
            x => x,
        }
    }
    fn selected(self) -> bool {
        matches!(self.light(), Self::SelectedCard | Self::SelectedHover | Self::SelectedPressed)
    }
}

struct Cached {
    owners: HashSet<u64>,
    image: Arc<RenderImage>,
    used: u64,
    bytes: usize,
}
#[derive(Clone, Hash, PartialEq, Eq)]
enum RasterKey {
    Chrome(Skin, u32, u32, u32),
    Art(String, u32, u32),
    ToolbarLip(u32, u32),
}
struct Cache {
    root: PathBuf,
    originals: HashMap<String, Arc<RgbaImage>>,
    rasters: HashMap<RasterKey, Cached>,
    tick: u64,
    bytes: usize,
    next_owner: u64,
}
impl Cache {
    fn original(&mut self, file: &str) -> Option<Arc<RgbaImage>> {
        if let Some(v) = self.originals.get(file) {
            return Some(v.clone());
        }
        let image = Arc::new(image::open(self.root.join(file)).ok()?.into_rgba8());
        self.originals.insert(file.to_string(), image.clone());
        Some(image)
    }
    fn raster(&mut self, skin: Skin, w: u32, h: u32, scale: f32, owner: u64, window: &mut Window) -> Arc<RenderImage> {
        let skin = skin.light();
        let key = RasterKey::Chrome(skin, w, h, scale.to_bits());
        self.tick += 1;
        if let Some(c) = self.rasters.get_mut(&key) {
            c.used = self.tick;
            c.owners.insert(owner);
            return c.image.clone();
        }
        let (file, inset, border, fill) = match skin {
            Skin::Window => ("frame_light.png", [16; 4], 8., false),
            Skin::ChatFrame | Skin::ChatUberFrame => ("frame_light.png", [16; 4], 7., false),
            Skin::PartyCard => ("card_shell@2x.png", [24; 4], 12., true),
            Skin::PartyName => ("nameplate@2x.png", [20; 4], 10., true),
            Skin::PartyPortrait => ("portrait_surround@2x.png", [20; 4], 10., false),
            Skin::PartyAction | Skin::PartyActionHover | Skin::PartyActionPressed | Skin::PartyActionDisabled => {
                ("card_action@2x.png", [16; 4], 8., true)
            }
            Skin::PartyUber => ("uber_inlay.png", [16; 4], 16., false),
            Skin::Panel => ("panel_recess.png", [16; 4], 8., true),
            _ => ("button_stone.png", [16, 18, 16, 18], 10., true),
        };
        let folder = if matches!(
            skin,
            Skin::PartyCard
                | Skin::PartyUber
                | Skin::PartyName
                | Skin::PartyPortrait
                | Skin::PartyAction
                | Skin::PartyActionHover
                | Skin::PartyActionPressed
                | Skin::PartyActionDisabled
        ) {
            "party-cards"
        } else {
            "hearth-light"
        };
        let source = self.original(&format!("{folder}/{file}")).expect("Hearth UI material");
        let mut pixels = companion_hub::rpg_ui::light_slice(&source, w, h, inset, (border * scale).round() as u32, fill);
        if skin == Skin::ChatUberFrame {
            for p in pixels.pixels_mut() {
                let l = (p[0] as f32 * 0.3 + p[1] as f32 * 0.59 + p[2] as f32 * 0.11) / 255.;
                p[0] = (l * 155.) as u8;
                p[1] = (l * 68.) as u8;
                p[2] = (l * 91.) as u8;
            }
        }
        if skin == Skin::Window {
            let mut base = RgbaImage::from_pixel(w, h, image::Rgba([29, 29, 46, 255]));
            image::imageops::overlay(&mut base, &pixels, 0, 0);
            pixels = base;
        }
        let brightness = if matches!(skin, Skin::PressedButton | Skin::SelectedPressed | Skin::PartyActionPressed) {
            0.86
        } else if matches!(skin, Skin::DisabledButton | Skin::PartyActionDisabled) {
            0.7
        } else {
            1.
        };
        if brightness != 1. {
            for p in pixels.pixels_mut() {
                for c in 0..3 {
                    p[c] = (p[c] as f32 * brightness) as u8;
                }
            }
        }
        if skin.selected() {
            let marker = self.original("hearth-light/selection_inlay.png").expect("selection inlay");
            let marker = image::imageops::resize(
                &*marker,
                (6. * scale).round().max(1.) as u32,
                (24. * scale).round().max(1.) as u32,
                image::imageops::FilterType::Triangle,
            );
            image::imageops::overlay(&mut pixels, &marker, (10. * scale).round() as i64, h.saturating_sub(marker.height()) as i64 / 2);
        }
        let light = if matches!(skin, Skin::HoverButton | Skin::SelectedHover | Skin::PartyActionHover) {
            0.9
        } else if matches!(skin, Skin::PressedButton | Skin::SelectedPressed | Skin::PartyActionPressed) {
            0.65
        } else {
            0.
        };
        if light > 0. {
            let party = matches!(skin, Skin::PartyActionHover | Skin::PartyActionPressed);
            let source = self
                .original(if party { "party-cards/card_action_light@2x.png" } else { "hearth-light/button_light_ivory.png" })
                .expect("hover light");
            let mut overlay = companion_hub::rpg_ui::light_slice(
                &source,
                w,
                h,
                if party { [16; 4] } else { [16, 18, 16, 18] },
                ((if party { 8. } else { 10. }) * scale).round() as u32,
                false,
            );
            for p in overlay.pixels_mut() {
                p[3] = (p[3] as f32 * light) as u8;
            }
            image::imageops::overlay(&mut pixels, &overlay, 0, 0);
        }
        self.upload(key, pixels, owner, window)
    }
    fn art(&mut self, file: &str, w: u32, h: u32, owner: u64, window: &mut Window) -> Option<Arc<RenderImage>> {
        let key = RasterKey::Art(file.to_string(), w, h);
        self.tick += 1;
        if let Some(c) = self.rasters.get_mut(&key) {
            c.used = self.tick;
            c.owners.insert(owner);
            return Some(c.image.clone());
        }
        let original = self.original(file.trim_end_matches("#hover"))?;
        let mut pixels = image::imageops::resize(
            &*original,
            w,
            h,
            if file.starts_with("toolbar/") || file.starts_with("party-cards/") {
                image::imageops::FilterType::Triangle
            } else {
                image::imageops::FilterType::Nearest
            },
        );
        if file.ends_with("#hover") {
            for pixel in pixels.pixels_mut() {
                for c in 0..3 {
                    pixel[c] = (pixel[c] as f32 * 1.15).min(255.).round() as u8;
                }
            }
        }
        Some(self.upload(key, pixels, owner, window))
    }
    fn toolbar_lip(&mut self, w: u32, h: u32, owner: u64, window: &mut Window) -> Option<Arc<RenderImage>> {
        let key = RasterKey::ToolbarLip(w, h);
        self.tick += 1;
        if let Some(c) = self.rasters.get_mut(&key) {
            c.used = self.tick;
            c.owners.insert(owner);
            return Some(c.image.clone());
        }
        let double = h > 6;
        let source = self.original(if double { "toolbar/chrome/top_border@2x.png" } else { "toolbar/chrome/top_border.png" })?;
        let cap = if double { 8 } else { 4 };
        let dest_cap = ((h as f32 / 6.) * 4.).round() as u32;
        let dest_cap = dest_cap.min(w / 2);
        let mut out = RgbaImage::new(w, h);
        for (sx, sw, dx, dw) in [
            (0, cap, 0, dest_cap),
            (cap, source.width() - 2 * cap, dest_cap, w - 2 * dest_cap),
            (source.width() - cap, cap, w - dest_cap, dest_cap),
        ] {
            if dw == 0 {
                continue;
            }
            let crop = image::imageops::crop_imm(&*source, sx, 0, sw, source.height()).to_image();
            let part = image::imageops::resize(&crop, dw, h, image::imageops::FilterType::Triangle);
            image::imageops::replace(&mut out, &part, dx as i64, 0);
        }
        Some(self.upload(key, out, owner, window))
    }
    fn upload(&mut self, key: RasterKey, mut pixels: RgbaImage, owner: u64, window: &mut Window) -> Arc<RenderImage> {
        for p in pixels.pixels_mut() {
            p.0.swap(0, 2);
        } // GPUI's BGRA upload format
        let bytes = pixels.as_raw().len();
        while self.bytes + bytes > 32 * 1024 * 1024 && !self.rasters.is_empty() {
            // A retained view can replay its scene without painting. Do not
            // reclaim those atlas entries just because another window resized.
            let Some(key) = self.rasters.iter().filter(|(_, c)| c.owners.is_empty()).min_by_key(|(_, c)| c.used).map(|(k, _)| k.clone())
            else {
                break;
            };
            let old = self.rasters.remove(&key).unwrap();
            self.bytes -= old.bytes;
            let _ = window.drop_image(old.image);
        }
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]));
        self.rasters.insert(key, Cached { image: image.clone(), used: self.tick, bytes, owners: HashSet::from([owner]) });
        self.bytes += bytes;
        image
    }
}

#[derive(Clone)]
pub struct RpgUi(Rc<RefCell<Cache>>, u64);
thread_local! { static SHARED_SKIN: RpgUi = RpgUi::new(&crate::ui::repo()); }
impl RpgUi {
    pub fn shared() -> Self {
        SHARED_SKIN.with(Clone::clone)
    }
    pub fn control_background(&self, skin: Skin) -> AnyElement {
        self.chrome_states(skin, true)
    }

    pub fn new(repo: &std::path::Path) -> Self {
        Self(
            Rc::new(RefCell::new(Cache {
                root: repo.join("app/assets/ui/sprites"),
                originals: HashMap::new(),
                rasters: HashMap::new(),
                tick: 0,
                bytes: 0,
                next_owner: 1,
            })),
            1,
        )
    }
    /// Each retained view protects its own live images until it next renders.
    pub fn for_view(&self) -> Self {
        let mut cache = self.0.borrow_mut();
        cache.next_owner += 1;
        Self(self.0.clone(), cache.next_owner)
    }
    pub fn begin(&self) {
        for image in self.0.borrow_mut().rasters.values_mut() {
            image.owners.remove(&self.1);
        }
    }
    /// Inert paint layer: no hitbox, so it cannot eat controls or scroll events.
    pub fn chrome(&self, skin: Skin) -> AnyElement {
        self.chrome_states(skin, false)
    }
    fn chrome_states(&self, skin: Skin, prewarm: bool) -> AnyElement {
        let cache = self.0.clone();
        let owner = self.1;
        canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                let visible = b.intersect(&window.content_mask().bounds);
                if visible.size.width <= px(0.) || visible.size.height <= px(0.) {
                    return;
                }
                let d = window.scale_factor();
                let x = (f32::from(b.origin.x) * d).round();
                let y = (f32::from(b.origin.y) * d).round();
                let w = (f32::from(b.size.width) * d).round().clamp(1., 8192.) as u32;
                let h = (f32::from(b.size.height) * d).round().clamp(1., 8192.) as u32;
                let image = cache.borrow_mut().raster(skin, w, h, d, owner, window);
                if prewarm && !matches!(skin, Skin::DisabledButton | Skin::PartyActionDisabled) {
                    let states = if skin == Skin::PartyAction {
                        [Skin::PartyActionHover, Skin::PartyActionPressed]
                    } else if skin.selected() {
                        [Skin::SelectedHover, Skin::SelectedPressed]
                    } else {
                        [Skin::HoverButton, Skin::PressedButton]
                    };
                    for state in states {
                        cache.borrow_mut().raster(state, w, h, d, owner, window);
                    }
                }
                let at = Bounds::new(point(px(x / d), px(y / d)), size(px(w as f32 / d), px(h as f32 / d)));
                let _ = window.paint_image(at, at, Default::default(), image, 0, false);
            },
        )
        .absolute()
        .inset_0()
        .into_any_element()
    }
    pub fn panel(&self) -> Div {
        div().relative().min_w_0().child(self.chrome(Skin::Panel))
    }
    pub fn window(&self, focused: bool) -> AnyElement {
        self.chrome(if focused { Skin::FocusedWindow } else { Skin::Window })
    }
    /// Focus, keyboard activation and accessibility share the exact click action.
    pub fn control(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        skin: Skin,
        action: impl Fn(&(), &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let id = id.into();
        let label = label.into();
        let action = Rc::new(action);
        let click = action.clone();
        let key = action.clone();
        let selected = skin.selected();
        let disabled = matches!(skin, Skin::DisabledButton | Skin::PartyActionDisabled);
        let (hover, pressed) = if matches!(skin, Skin::PartyAction | Skin::PartyActionDisabled) {
            (Skin::PartyActionHover, Skin::PartyActionPressed)
        } else if selected {
            (Skin::SelectedHover, Skin::SelectedPressed)
        } else {
            (Skin::HoverButton, Skin::PressedButton)
        };

        div()
            .id(id.clone())
            .group(id.clone())
            .relative()
            .children(crate::probe::mark(&id))
            .min_w_0()
            .min_h(px(44.))
            .flex_none()
            .focusable()
            .tab_index(0)
            .role(Role::Button)
            .aria_label(label)
            .aria_selected(selected)
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(color("goldHighlight")))
            .cursor_pointer()
            .text_color(color("textPrimary"))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // Enter and Space act as they go down (below); GPUI's own click as they come up would act again.
            .on_click(move |ev, window, cx| {
                if !disabled && !ev.is_keyboard() {
                    click(&(), window, cx);
                }
            })
            .on_key_down(move |ev, window, cx| {
                if !disabled && matches!(ev.keystroke.key.as_str(), "enter" | "space") && !ev.keystroke.modifiers.platform {
                    key(&(), window, cx);
                    cx.stop_propagation();
                }
            })
            .on_a11y_action(gpui::AccessibleAction::Click, move |_, w, cx| {
                if !disabled {
                    action(&(), w, cx);
                }
            })
            .child(self.chrome_states(skin, true))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .invisible()
                    .group_hover(id.clone(), move |s| if disabled { s } else { s.visible() })
                    .child(self.chrome(hover)),
            )
            .child(
                div()
                    .id(SharedString::from(format!("{id}-pressed")))
                    .absolute()
                    .inset_0()
                    .invisible()
                    .group_active(id, move |s| if disabled { s } else { s.visible() })
                    .child(self.chrome(pressed)),
            )
    }
    pub fn button(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        action: impl Fn(&(), &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let label = label.into();
        self.control(id, label.clone(), Skin::Button, action)
            .min_h(px(crate::controls::DEFAULT))
            .px(px(crate::controls::PAD_X))
            .py(px(crate::controls::PAD_Y))
            .flex()
            .items_center()
            .justify_center()
            .child(div().relative().text_color(color("gold")).child(label))
    }
    pub fn party_button(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        action: impl Fn(&(), &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let label = label.into();
        self.control(id, label.clone(), Skin::PartyAction, action)
            .min_h(px(32.))
            .px(px(6.))
            .py(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .font_family(crate::tokens::HEADING_FONT)
            .text_size(px(crate::tokens::text::EMPHASIS))
            .child(div().relative().child(label))
    }
    pub fn icon(&self, file: &str) -> AnyElement {
        gpui::img(self.0.borrow().root.join("icons").join(file)).size(px(16.)).into_any_element()
    }
    /// Three horizontal slices: fixed four-pixel caps and a six-pixel-high stone lip.
    pub fn toolbar_lip(&self) -> AnyElement {
        let cache = self.0.clone();
        let owner = self.1;
        canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                let d = window.scale_factor();
                let w = (f32::from(b.size.width) * d).round().max(8.) as u32;
                let h = (6. * d).round().max(1.) as u32;
                let at = Bounds::new(
                    point(px((f32::from(b.origin.x) * d).round() / d), px((f32::from(b.origin.y) * d).round() / d)),
                    size(px(w as f32 / d), px(h as f32 / d)),
                );
                if let Some(image) = cache.borrow_mut().toolbar_lip(w, h, owner, window) {
                    let _ = window.paint_image(at, at, Default::default(), image, 0, false);
                }
            },
        )
        .w_full()
        .h(px(6.))
        .into_any_element()
    }
    /// Pixel ornaments use the same bounded device-resolution cache as chrome.
    /// Aspect ratio comes from the source, never from a stretched UI rectangle.
    pub fn art(&self, file: &str, width: f32) -> AnyElement {
        let Some(original) = self.0.borrow_mut().original(file.trim_end_matches("#hover")) else { return div().into_any_element() };
        let height = width * original.height() as f32 / original.width().max(1) as f32;
        let file = file.to_string();
        let cache = self.0.clone();
        let owner = self.1;
        canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                let visible = b.intersect(&window.content_mask().bounds);
                if visible.size.width <= px(0.) || visible.size.height <= px(0.) {
                    return;
                }
                let d = window.scale_factor();
                let w = (width * d).round().max(1.) as u32;
                let h = (height * d).round().max(1.) as u32;
                let at = Bounds::new(
                    point(px((f32::from(b.origin.x) * d).round() / d), px((f32::from(b.origin.y) * d).round() / d)),
                    size(px(w as f32 / d), px(h as f32 / d)),
                );
                if let Some(image) = cache.borrow_mut().art(
                    &if file.starts_with("toolbar/") && d > 1. { file.replace(".png", "@2x.png") } else { file.clone() },
                    w,
                    h,
                    owner,
                    window,
                ) {
                    let _ = window.paint_image(at, at, Default::default(), image, 0, false);
                }
            },
        )
        .w(px(width))
        .h(px(height))
        .flex_none()
        .into_any_element()
    }
}
