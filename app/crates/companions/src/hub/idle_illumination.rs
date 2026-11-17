//! Owner-local idle light materials; the shared lightmap retains all existing light sources.
use crate::hub::{HubView, lighting};
use companion_hub::hearth;
use companion_hub::idle_illumination::{self as idle, Material, Pool};
pub(super) fn enabled(settings: &companion_state::settings::AppSettings) -> bool {
    settings.idle_illumination && settings.lighting.enabled && !settings.lighting.ambient_only
}
pub(super) fn modes() -> (bool, bool) {
    let pass = lighting::debug_pass();
    (!matches!(pass.as_str(), "emission" | "ambient" | "base"), !matches!(pass.as_str(), "spill" | "ambient" | "base"))
}
pub(super) fn material(repo: &std::path::Path, biome: &str, source: &idle::Source) -> Material {
    let (spill, emission) = modes();
    let mut m = Material::source(biome, source, spill, emission);
    if let Some(path) = &mut m.mask {
        *path = repo.join("app/assets/idle_illumination").join(&*path).to_string_lossy().into_owned();
    }
    m
}
#[derive(Clone)]
pub(super) struct Accent {
    pub zone: String,
    pub material: Material,
    pub pool: Pool,
}
impl HubView {
    pub(super) fn idle_accents(&self, project: &str) -> Vec<Accent> {
        if !enabled(&self.settings) {
            return vec![];
        }
        let Some((_, plan)) = self.plans.get(project) else { return vec![] };
        let Some(profile) = idle::catalogue().get(&plan.habitat) else { return vec![] };
        let Some(terrain) = self.landscape.ready.get(project) else { return vec![] };
        let mut plants = self.satellites.plants(project);
        plants.sort_by(|a, b| a.0.zone.cmp(&b.0.zone));
        let mut out = vec![];
        for source in profile.sources.iter().skip(1) {
            let key = (project.to_owned(), source.id.clone());
            if !lighting::emitter_enabled(&format!("idle:{project}:{}", source.id)) {
                continue;
            }
            let preferred = self.idle_choices.borrow().get(&key).cloned();
            plants.sort_by(|a, b| {
                (preferred.as_deref() != Some(a.0.zone.as_str()))
                    .cmp(&(preferred.as_deref() != Some(b.0.zone.as_str())))
                    .then(a.0.zone.cmp(&b.0.zone))
            });
            for (d, r, alpha) in &plants {
                let original = d.ecosystem_origin.as_deref().unwrap_or(&d.asset);
                if !original.ends_with(&source.bind_existing_asset) || d.mirrored {
                    continue;
                }
                let replacement =
                    d.ecosystem_origin.as_ref().and_then(|_| companion_hub::ecosystem::catalogue().biomes.get(&plan.habitat)).and_then(
                        |p| {
                            companion_hub::ecosystem::readability()
                                .biomes
                                .get(&plan.habitat)
                                .into_iter()
                                .flat_map(|p| &p.sources)
                                .chain(p.sources.iter())
                                .find(|s| s.id == source.id && s.albedo == d.asset)
                        },
                    );
                let mixture = self.satellites.mixture(project, &d.zone);
                if mixture.is_some() && replacement.is_none() {
                    continue;
                }
                let visible = mixture.map_or(1., |(f, w)| f32::from(w[f.frames.len()]) / 32.);
                if visible <= 0. {
                    continue;
                }
                let source = replacement.unwrap_or(source);
                let foot = [d.placed.foot_x - r, d.placed.foot_y - r];
                if ![[-14., 0.], [14., 0.], [0., -14.], [0., 14.]].iter().all(|q| {
                    companion_hub::satellite::contains_polygon(
                        &terrain.support,
                        [terrain.anchor[0] + foot[0] + q[0], terrain.anchor[1] + (foot[1] + q[1]) * self.satellites.projection.0],
                    )
                }) {
                    continue;
                }
                let mut m = material(&self.repo, &plan.habitat, source);
                if replacement.is_some() {
                    if m.mask.is_some() {
                        m.mask = Some(
                            self.repo
                                .join("app/assets/ecosystem")
                                .join(&plan.habitat)
                                .join(&source.emission_mask)
                                .to_string_lossy()
                                .into_owned(),
                        );
                    }
                    if let Some((family, _)) = mixture {
                        let offset = [source.anchor[0] - family.anchor[0], source.anchor[1] - family.anchor[1]];
                        m.pools = m
                            .pools
                            .iter()
                            .map(|pool| {
                                let mut p = pool.shifted(offset, 1.);
                                p.energy = p.energy.map(|v| (f32::from(v) * visible).round() as u16);
                                p
                            })
                            .collect();
                    }
                }
                let pool = Pool::new(
                    [terrain.anchor[0] + foot[0], terrain.anchor[1] + foot[1] * self.satellites.projection.0],
                    [source.radius_ground_units, source.radius_ground_units * self.satellites.projection.0],
                    &source.tint,
                    source.surface_gain * *alpha * visible,
                    true,
                );
                self.idle_choices.borrow_mut().insert(key.clone(), d.zone.clone());
                out.push(Accent { zone: d.zone.clone(), material: m, pool });
                break;
            }
        }
        out
    }
    pub(super) fn idle_ground_pools(&self, project: &str, accents: &[Accent]) -> Vec<Pool> {
        if !enabled(&self.settings) || !modes().0 {
            return vec![];
        }
        let Some((_, plan)) = self.plans.get(project) else { return vec![] };
        let Some(profile) = idle::catalogue().get(&plan.habitat) else { return vec![] };
        let Some(terrain) = self.landscape.ready.get(project) else { return vec![] };
        let s = &profile.sources[0];
        let pillar = companion_hub::pillars::catalogue().get(&plan.habitat);
        let radius = pillar.map_or(s.radius_ground_units, |a| a.profile.lighting.ground_radii_px[0]);
        let tint = pillar.map_or(s.tint.as_str(), |a| a.profile.lighting.tint.as_str());
        let gain = pillar.map_or(s.surface_gain, |a| {
            self.spires.pillars.get(project).map_or(a.profile.lighting.idle_ground_gain, |p| p.ground_gain(&a.profile))
        });
        // Quantized, owner-local light is clipped by the existing terrain surface raster.
        let gain = (gain * 64.).round() / 64.;
        let mut pools = if lighting::emitter_enabled(&format!("spire:{project}")) {
            vec![Pool::new(terrain.anchor, [radius, radius * self.satellites.projection.0], tint, gain, true)]
        } else {
            vec![]
        };
        pools.extend(accents.iter().map(|a| a.pool.clone()));
        pools
    }
}
/// Fixed semantic anchors in the sanctuary's authored layout coordinates. Outside stair/marker routes.
pub(super) const DEVICES: [(&str, [f64; 2], f32, f32, f64); 2] =
    [("cracked_teal_lantern", [755., 505.], 0.18, 0.20, 18.), ("resonance_bowl", [470., 620.], 0.16, 0.16, 16.)];
