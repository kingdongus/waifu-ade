//! Shared nearest-neighbour world drawing. GPUI samples images linearly, so
//! cache a physical-resolution raster and draw it 1:1 on device-pixel boundaries.
//! Text and logical hit targets do not pass through this renderer.
use companion_hub::idle_illumination::{Material, radiance};
use companion_hub::{
    hearth::art::Sprite,
    terrain::Raster,
    world::{Pt, Viewport},
};
use gpui::prelude::*;
use gpui::{AnyElement, RenderImage, StyledImage, Window, div, img, px};
use image::{Frame, Rgba, RgbaImage};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

/// Whether the camera is in motion, and whether its zoom is (set by the Hub: from a change until
/// it has rested a moment). Two things wait for the rest. Scenery, while the camera moves at all:
/// what a layer paints is kept and moved or scaled with the camera, and worked out anew when it
/// rests (`scenery.rs`). Rasters, while the zoom moves: a raster is resampled to its exact size on
/// screen so that GPUI's linear sampling shows it pixel for pixel; doing that for every sprite in
/// every frame of a zoom is what made zooming stutter. While the zoom moves, the raster a sprite
/// already has is drawn at the new size (the GPU scales it), and the exact one is made at rest.
static MOVING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ZOOMING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_camera_motion(moving: bool, zooming: bool) {
    MOVING.store(moving, std::sync::atomic::Ordering::Relaxed);
    ZOOMING.store(zooming, std::sync::atomic::Ordering::Relaxed);
}

pub fn camera_moving() -> bool {
    MOVING.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn zooming() -> bool {
    ZOOMING.load(std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, Hash, PartialEq, Eq)]
enum Source {
    File(PathBuf),
    Idle(PathBuf, Material),
    IdleMixed(PathBuf, PathBuf, PathBuf, u8, Material, Option<(PathBuf, PathBuf, [u16; 3])>),
    Unlit(PathBuf),
    Entrance(PathBuf, [u32; 4]),
    Ecology(Vec<PathBuf>, String, [u8; 4], bool, Material),
    Occlusion(PathBuf),
    Frame(PathBuf, [u32; 2], u32, bool),
    Outline(PathBuf, Option<(PathBuf, u8)>, u32),
    Tinted(PathBuf, PathBuf, u32, [i32; 2]),
    Mixed(PathBuf, PathBuf, u8, Option<u32>),
    Terrain(u64, usize, Material),
    UberRim(PathBuf, u32),
    Shadow,
    Immersion(bool),
}
/// One raster where it is drawn: what `PixelImages` works out for a sprite, as plain data. An
/// element per sprite costs layout, style and hit-test bookkeeping that a sprite does not need;
/// where many are drawn (companions, their foes), quads are painted straight into the frame
/// from one element (`batch`).
#[derive(Clone)]
pub struct Quad {
    pub image: Arc<RenderImage>,
    /// Its top left corner, in the logical pixels of the box it was placed in.
    pub at: Pt,
    pub size: [f64; 2],
    pub opacity: f32,
}

impl Quad {
    /// The same raster placed in an enclosing box, `by` further right and down.
    pub fn shifted(mut self, by: Pt) -> Self {
        self.at = Pt { x: self.at.x + by.x, y: self.at.y + by.y };
        self
    }

    pub fn faded(mut self, opacity: f32) -> Self {
        self.opacity *= opacity;
        self
    }

    /// Paint it into the box that starts at `origin`.
    pub fn paint(&self, origin: gpui::Point<gpui::Pixels>, window: &mut Window) {
        self.paint_scaled(origin, 1., window);
    }

    /// Paint it `scale` times as far from `origin` and as large as it was worked out.
    pub fn paint_scaled(&self, origin: gpui::Point<gpui::Pixels>, scale: f64, window: &mut Window) {
        let bounds = gpui::Bounds::new(
            gpui::point(origin.x + px((self.at.x * scale) as f32), origin.y + px((self.at.y * scale) as f32)),
            gpui::size(px((self.size[0] * scale) as f32), px((self.size[1] * scale) as f32)),
        );
        // Nothing of it in the window: nothing to paint.
        if !bounds.intersects(&window.content_mask().bounds) {
            return;
        }
        let image = self.image.clone();
        let paint = |window: &mut Window| {
            let _ = window.paint_image(bounds, bounds, gpui::Corners::default(), image, 0, false);
        };
        if self.opacity < 1. {
            window.with_element_opacity(Some(self.opacity), paint);
        } else {
            paint(window);
        }
    }
}

/// How far beyond the view, in screens, terrain is prepared for a moving camera.
pub const KEPT_MARGIN: f64 = 0.5;

/// Quads worked out at one zoom, painted at `scale` times it from one element filling its
/// parent: places and sizes grow from the parent's corner. For scenery while the camera moves.
pub fn batch_scaled(quads: Rc<Vec<Quad>>, scale: f64) -> AnyElement {
    if quads.is_empty() {
        return div().into_any_element();
    }
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            for quad in quads.iter() {
                quad.paint_scaled(bounds.origin, scale, window);
            }
        },
    )
    .absolute()
    .size_full()
    .into_any_element()
}

