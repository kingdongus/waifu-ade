//! Biome-owned landforms, persistent feature fields and habitats. Projection,
//! support corridors, growth, actors and caches remain shared with satellites.
use crate::{
    terrain::{
        hash,
        raster::{mix, noise, shade},
    },
    world::Pt,
};
use image::{Rgba, RgbaImage};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path, sync::LazyLock};

pub const VERSION: u32 = 1;
pub fn version() -> u32 {
    VERSION
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Ashen,
    Dream,
    Abyssal,
    Clockwork,
    Flesh,
    Crypt,
    Volcano,
    Cyberpunk,
    Ruins,
    Desert,
    Crystal,
    Cave,
    Forest,
}
pub const ALL: &[Kind] = &[
    Kind::Ashen,
    Kind::Dream,
    Kind::Abyssal,
    Kind::Clockwork,
    Kind::Flesh,
    Kind::Crypt,
    Kind::Volcano,
    Kind::Cyberpunk,
    Kind::Ruins,
    Kind::Desert,
    Kind::Crystal,
    Kind::Forest,
    Kind::Cave,
];
impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Self::Cave => "cave",
            Self::Crystal => "crystal_cavern",
            Self::Desert => "desert",
            Self::Ruins => "ancient_ruins",
            Self::Cyberpunk => "cyberpunk_city",
            Self::Volcano => "volcano",
            Self::Crypt => "crypt",
            Self::Flesh => "flesh_garden",
            Self::Clockwork => "clockwork_garden",
            Self::Abyssal => "abyssal_seafloor",
            Self::Dream => "dreamscape",
            Self::Ashen => "ashen_cathedral",
            Self::Forest => "forest",
        }
    }
    pub fn of(id: &str) -> Option<Self> {
        ALL.iter().copied().find(|k| k.id() == id)
    }
    fn source(self) -> &'static str {
        match self {
            Self::Cave => include_str!("../../../assets/terrain/identities/cave/asset_manifest.json"),
            Self::Crystal => include_str!("../../../assets/terrain/identities/crystal_cavern/asset_manifest.json"),
            Self::Desert => include_str!("../../../assets/terrain/identities/desert/asset_manifest.json"),
            Self::Ruins => include_str!("../../../assets/terrain/identities/ancient_ruins/asset_manifest.json"),
            Self::Cyberpunk => include_str!("../../../assets/terrain/identities/cyberpunk_city/asset_manifest.json"),
            Self::Volcano => include_str!("../../../assets/terrain/identities/volcano/asset_manifest.json"),
            Self::Crypt => include_str!("../../../assets/terrain/identities/crypt/asset_manifest.json"),
            Self::Flesh => include_str!("../../../assets/terrain/identities/flesh_garden/asset_manifest.json"),
            Self::Clockwork => include_str!("../../../assets/terrain/identities/clockwork_garden/asset_manifest.json"),
            Self::Abyssal => include_str!("../../../assets/terrain/identities/abyssal_seafloor/asset_manifest.json"),
            Self::Dream => include_str!("../../../assets/terrain/identities/dreamscape/asset_manifest.json"),
            Self::Ashen => include_str!("../../../assets/terrain/identities/ashen_cathedral/asset_manifest.json"),
            Self::Forest => include_str!("../../../assets/terrain/identities/forest/asset_manifest.json"),
        }
    }
    fn contour(self) -> &'static [[f64; 2]] {
        match self {
            Self::Cave => &[
                [1.0, 0.05],
                [0.9, 0.5],
                [0.4, 0.48],
                [0.18, 0.23],
                [-0.12, 0.58],
                [-0.75, 0.46],
                [-1.0, 0.12],
                [-0.86, -0.45],
                [-0.3, -0.55],
                [-0.1, -0.27],
                [0.5, -0.48],
                [0.88, -0.25],
            ],
            Self::Crystal => &[
                [0.95, 0.08],
                [0.88, 0.37],
                [0.58, 0.4],
                [0.3, 0.17],
                [0.35, 0.68],
                [-0.08, 0.84],
                [-0.38, 0.55],
                [-0.72, 0.58],
                [-0.92, 0.1],
                [-0.63, -0.32],
                [-0.48, -0.7],
                [0.15, -0.83],
                [0.51, -0.57],
                [0.72, -0.55],
            ],
            Self::Desert => &[
                [1.0, 0.02],
                [0.94, 0.42],
                [0.48, 0.66],
                [0.1, 0.63],
                [-0.12, 0.3],
                [-0.42, 0.54],
                [-0.83, 0.3],
                [-1.0, -0.08],
                [-0.86, -0.39],
                [-0.35, -0.57],
                [0.2, -0.59],
                [0.76, -0.3],
            ],
            Self::Ruins => &[
                [0.9, 0.05],
                [0.9, 0.54],
                [0.22, 0.54],
                [0.22, 0.8],
                [-0.58, 0.8],
                [-0.58, 0.28],
                [-0.94, 0.28],
                [-0.94, -0.36],
                [-0.4, -0.36],
                [-0.4, -0.72],
                [0.6, -0.72],
                [0.6, -0.2],
            ],
            Self::Cyberpunk => &[
                [0.97, 0.05],
                [0.97, 0.35],
                [0.57, 0.35],
                [0.57, 0.16],
                [0.25, 0.16],
                [0.25, 0.75],
                [-0.34, 0.75],
                [-0.54, 0.52],
                [-0.88, 0.52],
                [-0.88, -0.21],
                [-0.68, -0.53],
                [-0.1, -0.53],
                [0.1, -0.76],
                [0.68, -0.76],
            ],
            Self::Volcano => &[
                [0.94, 0.1],
                [0.56, 0.32],
                [0.72, 0.64],
                [0.25, 0.83],
                [-0.12, 0.51],
                [-0.43, 0.78],
                [-0.76, 0.42],
                [-0.59, 0.14],
                [-0.98, -0.14],
                [-0.58, -0.7],
                [0.02, -0.62],
                [0.49, -0.84],
                [0.64, -0.42],
            ],
            Self::Crypt => &[
                [0.96, 0.05],
                [0.76, 0.4],
                [0.35, 0.39],
                [0.15, 0.55],
                [-0.1, 0.4],
                [-0.35, 0.57],
                [-0.83, 0.3],
                [-0.95, -0.12],
                [-0.61, -0.46],
                [-0.22, -0.32],
                [0.14, -0.62],
                [0.65, -0.42],
            ],
            Self::Flesh => &[
                [0.94, 0.02],
                [0.9, 0.31],
                [0.65, 0.59],
                [0.35, 0.54],
                [0.14, 0.76],
                [-0.16, 0.83],
                [-0.5, 0.67],
                [-0.62, 0.35],
                [-0.38, 0.13],
                [-0.82, -0.04],
                [-0.96, -0.3],
                [-0.7, -0.64],
                [-0.25, -0.69],
                [0.09, -0.48],
                [0.42, -0.77],
                [0.77, -0.51],
            ],
            Self::Clockwork => &[
                [0.95, 0.1],
                [0.82, 0.43],
                [0.53, 0.57],
                [0.13, 0.4],
                [-0.1, 0.77],
                [-0.45, 0.72],
                [-0.71, 0.48],
                [-0.87, 0.1],
                [-0.76, -0.31],
                [-0.53, -0.52],
                [-0.1, -0.49],
                [0.16, -0.26],
                [0.27, -0.66],
                [0.69, -0.63],
                [0.94, -0.33],
            ],
            Self::Abyssal => &[
                [0.98, 0.02],
                [0.89, 0.37],
                [0.55, 0.6],
                [0.25, 0.49],
                [0.03, 0.93],
                [-0.25, 0.77],
                [-0.4, 0.5],
                [-0.75, 0.48],
                [-0.96, 0.13],
                [-0.85, -0.3],
                [-0.49, -0.54],
                [-0.15, -0.37],
                [0.18, -0.63],
                [0.64, -0.53],
                [0.82, -0.3],
            ],
            Self::Dream => &[
                [0.2, 0.0],
                [0.46, 0.2],
                [0.86, 0.43],
                [0.7, 0.7],
                [0.25, 0.8],
                [-0.3, 0.68],
                [-0.7, 0.4],
                [-0.88, 0.05],
                [-0.7, -0.4],
                [-0.32, -0.68],
                [0.23, -0.84],
                [0.78, -0.74],
                [0.92, -0.44],
                [0.55, -0.3],
                [0.22, -0.1],
            ],
            Self::Ashen => &[
                [1.0, 0.03],
                [0.86, 0.34],
                [0.5, 0.34],
                [0.5, 0.51],
                [0.08, 0.5],
                [-0.17, 0.34],
                [-0.58, 0.52],
                [-0.93, 0.29],
                [-0.98, -0.16],
                [-0.72, -0.16],
                [-0.72, -0.43],
                [-0.19, -0.43],
                [0.1, -0.57],
                [0.61, -0.46],
                [0.7, -0.22],
                [1.0, -0.19],
            ],
            Self::Forest => &[
                [1., 0.08],
                [0.8, 0.45],
                [0.35, 0.4],
                [0.2, 0.88],
                [-0.13, 0.55],
                [-0.5, 0.75],
                [-0.43, 0.2],
                [-0.94, 0.32],
                [-0.73, -0.45],
                [-0.22, -0.65],
                [0.12, -0.8],
                [0.7, -0.52],
            ],
        }
    }
    pub fn depth(self) -> f64 {
        match self {
            Self::Cave => 102.,
            Self::Crystal => 108.,
            Self::Desert => 94.,
            Self::Ruins => 82.,
            Self::Cyberpunk => 76.,
            Self::Volcano => 118.,
            Self::Crypt => 78.,
            Self::Flesh => 90.,
            Self::Clockwork => 88.,
            Self::Abyssal => 99.,
            Self::Dream => 76.,
            Self::Ashen => 105.,
            Self::Forest => 86.,
        }
    }
    /// Fixed polar contour with a protected core. Every ray expands monotonically;
    /// the shared satellite adds connected support to all occupied worktrees.
    pub fn radius(self, seed: u32, angle: f64, extent: f64) -> f64 {
        let field = Field::new(self, seed);
        let a = angle - field.angle();
        let u = [a.cos(), a.sin()];
        let points = self.contour();
        let point = |i: usize| {
            let p = points[i % points.len()];
            let k = 0.94 + (hash(field.seed, i as i32, 0) % 121) as f64 / 1000.;
            [p[0] * extent * k, p[1] * extent * k]
        };
        let mut r: f64 = 72.;
        for i in 0..points.len() {
            let (p, q) = (point(i), point(i + 1));
            let e = [q[0] - p[0], q[1] - p[1]];
            let cross = |p: [f64; 2], q: [f64; 2]| p[0] * q[1] - p[1] * q[0];
            let d = cross(u, e);
            if d.abs() < 1e-9 {
                continue;
            }
            let t = cross(p, e) / d;
            let along = cross(p, u) / d;
            if t > 0. && (0. ..=1.).contains(&along) {
                r = r.max(t);
            }
        }
        r
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    pub kind: Kind,
    pub seed: u32,
}
impl Field {
    pub fn new(kind: Kind, seed: u32) -> Self {
        Self { kind, seed: seed ^ crate::js::hash_seed(kind.id()) }
    }
    fn angle(self) -> f64 {
        (self.seed % 101) as f64 / 300. - 0.1667
    }
    fn local(self, p: Pt) -> Pt {
        let a = self.angle();
        Pt { x: p.x * a.cos() + p.y * a.sin(), y: p.y * a.cos() - p.x * a.sin() }
    }
    fn root(p: Pt) -> f64 {
        // Unequal branches leave different points on the main root. They do
        // not radiate from the spire like roads around a circular plaza.
        let lines: &[&[[f64; 2]]] = &[
            &[[-640., -130.], [-340., -30.], [-150., 22.], [60., 2.], [260., 58.], [640., 160.]],
            &[[-150., 22.], [-220., 120.], [-260., 230.], [-370., 490.]],
            &[[260., 58.], [275., -120.], [360., -360.], [510., -640.]],
            &[[60., 2.], [80., 140.], [170., 350.], [220., 600.]],
        ];
        lines
            .iter()
            .flat_map(|line| line.windows(2))
            .map(|s| {
                let (a, b) = (s[0], s[1]);
                let (x, y) = (b[0] - a[0], b[1] - a[1]);
                let t = (((p.x - a[0]) * x + (p.y - a[1]) * y) / (x * x + y * y)).clamp(0., 1.);
                (p.x - a[0] - t * x).hypot(p.y - a[1] - t * y)
            })
            .fold(f64::INFINITY, f64::min)
    }
    /// Signed distance to fixed molten slots. The broad central spine and core
    /// remain cooled. The same field drives pixels, actors, encounters and fauna.
    pub fn molten_distance(self, p: Pt) -> f64 {
        self.molten_distance_local(self.local(p))
    }
    fn molten_distance_local(self, p: Pt) -> f64 {
        let segments: &[([f64; 2], [f64; 2], f64)] = &[
            ([-360., -165.], [-240., -100.], 15.),
            ([-240., -100.], [-155., -150.], 11.),
            ([135., 125.], [255., 190.], 18.),
            ([255., 190.], [390., 150.], 13.),
            ([170., -285.], [285., -160.], 12.),
        ];
        let d = segments
            .iter()
            .map(|(a, b, width)| {
                let (x, y) = (b[0] - a[0], b[1] - a[1]);
                let t = (((p.x - a[0]) * x + (p.y - a[1]) * y) / (x * x + y * y)).clamp(0., 1.);
                (p.x - a[0] - t * x).hypot(p.y - a[1] - t * y) - width
            })
            .fold(f64::INFINITY, f64::min);
        d.max(96. - p.x.hypot(p.y)).max(54. - p.y.abs())
    }
    pub fn material(self, p: Pt) -> usize {
        let p = self.local(p);
        let n = noise(self.seed ^ 0x1127, p.x / 125., p.y / 130.);
        match self.kind {
            Kind::Cave => {
                let fault = (p.y - p.x * 0.18 + 50.).abs().min((p.y + p.x * 0.38 - 130.).abs()).min((p.y - p.x * 0.15 + 210.).abs());
                let damp = ((p.x + 150.) / 125.).hypot((p.y - 95.) / 60.).min(((p.x - 170.) / 70.).hypot((p.y + 110.) / 45.));
                if damp + (n - 0.5) * 0.4 < 1. {
                    2
                } else if fault < 2. + noise(self.seed, p.x / 17., p.y / 17.) * 3. {
                    3
                } else if n > 0.49 {
                    1
                } else {
                    0
                }
            }
            Kind::Crystal => {
                let u = p.x * 0.82 + p.y * 0.57;
                let v = p.y * 0.86 - p.x * 0.5;
                let a = (u + 84.).rem_euclid(230.);
                let b = (v + 50.).rem_euclid(300.);
                let seam = a.min(230. - a).min(b.min(300. - b));
                if seam < 4. {
                    2
                } else if n > 0.7 {
                    3
                } else {
                    let cell = hash(self.seed, ((u + 84.) / 230.).floor() as i32, ((v + 50.) / 300.).floor() as i32);
                    if cell.is_multiple_of(3) { 1 } else { 0 }
                }
            }
            Kind::Desert => {
                let wind = p.y * 0.94 - p.x * 0.34;
                let lee = ((p.x - 105.) / 175.).hypot((wind - 72.) / 62.).min(((p.x + 180.) / 115.).hypot((wind + 130.) / 43.));
                if lee + (n - 0.5) * 0.4 < 1. {
                    1
                } else if noise(self.seed ^ 61, p.x / 115., p.y / 90.) > 0.65 {
                    2
                } else if (wind + 110. + n * 40.).rem_euclid(235.) < 32. {
                    3
                } else {
                    0
                }
            }
            Kind::Ruins => {
                let slab = ((p.x + 150.).abs() - 130.)
                    .max((p.y + 110.).abs() - 100.)
                    .min(((p.x - 130.).abs() - 150.).max((p.y - 30.).abs() - 120.))
                    .min(((p.x + 140.).abs() - 170.).max((p.y - 260.).abs() - 80.));
                let broken = noise(self.seed ^ 42, p.x / 57., p.y / 60.);
                if slab + (n - 0.5) * 26. < 0. && broken > 0.24 {
                    if (p.x + 25.).rem_euclid(72.) < 4. || (p.y + 10.).rem_euclid(81.) < 4. { 2 } else { 0 }
                } else if slab < 20. && broken < 0.4 {
                    3
                } else if n > 0.66 {
                    2
                } else {
                    1
                }
            }
            Kind::Cyberpunk => {
                let ax = [-230., 70., 410.];
                let ay = [-175., 85., 360.];
                let dx = ax.iter().map(|x| (p.x - x).abs()).fold(f64::INFINITY, f64::min);
                let dy = ay.iter().map(|y| (p.y - y).abs()).fold(f64::INFINITY, f64::min);
                let conduit = dx.min(dy);
                if conduit < 7. {
                    3
                } else if noise(self.seed ^ 71, p.x / 95., p.y / 115.) > 0.62 && conduit > 20. {
                    2
                } else if hash(self.seed, ax.iter().filter(|x| p.x > **x).count() as i32, ay.iter().filter(|y| p.y > **y).count() as i32)
                    .is_multiple_of(3)
                {
                    1
                } else {
                    0
                }
            }
            Kind::Volcano => {
                if self.molten_distance_local(p) < 0. {
                    3
                } else if noise(self.seed ^ 112, p.x / 115., p.y / 92.) > 0.61 {
                    1
                } else if n > 0.6 {
                    2
                } else {
                    0
                }
            }
            Kind::Crypt => {
                let v = p.y - p.x * 0.24;
                let band = (v + 115.).abs().min((v - 65.).abs()).min((v - 300.).abs());
                let hollow = ((p.x + 170.) / 95.).hypot((p.y - 135.) / 52.).min(((p.x - 210.) / 100.).hypot((p.y + 60.) / 64.));
                if hollow + (n - 0.5) * 0.3 < 1. {
                    3
                } else if band < 28. + n * 10. && noise(self.seed ^ 315, p.x / 62., p.y / 85.) > 0.32 {
                    if n > 0.63 { 2 } else { 1 }
                } else if n > 0.78 {
                    2
                } else {
                    0
                }
            }
            Kind::Flesh => {
                let spine = (p.y - (p.x / 115.).sin() * 52. + 35.).abs();
                let branch = if p.y > 20. {
                    (p.x + p.y * 0.55 + 150. + (p.y / 65.).sin() * 24.).abs().min((p.x - p.y * 0.7 - 120. + (p.y / 92.).sin() * 30.).abs())
                } else {
                    f64::INFINITY
                };
                let vein =
                    (p.y + p.x * 0.4 - 110. + (p.x / 57.).sin() * 23.).abs().min((p.y - p.x * 0.6 + 150. + (p.x / 91.).sin() * 29.).abs());
                if vein < 6. {
                    2
                } else if spine.min(branch) < 16. + n * 10. {
                    1
                } else if n > 0.59 {
                    3
                } else {
                    0
                }
            }
            Kind::Clockwork => {
                let a = (p.y + 45.).atan2(p.x + 125.);
                let b = (p.y - 75.).atan2(p.x - 140.);
                let d1 = ((p.x + 125.).hypot(p.y + 45.) - 155.).abs();
                let d2 = ((p.x - 140.).hypot(p.y - 75.) - 120.).abs();
                let sector = (d1 < 32. && (-2.5..1.1).contains(&a)) || (d2 < 34. && !(-2.0..-0.6).contains(&b));
                let bridge = (p.y - p.x * 0.13).abs() < 39.;
                if sector {
                    if n > 0.68 { 1 } else { 0 }
                } else if bridge {
                    2
                } else if n > 0.55 {
                    1
                } else {
                    3
                }
            }
            Kind::Abyssal => {
                let current = p.x + p.y * 0.22;
                let vent = ((p.x + 190.) / 70.).hypot((p.y + 90.) / 55.).min(((p.x - 235.) / 63.).hypot((p.y - 100.) / 50.));
                if vent < 1. + (n - 0.5) * 0.3 {
                    2
                } else if current.abs() < 55. + n * 55. {
                    0
                } else if noise(self.seed ^ 421, p.x / 110., p.y / 130.) > 0.49 {
                    1
                } else if n > 0.59 {
                    3
                } else {
                    0
                }
            }
            Kind::Dream => {
                let spine = p.y * p.y / 390. - 110.;
                let d = (p.x - spine).abs();
                let mirror = ((p.x + 200.) / 80.).hypot((p.y - 60.) / 60.).min(((p.x - 200.) / 90.).hypot((p.y + 190.) / 70.));
                if d < 52. {
                    0
                } else if mirror + (n - 0.5) * 0.3 < 1. {
                    2
                } else if (p.x - spine - 65.).abs() < 9. {
                    3
                } else {
                    1
                }
            }
            Kind::Ashen => {
                let rib = (p.y + 100.).abs().min((p.y - 135.).abs());
                let drift = noise(self.seed ^ 263, p.x / 155., (p.y - p.x * 0.22) / 95.);
                if p.y.abs() < 54. && n > 0.23 {
                    1
                } else if rib < 13. && noise(self.seed ^ 31, p.x / 70., p.y / 80.) > 0.42 {
                    2
                } else if drift > 0.53 {
                    0
                } else if n < 0.35 {
                    3
                } else {
                    1
                }
            }
            Kind::Forest => {
                let glade = ((p.x + 30.) / 115.).hypot((p.y - 14.) / 75.);
                if glade + (n - 0.5) * 0.4 < 1. || Self::root(p) < 8. + noise(self.seed, p.x / 30., p.y / 36.) * 7. {
                    2
                } else if p.x.hypot(p.y) > 160. && n > 0.76 {
                    3
                } else if noise(self.seed ^ 0x2418, p.x / 88., p.y / 96.) > 0.5 {
                    1
                } else {
                    0
                }
            }
        }
    }
    /// Existing art IDs and attachments remain authoritative. This only filters
    /// candidates according to the same persistent regions used by the ground.
    pub fn flora(self, file: &str, p: Pt) -> bool {
        let id = file.rsplit('/').next().and_then(|s| s.split('_').next()).and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
        let ground = self.material(p);
        let p = self.local(p);
        match self.kind {
            Kind::Cave => match id {
                2 | 4 | 17 => false,
                9..=11 => ground == 2,
                12 | 18 => ground == 1,
                19 => ground == 2 && noise(self.seed, p.x / 80., p.y / 80.) > 0.65,
                _ => ground == 0 || ground == 3,
            },
            Kind::Crystal => match id {
                4 => false,
                7 | 11 | 12 | 15 | 18..=20 => ground == 3 || (ground == 0 && noise(self.seed, p.x / 75., p.y / 75.) > 0.65),
                _ => {
                    let u = p.x * 0.82 + p.y * 0.57;
                    let v = p.y * 0.86 - p.x * 0.5;
                    let a = (u + 84.).rem_euclid(230.);
                    let b = (v + 50.).rem_euclid(300.);
                    p.x.hypot(p.y) > 115. && (a.min(230. - a) < 34. || b.min(300. - b) < 34.)
                }
            },
            Kind::Desert => match id {
                1 | 2 | 10 | 19 => ground == 1 && ((p.x - 135.) / 65.).hypot((p.y - 95.) / 48.) < 1.,
                4..=8 | 11 | 20 => ground == 1 || (ground == 0 && noise(self.seed, p.x / 60., p.y / 60.) > 0.62),
                _ => ground == 2 || ground == 3,
            },
            Kind::Ruins => match id {
                5 | 9..=11 | 14 | 19 => ground == 1 || ground == 2,
                _ => p.x.hypot(p.y) > 100. && (ground == 0 || ground == 3),
            },
            Kind::Cyberpunk => match id {
                1 | 3..=5 | 7 | 17 | 20 => ground == 2,
                14 => false,
                15 => ground == 3 && p.x.hypot(p.y) > 210.,
                _ => ground == 2 || ground == 3,
            },
            Kind::Volcano => {
                self.molten_distance_local(p) > 32.
                    && match id {
                        20 => false,
                        1 | 3..=8 | 10 | 11 | 18 | 19 => ground == 1,
                        _ => ground == 0 || ground == 2,
                    }
            }
            Kind::Crypt => match id {
                1 | 3 | 4 | 7 | 10 => p.x.hypot(p.y) > 175. && (ground == 0 || ground == 3),
                2 | 5 | 8 | 9 | 17 => ground == 0 || ground == 2 || ground == 3,
                _ => ground == 1 || ground == 2,
            },
            Kind::Flesh => match id {
                1 | 4 | 5 | 11 | 15 | 18 => ground == 1 && p.x.hypot(p.y) > 125.,
                8 | 19 => {
                    (p.y + p.x * 0.4 - 110. + (p.x / 57.).sin() * 23.).abs().min((p.y - p.x * 0.6 + 150. + (p.x / 91.).sin() * 29.).abs())
                        < 32.
                }
                _ => ground == 0 || ground == 3,
            },
            Kind::Clockwork => match id {
                5 => false,
                1 | 3 | 7 | 15 | 18 | 19 => p.x.hypot(p.y) > 125. && (ground == 1 || ground == 3),
                _ => ground == 1 || ground == 3,
            },
            Kind::Abyssal => match id {
                9 => ground == 2 && p.x.hypot(p.y) > 160.,
                1 | 4..=7 | 10 | 11 | 13 | 15 | 18 => ground == 1 || ground == 3,
                _ => ground == 0 || ground == 3,
            },
            Kind::Dream => match id {
                6 | 8 | 10 | 18 | 20 => false,
                1 | 15 => ground == 1 && p.x.hypot(p.y) > 125.,
                4 | 7 | 12 | 16 => ground == 2 || ground == 3,
                _ => ground == 1 || ground == 3,
            },
            Kind::Ashen => match id {
                1 | 4..=6 | 9 | 11 | 15 => p.y.abs() > 90. && (ground == 0 || ground == 3),
                8 | 10 | 17 | 18 => p.x.hypot(p.y) > 180. && ground == 1,
                _ => ground == 0 || ground == 3,
            },
            Kind::Forest => match id {
                1..=7 => p.x.hypot(p.y) > 155. && ground != 2,
                8..=13 | 15 => ground != 3 && Self::root(p) > 18.,
                14 => ground == 1,
                16..=20 => ground == 1 || ground == 3,
                _ => true,
            },
        }
    }
    pub fn cliff(self, p: Pt, depth: f64) -> (usize, f64) {
        match self.kind {
            Kind::Cave => {
                let seam = (depth * 3.6 + p.x / 560. + noise(self.seed, p.x / 70., depth * 4.) * 0.12).rem_euclid(1.);
                if seam < 0.12 {
                    (0, 0.61)
                } else if self.material(p) == 2 && depth < 0.45 {
                    (2, 0.78)
                } else {
                    (0, 0.87 - (depth * 5.).floor() * 0.05)
                }
            }
            Kind::Crystal => {
                let cell = (p.x / 65. + depth * 2.).floor() as i32;
                let f = hash(self.seed, cell, 0);
                (usize::from(f & 1 == 0), 0.72 + (f % 17) as f64 / 100. - depth * 0.13)
            }
            Kind::Desert => {
                let band = (depth * 4. + p.x / 650. + noise(self.seed, p.x / 90., depth * 3.) * 0.2).rem_euclid(1.);
                if band < 0.28 { (3, 0.88 - depth * 0.2) } else { (0, 0.91 - depth * 0.28) }
            }
            Kind::Ruins => {
                let row = (depth * 4.).floor();
                let joint = (p.x + row * 37.).rem_euclid(93.);
                if (depth * 4.).fract() < 0.1 || joint < 3. { (1, 0.72) } else { (0, 0.83 - depth * 0.25) }
            }
            Kind::Cyberpunk => {
                let plate = (depth * 3.).floor() as i32;
                let cell = (p.x / 105.).floor() as i32;
                if plate % 2 == 0 { (0, 0.83 - depth * 0.2) } else { (1, 0.9 + (hash(self.seed, cell, plate) % 10) as f64 / 100.) }
            }
            Kind::Volcano => {
                let col = (p.x / 43.).floor() as i32;
                let tint = (hash(self.seed, col, 0) % 18) as f64 / 100.;
                (0, 0.67 + tint - (depth * 3.).floor() * 0.04)
            }
            Kind::Crypt => {
                if depth < 0.34 {
                    (0, 0.94)
                } else {
                    let joint = (depth * 4.1 + p.x / 800.).rem_euclid(1.);
                    (1, if joint < 0.13 { 0.58 } else { 0.83 - depth * 0.2 })
                }
            }
            Kind::Flesh => {
                let rib = (p.x / 110. + (depth * 2.4).sin() * 0.12).rem_euclid(1.);
                if rib < 0.2 { (1, 0.78 - depth * 0.15) } else { (3, 0.9 - depth * 0.2) }
            }
            Kind::Clockwork => {
                let rib = (p.x / 55.).rem_euclid(1.);
                if depth < 0.17 { (0, 0.86) } else { (2, if rib < 0.14 { 0.7 } else { 0.94 - depth * 0.17 }) }
            }
            Kind::Abyssal => {
                let buttress = noise(self.seed ^ 17, p.x / 120., depth * 1.7);
                if depth < 0.2 {
                    (0, 0.92)
                } else if buttress > 0.52 {
                    (1, 0.72 - depth * 0.13)
                } else {
                    (2, 0.95 - depth * 0.17)
                }
            }
            Kind::Dream => {
                let layer = (depth * 4. + noise(self.seed ^ 37, p.x / 150., 0.) * 0.8).floor() as usize;
                ([0, 3, 0, 2, 0][layer.min(4)], 0.92 - depth * 0.25)
            }
            Kind::Ashen => {
                let buttress = (p.x / 78.).rem_euclid(1.);
                if depth < 0.1 { (0, 0.88) } else { (1, if buttress < 0.18 { 0.64 } else { 0.93 - depth * 0.17 }) }
            }
            Kind::Forest => {
                let root = Self::root(self.local(p));
                if depth < 0.22 {
                    (0, 0.88)
                } else if root < 12. {
                    (2, 0.75)
                } else {
                    (3, 0.82 - (depth * 5.).floor() * 0.045)
                }
            }
        }
    }
    pub fn edges(self, outline: &[[f64; 2]], r: f64) -> Vec<Edge> {
        let mut out = vec![];
        for cell in -(r / 112.).ceil() as i32..=(r / 112.).ceil() as i32 {
            let seed = hash(self.seed ^ 0x6b12, cell, 0);
            if !seed.is_multiple_of(3) {
                continue;
            }
            let x = cell as f64 * 112. + (seed % 19) as f64 - 9.;
            let Some(y) = crate::satellite::front_at(outline, x + r) else {
                continue;
            };
            if ![-30., 30.].iter().all(|dx| crate::satellite::front_at(outline, x + r + dx).is_some_and(|v| (v - y).abs() < 20.)) {
                continue;
            }
            let at = Pt { x, y: y - r };
            let index = match self.kind {
                Kind::Cave => [0, 3, 1, 2][self.material(at)],
                Kind::Crystal => [1, 0, 2, 3][self.material(at)],
                Kind::Desert => [0, 1, 2, 3][self.material(at)],
                Kind::Ruins => [3, 2, 1, 0][self.material(at)],
                Kind::Cyberpunk => [0, 1, 3, 2][self.material(at)],
                Kind::Volcano => [0, 1, 2, 3][self.material(at)],
                Kind::Crypt => [0, 1, 2, 3][self.material(at)],
                Kind::Flesh => [1, 0, 2, 3][self.material(at)],
                Kind::Clockwork => [0, 2, 1, 3][self.material(at)],
                Kind::Abyssal => [2, 0, 1, 3][self.material(at)],
                Kind::Dream => [0, 1, 2, 3][self.material(at)],
                Kind::Ashen => [0, 1, 2, 3][self.material(at)],
                Kind::Forest => {
                    if Self::root(self.local(at)) < 36. {
                        0
                    } else {
                        [3, 1, 3, 2][self.material(at)]
                    }
                }
            };
            out.push(Edge { at, scale: 0.65, asset: &MANIFESTS[&self.kind].assets[index + 4] });
        }
        out
    }
}

