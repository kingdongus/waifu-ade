use super::*;

pub struct Chunk {
    pub at: [u32; 2],
    pub pixels: RgbaImage,
}
pub struct Raster {
    /// Offset from the unchanged logical island origin, in world units.
    pub origin: [f64; 2],
    pub pixel_size: f64,
    pub size: [u32; 2],
    pub chunks: Vec<Chunk>,
    pub streams: Vec<Stream>,
}
impl Raster {
    pub(super) fn from_image(out: RgbaImage, origin: [f64; 2], pixel_size: f64, streams: Vec<Stream>) -> Self {
        let (w, h) = out.dimensions();
        let mut chunks = Vec::new();
        for y in (0..h).step_by(CHUNK as usize) {
            for x in (0..w).step_by(CHUNK as usize) {
                // Narrow roots and chains can be the only marks in a chunk.
                // Keep empty margins out of the CPU and zoomed texture caches.
                let (mut left, mut top, mut right, mut bottom) = (w, h, x, y);
                for row in y..(y + CHUNK).min(h) {
                    for col in x..(x + CHUNK).min(w) {
                        if out[(col, row)][3] != 0 {
                            left = left.min(col);
                            top = top.min(row);
                            right = right.max(col + 1);
                            bottom = row + 1;
                        }
                    }
                }
                if left < right {
                    let pixels = image::imageops::crop_imm(&out, left, top, right - left, bottom - top).to_image();
                    chunks.push(Chunk { at: [left, top], pixels });
                }
            }
        }
        Self { origin, pixel_size, size: [w, h], chunks, streams }
    }
    pub fn image(&self) -> RgbaImage {
        let mut out = RgbaImage::new(self.size[0], self.size[1]);
        for c in &self.chunks {
            image::imageops::overlay(&mut out, &c.pixels, c.at[0] as i64, c.at[1] as i64);
        }
        out
    }
    pub fn bytes(&self) -> usize {
        self.chunks.iter().map(|c| c.pixels.as_raw().len()).sum()
    }
}

/// Scanline fill at pixel centres, without anti-aliasing or a change to the polygon.
fn mask(poly: &[[f64; 2]], origin: [f64; 2], pixel: f64, w: usize, h: usize) -> Vec<bool> {
    let mut out = vec![false; w * h];
    for y in 0..h {
        let wy = origin[1] + (y as f64 + 0.5) * pixel;
        let mut crossings = Vec::with_capacity(8);
        for (a, b) in poly.iter().zip(poly.iter().cycle().skip(1)).take(poly.len()) {
            if (a[1] > wy) != (b[1] > wy) {
                crossings.push(a[0] + (wy - a[1]) * (b[0] - a[0]) / (b[1] - a[1]));
            }
        }
        crossings.sort_by(f64::total_cmp);
        for pair in crossings.as_chunks::<2>().0 {
            let x0 = ((pair[0] - origin[0]) / pixel - 0.5).ceil().max(0.) as usize;
            let x1 = ((pair[1] - origin[0]) / pixel - 0.5).ceil().max(0.).min(w as f64) as usize;
            if x0 < x1 {
                out[y * w + x0..y * w + x1].fill(true);
            }
        }
    }
    out
}

pub(crate) fn noise(seed: u32, x: f64, y: f64) -> f64 {
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let smooth = |v: f64| v * v * (3. - 2. * v);
    let (u, v) = (smooth(x - x.floor()), smooth(y - y.floor()));
    let n = |dx, dy| hash(seed, ix + dx, iy + dy) as f64 / u32::MAX as f64;
    (n(0, 0) * (1. - u) + n(1, 0) * u) * (1. - v) + (n(0, 1) * (1. - u) + n(1, 1) * u) * v
}