/// Quads as one element filling its parent, painted in order.
pub fn batch(quads: Vec<Quad>) -> AnyElement {
    batch_scaled(Rc::new(quads), 1.)
}

struct Cached {
    used: u64,
    bytes: usize,
    image: Arc<RenderImage>,
}

/// Whether a drawing outside the cache still shows this raster: a layer keeps the quads it last
/// painted (and GPUI replays them) long after the cache last handed the raster out, and other
/// layers' drawings age the cache meanwhile. Freeing its texture then would leave that drawing
/// sampling whatever the atlas puts there next.
fn held(cached: &Cached) -> bool {
    Arc::strong_count(&cached.image) > 1
}

pub struct Placement {
    pub offset: Pt,
    pub zoom: f64,
    pub origin: Pt,
    pub view: Viewport,
}

pub struct PixelImages {
    originals: HashMap<PathBuf, Arc<RgbaImage>>,
    /// Files at their own size, for art the GPU scales (icons), as GPUI's `img` shows a file.
    natives: HashMap<PathBuf, Arc<RenderImage>>,
    frames: HashMap<(PathBuf, [u32; 2], u32, bool), Arc<RgbaImage>>,
    regions: HashMap<PathBuf, Rc<Vec<[u32; 4]>>>,
    scaled: HashMap<(Source, u32, u32), Cached>,
    /// The sizes each source is cached at: while the camera moves, the nearest of them is drawn.
    sizes: HashMap<Source, std::collections::BTreeSet<(u32, u32)>>,
    shadow: Arc<RgbaImage>,
    frame: u64,
    pub resamples: u64,
    terrain_generation: Option<u64>,
    /// The cached rasters' bytes, and how many of them are terrain of an older generation.
    total: usize,
    old_terrain: usize,
}
impl Default for PixelImages {
    fn default() -> Self {
        let mut shadow = RgbaImage::new(24, 6);
        for (x, y, p) in shadow.enumerate_pixels_mut() {
            if ((x as f64 + 0.5 - 12.) / 12.).powi(2) + ((y as f64 + 0.5 - 3.) / 3.).powi(2) < 1. {
                *p = Rgba([7, 12, 10, 115]);
            }
        }
        Self {
            originals: HashMap::new(),
            natives: HashMap::new(),
            frames: HashMap::new(),
            regions: HashMap::new(),
            scaled: HashMap::new(),
            sizes: HashMap::new(),
            shadow: Arc::new(shadow),
            frame: 0,
            resamples: 0,
            terrain_generation: None,
            total: 0,
            old_terrain: 0,
        }
    }
}
impl PixelImages {
    pub fn begin(&mut self, window: &mut Window) {
        self.frame += 1;
        // Extent animation replaces terrain repeatedly. Retain only the current
        // generation plus frames still in flight, not seconds of obsolete GPU art.
        // The cache is only searched while it holds terrain of an older generation.
        if self.old_terrain > 0 {
            let stale: Vec<_> = self
                .scaled
                .iter()
                .filter(|((s, _, _), v)| self.outdated(s) && v.used + 2 < self.frame && !held(v))
                .map(|(k, _)| k.clone())
                .collect();
            for key in stale {
                self.remove(&key, window);
            }
        }
        // Sweep stale scales periodically; sort only when there is work to do.
        // Memory pressure is still checked on every frame (including zooming).
        if self.total <= 64 * 1024 * 1024 && !self.frame.is_multiple_of(32) {
            return;
        }
        let mut candidates: Vec<_> =
            self.scaled.iter().filter(|(_, v)| v.used + 2 < self.frame && !held(v)).map(|(k, v)| (k.clone(), v.used)).collect();
        candidates.sort_by_key(|(_, used)| *used);
        for (key, used) in candidates {
            if self.total <= 64 * 1024 * 1024 && used + 120 >= self.frame {
                continue;
            }
            self.remove(&key, window);
        }
    }
    /// Terrain of a generation other than the one last drawn.
    fn outdated(&self, source: &Source) -> bool {
        matches!(source, Source::Terrain(g, ..) if Some(*g) != self.terrain_generation)
    }
    fn remove(&mut self, key: &(Source, u32, u32), window: &mut Window) {
        if let Some(old) = self.scaled.remove(key) {
            if let Some(sizes) = self.sizes.get_mut(&key.0) {
                sizes.remove(&(key.1, key.2));
                if sizes.is_empty() {
                    self.sizes.remove(&key.0);
                }
            }
            self.total -= old.bytes;
            if self.outdated(&key.0) {
                self.old_terrain -= 1;
            }
            let _ = window.drop_image(old.image);
        }
    }
    /// The cached rasters' size, kept as they come and go.
    pub fn bytes(&self) -> usize {
        self.total
    }