#[derive(Deserialize)]
pub struct Asset {
    pub path: String,
    pub anchor: [f64; 2],
    pub kind: String,
}
#[derive(Deserialize)]
struct Manifest {
    assets: Vec<Asset>,
}
static MANIFESTS: LazyLock<BTreeMap<Kind, Manifest>> =
    LazyLock::new(|| ALL.iter().map(|&k| (k, serde_json::from_str(k.source()).expect("bundled identity manifest"))).collect());
pub struct Edge {
    pub at: Pt,
    pub scale: f64,
    pub asset: &'static Asset,
}

pub struct Art {
    patches: Vec<RgbaImage>,
    averages: Vec<Rgba<u8>>,
}
impl Art {
    pub fn load(root: &Path, kind: Kind) -> Result<Self, String> {
        let mut patches = vec![];
        let mut averages = vec![];
        for asset in &MANIFESTS[&kind].assets[..4] {
            if asset.kind != "ground_material_patch" {
                return Err("Expected ground patch".into());
            }
            let image = image::open(root.join(&asset.path)).map_err(|e| e.to_string())?.into_rgba8();
            if image.dimensions() != (128, 128) || image.pixels().any(|p| p[3] != 255) {
                return Err("Invalid terrain patch".into());
            }
            let mut sum = [0u64; 3];
            for p in image.pixels() {
                for i in 0..3 {
                    sum[i] += p[i] as u64;
                }
            }
            averages.push(Rgba([(sum[0] / 16384) as u8, (sum[1] / 16384) as u8, (sum[2] / 16384) as u8, 255]));
            patches.push(image);
        }
        Ok(Self { patches, averages })
    }
    /// Feather overlapping finite patches in a fixed domain. No patch wrapping,
    /// animated noise, rotated pixels or workload-scaled grain.
    pub fn sample(&self, field: Field, at: Pt, index: usize) -> Rgba<u8> {
        let (cx, cy) = ((at.x / 96.).floor() as i32, (at.y / 96.).floor() as i32);
        let mut rgb = [0.; 3];
        let mut total = 0.;
        for y in cy - 1..=cy {
            for x in cx - 1..=cx {
                let (u, v) = ((at.x - x as f64 * 96.) / 192., (at.y - y as f64 * 96.) / 192.);
                let w = (1. - (u * 2. - 1.).abs()).max(0.) * (1. - (v * 2. - 1.).abs()).max(0.);
                if w == 0. {
                    continue;
                }
                let s = hash(field.seed ^ 0x19fc, x, y);
                let (px, py) = ((u * 127.) as u32, (v * 127.) as u32);
                let c = self.patches[index][(if s & 1 == 0 { px } else { 127 - px }, py)];
                for i in 0..3 {
                    rgb[i] += c[i] as f64 * w;
                }
                total += w;
            }
        }
        let c = Rgba([(rgb[0] / total) as u8, (rgb[1] / total) as u8, (rgb[2] / total) as u8, 255]);
        mix(self.averages[index], c, 0.82)
    }
    pub fn surface(&self, field: Field, p: Pt) -> Rgba<u8> {
        self.sample(field, p, field.material(p))
    }
    pub fn face(&self, field: Field, p: Pt, depth: f64) -> Rgba<u8> {
        let (index, tone) = field.cliff(p, depth);
        let (_, face, u) = crate::satellite::geology(field.seed, p.x);
        let fault = if u < 0.03 {
            0.55
        } else if u < 0.08 {
            0.8
        } else {
            1.
        };
        shade(self.sample(field, p, index), tone * face * fault)
    }
}