pub(crate) fn mix(a: Rgba<u8>, b: Rgba<u8>, amount: f64) -> Rgba<u8> {
    let mut c = a;
    for i in 0..3 {
        c[i] = (a[i] as f64 * (1. - amount) + b[i] as f64 * amount).round().clamp(0., 255.) as u8;
    }
    c
}
pub(crate) fn shade(a: Rgba<u8>, amount: f64) -> Rgba<u8> {
    let mut c = a;
    for i in 0..3 {
        c[i] = (c[i] as f64 * amount).round().clamp(0., 255.) as u8;
    }
    c
}

pub fn render(renderer: &Renderer, recipe: &Recipe) -> Raster {
    let material = renderer.materials.get(&recipe.material).unwrap_or(&renderer.materials["hearth"]);
    let all = recipe.outline.iter().chain(&recipe.rock);
    let [left, top, right, bottom] = all.fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| {
        [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]
    });
    // Geological mass is bounded by 1.55. Reserve enough raster space for
    // every column, including contour extrema missed by the legacy sampled strip.
    let bottom = recipe
        .cliff_depth
        .map_or(bottom, |depth| bottom.max(recipe.outline.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max) + depth * 1.55));
    let underside = recipe.cliff_depth.and_then(|_| renderer.undersides.get(&recipe.material));
    let extra = if underside.is_some() { underside::MAX_HEIGHT } else { 0. };
    let mut pixel = renderer.pixel_size;
    // Exceptionally large projects use a multiple of the same grid, with a hard
    // CPU buffer budget. Camera zoom never triggers regeneration.
    while ((right - left) / pixel + 32.) * ((bottom + extra - top) / pixel + 32.) > 4_194_304. {
        pixel *= 2.;
    }
    let unit = TILE as f64 * pixel;
    let origin = [
        ((left - recipe.anchor[0]) / unit).floor() * unit + recipe.anchor[0],
        ((top - recipe.anchor[1]) / unit).floor() * unit + recipe.anchor[1],
    ];
    let w = ((right - origin[0]) / unit).ceil() as usize * TILE as usize;
    let h = ((bottom - origin[1]) / unit).ceil() as usize * TILE as usize;
    let surface = mask(&recipe.outline, origin, pixel, w, h);
    let mut rock = mask(&recipe.rock, origin, pixel, w, h);
    let mut cliff_heights = vec![0; w];
    if let Some(depth) = recipe.cliff_depth {
        // Extrude each occupied vertical interval independently. Taking only
        // the maximum Y intersection loses the faces beneath rear ledges.
        for x in 0..w {
            let wx = origin[0] + (x as f64 + 0.5) * pixel - recipe.anchor[0];
            let (mass, _, u) = crate::satellite::geology(recipe.seed, wx);
            let height = (depth * mass * (0.88 + 0.12 * (u * 4.).floor() / 4.) / pixel).round() as usize;
            cliff_heights[x] = height;
            let mut last_top = None;
            for y in 0..h {
                if surface[y * w + x] {
                    last_top = Some(y);
                }
                rock[y * w + x] = last_top.is_some_and(|top| y - top <= height);
            }
        }
    }
    let inside = |x: i32, y: i32| x >= 0 && y >= 0 && x < w as i32 && y < h as i32 && surface[y as usize * w + x as usize];
    let mut front = vec![0; w];
    let mut bottom = vec![0; w];
    for y in 0..h {
        for x in 0..w {
            if surface[y * w + x] {
                front[x] = y;
            }
            if rock[y * w + x] {
                bottom[x] = y;
            }
        }
    }
    let mut out = RgbaImage::new(w as u32, h as u32);
    let ground: Vec<_> = (0..8).map(|i| material.tile(&format!("ground/ground_{i:02}.png"))).collect();
    let cliffs: Vec<_> = (0..4).map(|i| material.tile(&format!("cliff/face_{i:02}.png"))).collect();
    let edges: Vec<_> = (0..16).map(|i| material.tile(&format!("island_outline/corners_{i:02}.png"))).collect();
    let (gx, gy) = (((origin[0] - recipe.anchor[0]) / pixel) as i32, ((origin[1] - recipe.anchor[1]) / pixel) as i32);
    let swamp = (recipe.material == "poison_swamp").then(|| crate::swamp::Field::new(recipe.seed));
    let identity =
        crate::identity::Kind::of(&recipe.material).map(|k| (crate::identity::Field::new(k, recipe.seed), &renderer.identities[&k]));
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !surface[i] && !rock[i] {
                continue;
            }
            if recipe.cliff_depth.is_some() && surface[i] {
                front[x] = y;
            }
            let face_bottom = if recipe.cliff_depth.is_some() { front[x] + cliff_heights[x] } else { bottom[x] };
            let (tx, ty) = ((gx + x as i32).div_euclid(16), (gy + y as i32).div_euclid(16));
            let (u, v) = ((gx + x as i32).rem_euclid(16) as u32, (gy + y as i32).rem_euclid(16) as u32);
            let seed = hash(recipe.seed, tx, ty);
            let at = [origin[0] + (x as f64 + 0.5) * pixel, origin[1] + (y as f64 + 0.5) * pixel];
            let mut color;
            if let Some((field, art)) = identity {
                let p = crate::world::Pt { x: at[0] - recipe.anchor[0], y: (at[1] - recipe.anchor[1]) / recipe.depth_scale };
                if surface[i] {
                    color = art.surface(field, p);
                    let (xi, yi) = (x as i32, y as i32);
                    if !inside(xi - 1, yi) || !inside(xi + 1, yi) || !inside(xi, yi - 1) || !inside(xi, yi + 1) {
                        color = shade(color, 0.82);
                    }
                } else {
                    let distance = y.saturating_sub(front[x]);
                    let depth = face_bottom.saturating_sub(front[x]).max(1);
                    color = art.face(field, p, distance as f64 / depth as f64);
                }
            } else if let Some(field) = swamp {
                let p = crate::world::Pt { x: at[0] - recipe.anchor[0], y: (at[1] - recipe.anchor[1]) / recipe.depth_scale };
                if surface[i] {
                    let ground = field.material(p);
                    color = renderer.swamp.sample(field, p, ground);
                    let d = field.bank_distance(p);
                    // A narrow damp bank and a dark recessed waterline; never
                    // a bright continuous shoreline or a transparent pool.
                    if (-3. ..0.).contains(&d) {
                        color = shade(color, 0.76);
                    }
                    if (0. ..3.).contains(&d) {
                        color = shade(color, 0.88);
                    }
                    let (xi, yi) = (x as i32, y as i32);
                    if !inside(xi - 1, yi) || !inside(xi + 1, yi) || !inside(xi, yi - 1) || !inside(xi, yi + 1) {
                        color = shade(renderer.swamp.sample(field, p, crate::swamp::Ground::Peat), 0.83);
                    }
                } else {
                    let distance = y.saturating_sub(front[x]);
                    let depth = face_bottom.saturating_sub(front[x]).max(1);
                    let ground = if distance < 5 { crate::swamp::Ground::Peat } else { crate::swamp::Ground::Shale };
                    color = renderer.swamp.sample(field, crate::world::Pt { x: p.x, y: (at[1] - recipe.anchor[1]) * 2. }, ground);
                    let (_, face, u) = crate::satellite::geology(recipe.seed, p.x);
                    let fault = if u < 0.045 {
                        0.52
                    } else if u < 0.1 {
                        0.77
                    } else {
                        1.
                    };
                    let stratum = (distance as f64 / depth as f64 * 4.).floor();
                    color = shade(color, face * fault * (0.97 - stratum * 0.075));
                    if distance == 5 {
                        color = shade(color, 0.69);
                    }
                }
            } else if surface[i] {
                // All authored variants share their border colour. Mirroring
                // breaks recognizable repetitions without creating tile seams.
                let gu = if seed & 16 == 0 { u } else { 15 - u };
                let gv = if seed & 32 == 0 { v } else { 15 - v };
                let ground_at = [at[0] - recipe.anchor[0], (at[1] - recipe.anchor[1]) / recipe.depth_scale];
                let detail = noise(recipe.seed ^ 0x6a18, ground_at[0] / 125., ground_at[1] / 125.);
                color = mix(material.base, ground[(seed % 8) as usize][(gu, gv)], 0.28 + detail * 0.48);
                // Broad secondary material formations, with an irregular pixel edge.
                let formation = noise(recipe.seed ^ 0x829a, ground_at[0] / 110., ground_at[1] / 110.);
                if formation > 0.70 {
                    color = mix(color, material.tile("transition/secondary_full.png")[(u, v)], 0.36);
                }
                color = shade(color, 0.96 + (noise(recipe.seed, ground_at[0] / 170., ground_at[1] / 170.) * 4.).floor() * 0.025);
                for &[cx, cy, r] in &recipe.clearings {
                    let d2 = (at[0] - cx).powi(2) + ((at[1] - cy) / recipe.depth_scale).powi(2);
                    if d2 < r * r {
                        color = mix(color, material.base, 0.6);
                        if d2 > (r - pixel * 1.5).powi(2) {
                            color = mix(color, material.rim, 0.28);
                        }
                        break;
                    }
                }
                let (xi, yi) = (x as i32, y as i32);
                let rim = !inside(xi - 2, yi) || !inside(xi + 2, yi) || !inside(xi, yi - 2) || !inside(xi, yi + 2);
                if rim {
                    let (sx, sy) = (xi / 16 * 16, yi / 16 * 16);
                    let corners = u8::from(inside(sx, sy))
                        | (u8::from(inside(sx + 16, sy)) << 1)
                        | (u8::from(inside(sx + 16, sy + 16)) << 2)
                        | (u8::from(inside(sx, sy + 16)) << 3);
                    let authored = edges[corners as usize][(u, v)];
                    color = if !inside(xi - 1, yi) || !inside(xi + 1, yi) || !inside(xi, yi - 1) || !inside(xi, yi + 1) {
                        material.edge
                    } else if authored[3] > 0 {
                        mix(material.rim, authored, 0.25)
                    } else {
                        material.rim
                    };
                }
            } else {
                let distance = y.saturating_sub(front[x]);
                let depth = face_bottom.saturating_sub(front[x]).max(1);
                let z = distance as f64 / depth as f64;
                let column = hash(recipe.seed ^ 0x782e, tx, 0);
                let tile = if distance < 4 {
                    material.tile("cliff/lip.png")
                } else if face_bottom.saturating_sub(y) < 3 {
                    material.tile("cliff/base.png")
                } else if column.is_multiple_of(7) && seed.is_multiple_of(3) {
                    material.tile("cliff/detail.png")
                } else if column.is_multiple_of(5) {
                    material.tile("cliff/crack.png")
                } else {
                    cliffs[(seed % 4) as usize]
                };
                let tv = if distance < 4 {
                    distance as u32
                } else if face_bottom.saturating_sub(y) < 3 {
                    15 - face_bottom.saturating_sub(y) as u32
                } else {
                    v
                };
                color = tile[(if column & 16 == 0 { u } else { 15 - u }, tv)];
                let stratum = ((z + noise(recipe.seed ^ 0x351, (at[0] - recipe.anchor[0]) / 90., 0.) * 0.16) * 6.).floor();
                let (_, face, u) = crate::satellite::geology(recipe.seed, at[0] - recipe.anchor[0]);
                // Broad unequal faces, a recessed fault and a narrow lit shoulder.
                // Their local coordinates stay fixed as the perimeter changes.
                let fault = if u < 0.035 {
                    0.66
                } else if u < 0.09 {
                    0.84
                } else if u > 0.94 {
                    1.06
                } else {
                    1.
                };
                color = shade(color, (1.05 - stratum * 0.067) * face * fault);
                // Pixel erosion and a dark seam under the soil lip.
                if distance == 4 {
                    color = shade(color, 0.76);
                }
                if face_bottom == y && seed.is_multiple_of(3) {
                    color = shade(color, 0.65);
                }
            }
            out.put_pixel(x as u32, y as u32, color);
        }
    }
    let mut painting = Painting { image: &mut out, surface: &surface, origin, pixel };
    // Decals never occupy workspace interiors or their label clearance. Sparse
    // contact details link landmarks to their material without covering sprites.
    for ty in 0..h / 16 {
        for tx in 0..w / 16 {
            if swamp.is_some() || identity.is_some() {
                continue;
            }
            let seed = hash(recipe.seed ^ 0x9379, tx as i32 + gx.div_euclid(16), ty as i32 + gy.div_euclid(16));
            if !seed.is_multiple_of(23) {
                continue;
            }
            let at = [origin[0] + tx as f64 * unit, origin[1] + ty as f64 * unit];
            if recipe
                .clearings
                .iter()
                .any(|[cx, cy, r]| (at[0] + unit / 2. - cx).hypot((at[1] + unit / 2. - cy) / recipe.depth_scale) < r + 45.)
            {
                continue;
            }
            painting.overlay(material.tile(&format!("decals/detail_{:02}.png", seed % 8)), at, 0.45);
        }
    }
    for contact in &recipe.contacts {
        painting.contact(contact, material);
    }
    let (out, streams) = if let Some(art) = underside {
        underside::Cliff { front: &front, bottom: &bottom, origin, pixel }.paint(out, art, recipe)
    } else {
        (out, vec![])
    };
    Raster::from_image(out, origin, pixel, streams)
}