    fn image(&mut self, key: Source, source: &RgbaImage, w: u32, h: u32) -> Arc<RenderImage> {
        let key = (key, w.max(1), h.max(1));
        let frame = self.frame;
        if let Some(cached) = self.scaled.get_mut(&key) {
            cached.used = frame;
            return cached.image.clone();
        }
        // Not for rasters with a rim of fixed width around the art (a hover outline, Ubermode's
        // rim): stretched, the rim would leave the sprite it surrounds. They are few.
        if zooming()
            && !matches!(key.0, Source::Outline(..) | Source::UberRim(..))
            && let Some(sizes) = self.sizes.get(&key.0)
            && let Some(&(w, h)) = sizes
                .range(..(key.1, 0))
                .next_back()
                .into_iter()
                .chain(sizes.range((key.1, 0)..).next())
                .min_by_key(|(w, _)| w.abs_diff(key.1))
            && let Some(cached) = self.scaled.get_mut(&(key.0.clone(), w, h))
        {
            cached.used = frame;
            return cached.image.clone();
        }
        let cached = {
            let emission;
            let source = if let Source::Tinted(mask, base, _, offset) = &key.0 {
                emission = companion_hub::lighting::emission_mask_at(&self.originals[base], &self.originals[mask], *offset);
                &emission
            } else if let Source::IdleMixed(_, other, _, step, _, _) = &key.0 {
                emission = companion_hub::hearth::growth::mix_pixels(source, &self.originals[other], *step);
                &emission
            } else if let Source::Ecology(paths, id, weights, mirrored, _) = &key.0 {
                let family = companion_hub::ecology::family_id(id).unwrap();
                let frames: Vec<_> = paths.iter().map(|p| self.originals[p].as_ref()).collect();
                emission = companion_hub::ecology::mix(family, &frames, *weights, *mirrored);
                &emission
            } else if let Source::Entrance(_, rect) = &key.0 {
                emission = companion_hub::lighting::entrance_mask(source, *rect);
                &emission
            } else if matches!(key.0, Source::Occlusion(..)) {
                emission = companion_hub::hearth::art::darkness_material(source);
                &emission
            } else if let Source::Mixed(_, other, step, _) | Source::Outline(_, Some((other, step)), _) = &key.0 {
                emission = companion_hub::hearth::growth::mix_pixels(source, &self.originals[other], *step);
                &emission
            } else {
                source
            };
            let mut raster = nearest(source, key.1, key.2);
            if let Source::Outline(_, _, radius) = &key.0 {
                raster = outline(&raster, *radius);
            }
            if let Source::UberRim(_, radius) = &key.0 {
                raster = outline(&raster, *radius);
                for p in raster.pixels_mut() {
                    p[0] = 216;
                    p[1] = 70;
                    p[2] = 89;
                }
            }
            if let Source::Tinted(_, _, colour, _) = &key.0 {
                for p in raster.pixels_mut() {
                    p[0] = (colour >> 16) as u8;
                    p[1] = (colour >> 8) as u8;
                    p[2] = *colour as u8;
                }
            }
            if let Source::Mixed(_, _, _, Some(colour)) = &key.0 {
                for p in raster.pixels_mut() {
                    p[0] = (colour >> 16) as u8;
                    p[1] = (colour >> 8) as u8;
                    p[2] = *colour as u8;
                }
            }
            let material = match &key.0 {
                Source::Idle(_, m) | Source::IdleMixed(_, _, _, _, m, _) | Source::Terrain(_, _, m) | Source::Ecology(_, _, _, _, m)
                    if !m.empty() =>
                {
                    Some(m)
                }
                _ => None,
            };
            if let Some(m) = material {
                let mask = m.mask.as_ref().and_then(|p| self.originals.get(Path::new(p))).map(|m| m.as_ref());
                let mixed_mask;
                let mask = if let Source::IdleMixed(_, _, other, step, _, _) = &key.0 {
                    mixed_mask = companion_hub::hearth::growth::mix_pixels(mask.unwrap(), &self.originals[other], *step);
                    Some(&mixed_mask)
                } else if let Source::Ecology(_, id, weights, _, _) = &key.0 {
                    let f = companion_hub::ecology::family_id(id).unwrap();
                    mixed_mask = RgbaImage::from_fn(f.size[0], f.size[1], |x, y| {
                        let sx = x as i32 - f.anchor[0] as i32 + f.mature().anchor[0] as i32;
                        let sy = y as i32 - f.anchor[1] as i32 + f.mature().anchor[1] as i32;
                        let v = mask.filter(|m| sx >= 0 && sy >= 0 && sx < m.width() as i32 && sy < m.height() as i32).map_or(0, |m| {
                            (u16::from(m.get_pixel(sx as u32, sy as u32)[0]) * u16::from(weights[f.frames.len()]) / 32) as u8
                        });
                        Rgba([v, v, v, 255])
                    });
                    Some(&mixed_mask)
                } else {
                    mask
                };
                let mut light = radiance(source, mask, m);
                if let Source::IdleMixed(_, _, _, step, _, Some((a, b, energy))) = &key.0 {
                    let coverage = companion_hub::hearth::growth::mix_pixels(&self.originals[a], &self.originals[b], *step);
                    let extra = radiance(source, Some(&coverage), &Material { emission: *energy, ..Default::default() });
                    for (base, addition) in light.pixels_mut().zip(extra.pixels()) {
                        for c in 0..3 {
                            base[c] = base[c].saturating_add(addition[c]);
                        }
                    }
                }
                let light = nearest(&light, key.1, key.2);
                let mut packed = RgbaImage::new(key.1, key.2 * 2);
                image::imageops::replace(&mut packed, &raster, 0, 0);
                image::imageops::replace(&mut packed, &light, 0, i64::from(key.2));
                raster = packed;
            }
            for p in raster.pixels_mut() {
                p.0.swap(0, 2);
            }
            self.resamples += 1;
            let bytes = raster.as_raw().len();
            let image = RenderImage::new(vec![Frame::new(raster)]);
            let image = if material.is_some() {
                image.with_world_radiance()
            } else if matches!(
                key.0,
                Source::Tinted(..)
                    | Source::Mixed(_, _, _, Some(_))
                    | Source::Outline(..)
                    | Source::UberRim(..)
                    | Source::Unlit(..)
                    | Source::Entrance(..)
                    | Source::Occlusion(..)
                    | Source::Shadow
            ) {
                image
            } else {
                image.with_world_lighting()
            };
            Cached { used: frame, bytes, image: Arc::new(image) }
        };
        self.total += cached.bytes;
        if self.outdated(&key.0) {
            self.old_terrain += 1;
        }
        let image = cached.image.clone();
        self.sizes.entry(key.0.clone()).or_default().insert((key.1, key.2));
        self.scaled.insert(key, cached);
        image
    }