pub(super) fn hearth_material(repo: &std::path::Path, path: &str, at: [f64; 2], anchor: [f64; 2], scale: f64) -> Material {
    let (spill, emission) = modes();
    let mut m = Material::default();
    let root = repo.join("app/assets/idle_illumination/hearth/assets");
    let window = if path.ends_with("archive_of_echoes.png") {
        Some(("archive_windows_emission.png", 0.22, vec![([70., 115.], 0.14, 16.), ([121., 115.], 0.14, 16.)]))
    } else if path.ends_with("refectory_of_returning_workers.png") {
        Some(("refectory_window_emission.png", 0.2, vec![([184., 82.], 0.18, 18.)]))
    } else {
        None
    };
    let source_id = if path.ends_with("archive_of_echoes.png") { "sanctuary:archive" } else { "sanctuary:tavern" };
    if let Some((mask, gain, apertures)) = window
        && lighting::emitter_enabled(source_id)
    {
        if emission {
            m.mask = Some(root.join(mask).to_string_lossy().into_owned());
            m.emission = idle::energy("#E3D7A3", gain);
        }
        if spill {
            m.pools = apertures.into_iter().map(|(p, g, r)| Pool::new(p, [r / scale, r / scale * 0.6], "#E3D7A3", g, true)).collect();
        }
    }
    // Ground light is baked only into the foundation, never a neighboring island or back-facing roof.
    if ["sanctuary_island_foundation.png", "fractured_processional_paving.png", "worn_processional_stair.png"]
        .iter()
        .any(|p| path.ends_with(p))
        && spill
    {
        let beacon = hearth::sanctuary::world([650., 565.]);
        let mut sources = if lighting::emitter_enabled("beacon") { vec![(beacon, 0.55, 36.)] } else { vec![] };
        sources.extend(
            DEVICES
                .iter()
                .filter(|(id, _, _, _, _)| lighting::emitter_enabled(&format!("idle:{id}")))
                .map(|(_, p, _, g, r)| (hearth::sanctuary::world(*p), *g, *r)),
        );
        m.pools = sources
            .into_iter()
            .map(|(p, g, r)| {
                Pool::new(
                    [(p[0] - at[0]) / scale + anchor[0], (p[1] - at[1]) / scale + anchor[1]],
                    [r / scale, r / scale * 0.5],
                    "#70B7AD",
                    g,
                    true,
                )
            })
            .collect();
    }
    for (id, _, gain, _, _) in DEVICES {
        if path.ends_with(&format!("{id}.png")) && emission && lighting::emitter_enabled(&format!("idle:{id}")) {
            m.mask = Some(root.join(format!("{id}_emission.png")).to_string_lossy().into_owned());
            m.emission = idle::energy("#70B7AD", gain);
        }
    }
    m
}