pub(super) struct Painting<'a> {
    pub image: &'a mut RgbaImage,
    pub surface: &'a [bool],
    pub origin: [f64; 2],
    pub pixel: f64,
}
impl Painting<'_> {
    pub(super) fn overlay(&mut self, src: &RgbaImage, at: [f64; 2], opacity: f64) {
        let (x0, y0) = (((at[0] - self.origin[0]) / self.pixel).round() as i32, ((at[1] - self.origin[1]) / self.pixel).round() as i32);
        for (x, y, c) in src.enumerate_pixels() {
            let (x, y) = (x0 + x as i32, y0 + y as i32);
            if x < 0 || y < 0 || x >= self.image.width() as i32 || y >= self.image.height() as i32 {
                continue;
            }
            if self.surface[y as usize * self.image.width() as usize + x as usize] && c[3] > 0 {
                let dst = self.image.get_pixel_mut(x as u32, y as u32);
                *dst = mix(*dst, *c, opacity * c[3] as f64 / 255.);
            }
        }
    }
    pub(super) fn contact(&mut self, c: &Contact, material: &Material) {
        let [cx, cy] = [(c.at[0] - self.origin[0]) / self.pixel, (c.at[1] - self.origin[1]) / self.pixel];
        let [rx, ry] = [c.size[0] / self.pixel / 2., (c.size[1] / self.pixel / 2.).max(1.)];
        let spread = if c.patch { 1.25 } else { 1. };
        for y in ((cy - ry * 3.).floor() as i32).max(0)..=((cy + ry * 3.).ceil() as i32).min(self.image.height() as i32 - 1) {
            for x in ((cx - rx * spread).floor() as i32).max(0)..=((cx + rx * spread).ceil() as i32).min(self.image.width() as i32 - 1) {
                if !self.surface[y as usize * self.image.width() as usize + x as usize] {
                    continue;
                }
                let (dx, dy) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
                let dst = self.image.get_pixel_mut(x as u32, y as u32);
                if c.patch && (dx / (rx * 1.25)).powi(2) + (dy / (ry * 3.)).powi(2) < 1. {
                    *dst = mix(*dst, material.tile("transition/secondary_full.png")[(x as u32 % 16, y as u32 % 16)], 0.13);
                }
                if (dx / rx.max(1.)).powi(2) + (dy / ry).powi(2) < 1. {
                    *dst = shade(*dst, 1. - c.opacity.clamp(0., 0.8));
                }
            }
        }
    }
}