    /// Width determines one uniform scale; height always comes from the source aspect ratio.
    pub fn file(&mut self, path: &Path, at: Pt, width: f64, origin: Pt, window: &Window) -> AnyElement {
        let Some(source) = self.original(path) else { return div().into_any_element() };
        self.sprite(Source::File(path.to_owned()), &source, at, width, origin, window)
    }
    pub fn idle(&mut self, path: &Path, material: Material, at: Pt, width: f64, origin: Pt, window: &Window) -> AnyElement {
        match self.idle_quad(path, material, at, width, origin, window) {
            Some(quad) => element(quad.image, quad.at, quad.size),
            None => div().into_any_element(),
        }
    }

    /// `idle` as a quad.
    pub fn idle_quad(&mut self, path: &Path, material: Material, at: Pt, width: f64, origin: Pt, window: &Window) -> Option<Quad> {
        if material.empty() {
            return self.file_quad(path, at, width, origin, window);
        }
        let source = self.original(path)?;
        if let Some(mask) = &material.mask {
            self.original(Path::new(mask));
        }
        Some(self.sprite_quad(Source::Idle(path.to_owned(), material), &source, at, width, origin, window))
    }

    /// Sample a full-stage emission mask in a cropped body's anchor space. Original masks
    /// remain intact; the aligned sample is cached once alongside the decoded body.
    #[allow(clippy::too_many_arguments)]
    pub fn idle_body_quad(
        &mut self,
        body: &Path,
        mask: &Path,
        offset: [i32; 2],
        mut material: Material,
        at: Pt,
        width: f64,
        origin: Pt,
        window: &Window,
    ) -> Option<Quad> {
        let source = self.original(body)?;
        if material.mask.is_some() {
            let full = self.original(mask)?;
            let key = PathBuf::from(format!("{}.{}.{}.aligned-mask", body.display(), offset[0], offset[1]));
            self.originals.entry(key.clone()).or_insert_with(|| {
                Arc::new(RgbaImage::from_fn(source.width(), source.height(), |x, y| {
                    let x = x as i32 + offset[0];
                    let y = y as i32 + offset[1];
                    if x >= 0 && y >= 0 && x < full.width() as i32 && y < full.height() as i32 {
                        *full.get_pixel(x as u32, y as u32)
                    } else {
                        Rgba([0, 0, 0, 0])
                    }
                }))
            });
            material.mask = Some(key.to_string_lossy().into_owned());
        }
        Some(self.sprite_quad(Source::Idle(body.to_owned(), material), &source, at, width, origin, window))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn idle_mixed(
        &mut self,
        base: &Path,
        other: &Path,
        mask: &Path,
        other_mask: &Path,
        step: u8,
        gain: f32,
        receiving: Option<(&Path, &Path, f32)>,
        at: Pt,
        width: f64,
        origin: Pt,
        window: &Window,
    ) -> AnyElement {
        let Some(source) = self.original(base) else { return div().into_any_element() };
        for p in [other, mask, other_mask] {
            if self.original(p).is_none() {
                return self.file(base, at, width, origin, window);
            }
        }
        let receiving = receiving.and_then(|(a, b, gain)| {
            self.original(a)?;
            self.original(b)?;
            Some((a.to_owned(), b.to_owned(), companion_hub::idle_illumination::energy("#70B7AD", gain)))
        });
        let m = Material {
            mask: Some(mask.to_string_lossy().into_owned()),
            emission: companion_hub::idle_illumination::energy("#E3D7A3", gain),
            ..Default::default()
        };
        self.sprite(
            Source::IdleMixed(base.to_owned(), other.to_owned(), other_mask.to_owned(), step, m, receiving),
            &source,
            at,
            width,
            origin,
            window,
        )
    }

    pub fn entrance(&mut self, path: &Path, rect: [u32; 4], at: Pt, width: f64, origin: Pt, window: &Window) -> AnyElement {
        let Some(source) = self.original(path) else { return div().into_any_element() };
        self.sprite(Source::Entrance(path.to_owned(), rect), &source, at, width, origin, window)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ecology_quad(
        &mut self,
        root: &Path,
        family: &companion_hub::ecology::Family,
        material: Material,
        weights: [u8; 4],
        mirrored: bool,
        at: Pt,
        scale: f64,
        origin: Pt,
        window: &Window,
    ) -> Option<Quad> {
        if let Some(mask) = &material.mask {
            self.original(Path::new(mask));
        }
        let paths: Vec<_> = family.frames.iter().map(|f| root.join(&f.file)).collect();
        for p in &paths {
            self.original(p)?;
        }
        let source = self.originals[paths.last().unwrap()].clone();
        Some(self.sprite_quad(
            Source::Ecology(paths, family.id.clone(), weights, mirrored, material),
            &source,
            at,
            family.size[0] as f64 * scale,
            origin,
            window,
        ))
    }

    /// Bounded native premultiplied crossfades. The foundation is drawn once.
    #[allow(clippy::too_many_arguments)]
    pub fn mixed(
        &mut self,
        a: &Path,
        b: &Path,
        step: u8,
        tint: Option<u32>,
        at: Pt,
        width: f64,
        origin: Pt,
        window: &Window,
    ) -> AnyElement {
        let Some(source) = self.original(a) else { return div().into_any_element() };
        if self.original(b).is_none() {
            return div().into_any_element();
        }
        self.sprite(Source::Mixed(a.to_owned(), b.to_owned(), step, tint), &source, at, width, origin, window)
    }
    /// Opaque/semipaque authored darkness; never an additive black light.
    pub fn unlit(&mut self, path: &Path, at: Pt, width: f64, origin: Pt, window: &Window) -> AnyElement {
        let Some(source) = self.original(path) else { return div().into_any_element() };
        self.sprite(Source::Unlit(path.to_owned()), &source, at, width, origin, window)
    }

    pub fn darkness(&mut self, path: &Path, at: Pt, width: f64, origin: Pt, window: &Window) -> AnyElement {
        let Some(source) = self.original(path) else { return div().into_any_element() };
        self.sprite(Source::Occlusion(path.to_owned()), &source, at, width, origin, window)
    }

    /// A renderer-owned emission mask. Colour and scale are cached; only the
    /// element opacity changes during a pulse. Placement is identical to `file`.
    #[allow(clippy::too_many_arguments)]
    pub fn emission(&mut self, base: &Path, path: &Path, colour: u32, at: Pt, width: f64, origin: Pt, window: &Window) -> AnyElement {
        self.emission_at(base, path, colour, [0, 0], at, width, origin, window)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn emission_at(
        &mut self,
        base: &Path,
        path: &Path,
        colour: u32,
        offset: [i32; 2],
        at: Pt,
        width: f64,
        origin: Pt,
        window: &Window,
    ) -> AnyElement {
        let Some(_) = self.original(path) else { return div().into_any_element() };
        let Some(base_source) = self.original(base) else { return div().into_any_element() };
        self.sprite(Source::Tinted(path.to_owned(), base.to_owned(), colour, offset), &base_source, at, width, origin, window)
    }

    /// Horizontal sheet frames, decoded/cropped once, scaled through the same
    /// bounded nearest-neighbour cache as the world. No per-frame file reads.
    #[allow(clippy::too_many_arguments)]
    pub fn sheet(
        &mut self,
        path: &Path,
        frame: u32,
        count: u32,
        flipped: bool,
        at: Pt,
        width: f64,
        origin: Pt,
        window: &Window,
    ) -> AnyElement {
        self.atlas(path, frame, [count, 1], flipped, at, width, origin, window)
    }

    /// Native two-dimensional atlas; cached frame identity includes its layout.
    #[allow(clippy::too_many_arguments)]
    pub fn atlas(
        &mut self,
        path: &Path,
        frame: u32,
        layout: [u32; 2],
        flipped: bool,
        at: Pt,
        width: f64,
        origin: Pt,
        window: &Window,
    ) -> AnyElement {
        match self.atlas_quad(path, frame, layout, flipped, at, width, origin, window) {
            Some(quad) => element(quad.image, quad.at, quad.size),
            None => div().into_any_element(),
        }
    }

    /// `atlas` as a quad.
    #[allow(clippy::too_many_arguments)]
    pub fn atlas_quad(
        &mut self,
        path: &Path,
        frame: u32,
        layout: [u32; 2],
        flipped: bool,
        at: Pt,
        width: f64,
        origin: Pt,
        window: &Window,
    ) -> Option<Quad> {
        let [columns, rows] = layout;
        let key = (path.to_owned(), layout, frame, flipped);
        if !self.frames.contains_key(&key) {
            let source = self.original(path)?;
            if columns == 0
                || rows == 0
                || frame >= columns.saturating_mul(rows)
                || !source.width().is_multiple_of(columns)
                || !source.height().is_multiple_of(rows)
            {
                return None;
            }
            let (w, h) = (source.width() / columns, source.height() / rows);
            let mut crop = image::imageops::crop_imm(&*source, frame % columns * w, frame / columns * h, w, h).to_image();
            if flipped {
                image::imageops::flip_horizontal_in_place(&mut crop);
            }
            self.frames.insert(key.clone(), Arc::new(crop));
        }
        let source = self.frames[&key].clone();
        Some(self.sprite_quad(Source::Frame(path.to_owned(), layout, frame, flipped), &source, at, width, origin, window))
    }

    fn original(&mut self, path: &Path) -> Option<Arc<RgbaImage>> {
        if !self.originals.contains_key(path) {
            let source = image::open(path).ok()?;
            self.originals.insert(path.to_owned(), Arc::new(source.into_rgba8()));
        }
        Some(self.originals[path].clone())
    }

    /// Reuse the decoded, unhighlighted sprite. Hover glows never enlarge the
    /// interactive shape, and each Beacon stage has its own cached silhouette.
    pub fn hit_regions(&mut self, path: &Path) -> Rc<Vec<[u32; 4]>> {
        if let Some(regions) = self.regions.get(path) {
            return regions.clone();
        }
        let regions = Rc::new(self.original(path).map_or_else(Vec::new, |p| companion_hub::hearth::art::opaque_regions(&p)));
        self.regions.insert(path.to_owned(), regions.clone());
        regions
    }

    fn sprite(&mut self, key: Source, source: &RgbaImage, at: Pt, width: f64, origin: Pt, window: &Window) -> AnyElement {
        let quad = self.sprite_quad(key, source, at, width, origin, window);
        element(quad.image, quad.at, quad.size)
    }

    fn sprite_quad(&mut self, key: Source, source: &RgbaImage, at: Pt, width: f64, origin: Pt, window: &Window) -> Quad {
        let d = window.scale_factor() as f64;
        let dimensions = if let Source::Ecology(_, id, _, _, _) = &key {
            let family = companion_hub::ecology::family_id(id).unwrap();
            family.size
        } else {
            [source.width(), source.height()]
        };
        let scale = width / dimensions[0] as f64;
        let w = (width * d).round().max(1.) as u32;
        let h = (dimensions[1] as f64 * scale * d).round().max(1.) as u32;
        let padding = match &key {
            Source::Outline(_, _, radius) | Source::UberRim(_, radius) => radius * 2,
            _ => 0,
        };
        let image = self.image(key, source, w, h);
        let at = Pt { x: ((at.x + origin.x) * d).round() / d - origin.x, y: ((at.y + origin.y) * d).round() / d - origin.y };
        Quad {
            image,
            at: Pt { x: at.x - padding as f64 / d, y: at.y - padding as f64 / d },
            size: [(w + 2 * padding) as f64 / d, (h + 2 * padding) as f64 / d],
            opacity: 1.,
        }
    }

    /// `file` as a quad.
    pub fn file_quad(&mut self, path: &Path, at: Pt, width: f64, origin: Pt, window: &Window) -> Option<Quad> {
        let source = self.original(path)?;
        Some(self.sprite_quad(Source::File(path.to_owned()), &source, at, width, origin, window))
    }

    /// A contact shadow beneath a sprite.
    pub fn shadow_quad(&mut self, at: Pt, width: f64, origin: Pt, window: &Window) -> Quad {
        let source = self.shadow.clone();
        self.sprite_quad(Source::Shadow, &source, at, width, origin, window)
    }

    /// A quiet pixel-art contact surface beneath partially buried/submerged enemies.
    /// It follows the actor ground anchor; it is neither a collider nor an emission source.
    pub fn immersion_quad(&mut self, magma: bool, at: Pt, width: f64, origin: Pt, window: &Window) -> Quad {
        static SURFACES: std::sync::LazyLock<[RgbaImage; 2]> = std::sync::LazyLock::new(|| {
            [false, true].map(|magma| {
                let mut image = RgbaImage::new(96, 20);
                for y in 0..20 {
                    for x in 0..96 {
                        let distance = ((x as f64 - 47.5) / 47.).powi(2) + ((y as f64 - 9.5) / 9.).powi(2);
                        if distance < 1. {
                            let color = if magma {
                                if distance > 0.76 {
                                    [65, 46, 49, 255]
                                } else if distance > 0.57 {
                                    [167, 78, 45, 255]
                                } else {
                                    [101, 47, 43, 255]
                                }
                            } else if distance > 0.76 {
                                [137, 110, 77, 255]
                            } else {
                                [66, 53, 48, 255]
                            };
                            image.put_pixel(x, y, Rgba(color));
                        }
                    }
                }
                image
            })
        });
        self.sprite_quad(Source::Immersion(magma), &SURFACES[usize::from(magma)], at, width, origin, window)
    }

    /// `uber_rim` as a quad.
    pub fn uber_rim_quad(&mut self, path: &Path, at: Pt, width: f64, origin: Pt, window: &Window) -> Option<Quad> {
        let source = self.original(path)?;
        Some(self.sprite_quad(Source::UberRim(path.to_owned(), window.scale_factor().ceil() as u32), &source, at, width, origin, window))
    }

    /// A file at its own size, drawn into `size` at `at`: the GPU scales it, as it does for GPUI's
    /// `img` of a file. For icons, which are not pixel art at the size they are shown.
    pub fn native_quad(&mut self, path: &Path, at: Pt, size: [f64; 2]) -> Option<Quad> {
        if !self.natives.contains_key(path) {
            let source = self.original(path)?;
            let mut pixels = (*source).clone();
            // GPUI's images are BGRA.
            for p in pixels.pixels_mut() {
                p.0.swap(0, 2);
            }
            self.natives.insert(path.to_owned(), Arc::new(RenderImage::new(vec![Frame::new(pixels)])));
        }
        Some(Quad { image: self.natives[path].clone(), at, size, opacity: 1. })
    }

    pub fn element(&mut self, root: &Path, sprite: &Sprite, at: Pt, scale: f64, origin: Pt, window: &Window) -> AnyElement {
        self.file(
            &root.join(&sprite.path),
            Pt { x: at.x - sprite.anchor[0] * scale, y: at.y - sprite.anchor[1] * scale },
            sprite.size[0] as f64 * scale,
            origin,
            window,
        )
    }

    pub fn outlined_element(&mut self, root: &Path, sprite: &Sprite, at: Pt, scale: f64, origin: Pt, window: &Window) -> AnyElement {
        let top = Pt { x: at.x - sprite.anchor[0] * scale, y: at.y - sprite.anchor[1] * scale };
        div()
            .absolute()
            .size_0()
            .child(self.outline(&root.join(&sprite.path), None, top, sprite.size[0] as f64 * scale, origin, window))
            .child(self.element(root, sprite, at, scale, origin, window))
            .into_any_element()
    }

    /// A cached, unlit silhouette halo drawn beneath the original art. A mixed
    /// body uses the same crossfade as its pixels; moving pieces keep their own
    /// anchors. Hover never flattens the animated Beacon into a reference image.
    #[allow(clippy::too_many_arguments)]
    pub fn outline(&mut self, path: &Path, blend: Option<(&Path, u8)>, at: Pt, width: f64, origin: Pt, window: &Window) -> AnyElement {
        let Some(source) = self.original(path) else { return div().into_any_element() };
        if blend.is_some_and(|(other, _)| self.original(other).is_none()) {
            return div().into_any_element();
        }
        self.sprite(
            Source::Outline(
                path.to_owned(),
                blend.map(|(other, step)| (other.to_owned(), step)),
                (1.5 * window.scale_factor()).ceil().max(1.) as u32,
            ),
            &source,
            at,
            width,
            origin,
            window,
        )
    }

    /// Chunk edges share one rounded island origin. Panning translates the whole
    /// raster; it cannot change individual tile widths or open seams between chunks.
    pub fn terrain_idle_quads(
        &mut self,
        raster: &Raster,
        generation: u64,
        placement: Placement,
        pools: &[companion_hub::idle_illumination::Pool],
        window: &Window,
    ) -> Vec<Quad> {
        if self.terrain_generation != Some(generation) {
            self.terrain_generation = Some(generation);
            self.old_terrain = self.scaled.keys().filter(|(s, _, _)| self.outdated(s)).count();
        }
        let Placement { offset, zoom, origin, view } = placement;
        let d = window.scale_factor() as f64;
        let scale = raster.pixel_size * zoom * d;
        let anchor = Pt {
            x: ((origin.x + (offset.x + raster.origin[0]) * zoom) * d).round(),
            y: ((origin.y + (offset.y + raster.origin[1]) * zoom) * d).round(),
        };
        let mut quads = vec![];
        // Chunks up to `KEPT_MARGIN` of a screen beyond the view are kept: while the camera
        // moves, what was worked out is moved with it, and what comes into view has to be there.
        let (margin_x, margin_y) = (view.width * d * KEPT_MARGIN, view.height * d * KEPT_MARGIN);
        for (i, c) in raster.chunks.iter().enumerate() {
            let left = anchor.x + (c.at[0] as f64 * scale).round();
            let top = anchor.y + (c.at[1] as f64 * scale).round();
            let right = anchor.x + ((c.at[0] + c.pixels.width()) as f64 * scale).round();
            let bottom = anchor.y + ((c.at[1] + c.pixels.height()) as f64 * scale).round();
            if right < -margin_x || bottom < -margin_y || left > view.width * d + margin_x || top > view.height * d + margin_y {
                continue;
            }
            let (w, h) = ((right - left) as u32, (bottom - top) as u32);
            if w == 0 || h == 0 {
                continue;
            }
            let material = Material {
                pools: pools
                    .iter()
                    .map(|p| {
                        p.shifted(
                            [raster.origin[0] + c.at[0] as f64 * raster.pixel_size, raster.origin[1] + c.at[1] as f64 * raster.pixel_size],
                            raster.pixel_size,
                        )
                    })
                    .collect(),
                ..Default::default()
            };
            let image = self.image(Source::Terrain(generation, i, material), &c.pixels, w, h);
            quads.push(Quad {
                image,
                at: Pt { x: left / d - origin.x, y: top / d - origin.y },
                size: [w as f64 / d, h as f64 / d],
                opacity: 1.,
            });
        }
        quads
    }
}

/// Sample the centre of each destination pixel, as image's nearest filter does.
/// Direct RGBA copies avoid two filter passes and an intermediate float image.
fn nearest(source: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    if source.dimensions() == (width, height) {
        return source.clone();
    }
    let columns = source.width() as f32 / width as f32;
    let rows = source.height() as f32 / height as f32;
    let xs: Vec<_> = (0..width).map(|x| ((x as f32 + 0.5) * columns) as u32).collect();
    RgbaImage::from_fn(width, height, |x, y| *source.get_pixel(xs[x as usize], ((y as f32 + 0.5) * rows) as u32))
}

/// Two discrete gold bands around visible pixels, with padding for art that
/// touches its canvas edge. The original art is drawn separately, above all
/// halos in an assembly, so overlapping pieces have no interior glow seams.
fn outline(source: &RgbaImage, radius: u32) -> RgbaImage {
    let padding = radius * 2;
    let (w, h) = (source.width() + padding * 2, source.height() + padding * 2);
    // Distance to solid art in the Chebyshev metric: two linear passes rather
    // than a neighbourhood scan per pixel. Faint smoke/glow isn't a hit shape.
    let far = padding + 1;
    let mut distance = vec![far; (w * h) as usize];
    for (x, y, p) in source.enumerate_pixels() {
        if p[3] >= 128 {
            distance[((y + padding) * w + x + padding) as usize] = 0;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            if x > 0 {
                distance[i] = distance[i].min(distance[i - 1] + 1);
            }
            if y > 0 {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    distance[i] = distance[i].min(distance[((y - 1) * w + nx) as usize] + 1);
                }
            }
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let i = (y * w + x) as usize;
            if x + 1 < w {
                distance[i] = distance[i].min(distance[i + 1] + 1);
            }
            if y + 1 < h {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    distance[i] = distance[i].min(distance[((y + 1) * w + nx) as usize] + 1);
                }
            }
        }
    }
    RgbaImage::from_fn(w, h, |x, y| {
        let d = distance[(y * w + x) as usize];
        Rgba([
            255,
            217,
            118,
            if d > 0 && d <= radius {
                230
            } else if d > radius && d <= padding {
                55
            } else {
                0
            },
        ])
    })
}

fn element(image: Arc<RenderImage>, at: Pt, size: [f64; 2]) -> AnyElement {
    img(image)
        .absolute()
        .left(px(at.x as f32))
        .top(px(at.y as f32))
        .w(px(size[0] as f32))
        .h(px(size[1] as f32))
        .object_fit(gpui::ObjectFit::Fill)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_art_sampling_matches_the_nearest_filter() {
        use image::imageops::{FilterType, resize};
        for (w, h) in [(1, 7), (7, 5), (32, 48), (128, 83)] {
            let source = RgbaImage::from_fn(w, h, |x, y| Rgba([x as u8, y as u8, (x ^ y) as u8, (x * y) as u8]));
            for (width, height) in [(1, 1), (w, h), (w * 2, h * 2), (16, 24), (53, 71), (3, 10)] {
                assert_eq!(nearest(&source, width, height), resize(&source, width, height, FilterType::Nearest));
            }
        }
    }

    #[test]
    fn glow_follows_alpha_without_moving_or_recolouring_art() {
        let mut sprite = RgbaImage::new(16, 16);
        sprite.put_pixel(0, 15, Rgba([20, 70, 110, 255]));
        sprite.put_pixel(8, 8, Rgba([80, 30, 10, 255]));
        let glow = outline(&sprite, 2);
        assert_eq!(glow.dimensions(), (24, 24));
        assert_eq!(glow.get_pixel(4, 19)[3], 0, "the halo does not duplicate the original art");
        assert_eq!(glow.get_pixel(12, 12)[3], 0);
        assert_eq!(glow.get_pixel(3, 19)[3], 230, "outline survives at a canvas edge");
        assert_eq!(glow.get_pixel(0, 19)[3], 55, "soft outer band");
        assert_eq!(glow.get_pixel(4, 4)[3], 0, "no rectangle around transparent padding");
        assert_eq!(glow.get_pixel(12, 15)[3], 55);
        assert_eq!(glow.get_pixel(12, 17)[3], 0);
        let mut assembled = glow;
        image::imageops::overlay(&mut assembled, &sprite, 4, 4);
        assert_eq!(assembled.get_pixel(4, 19), sprite.get_pixel(0, 15));
        assert_eq!(assembled.get_pixel(12, 12), sprite.get_pixel(8, 8));
    }
}
