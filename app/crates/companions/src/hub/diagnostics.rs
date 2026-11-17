//! What the Hub says about itself: the self-test's exit report and what keeps it drawing.
use super::{HubView, MOTION, epoch_ms, idle_illumination};
use companion_hub::hearth;
use companion_hub::mail::{self};

impl HubView {
    /// What keeps the Hub drawing now, by name, for the self-test and for finding out why an idle
    /// Hub uses the processor: `none`, or for example `companions,weather,background`. While the
    /// Hub is not watched or not shown it draws nothing whatever moves: `paused:` comes first.
    pub fn motion_debug(&self) -> String {
        let names: Vec<&str> = MOTION.iter().filter(|(_, moves)| moves(self)).map(|(name, _)| *name).collect();
        let names = if names.is_empty() { "none".into() } else { names.join(",") };
        if self.watched && self.visible { names } else { format!("paused:{names}") }
    }

    /// One line for the self-test: members, islands, walkers, frame time.
    pub fn debug_state(&self) -> String {
        let avg = if self.frame_times.is_empty() {
            0.0
        } else {
            self.frame_times.iter().map(|d| d.as_secs_f64()).sum::<f64>() / self.frame_times.len() as f64 * 1000.0
        };
        format!(
            "members={} islands={} walkers={} frames={} avg_frame_ms={avg:.2} zoom={:.2} mail_active={} mail_pending={} news={} world_preparations={}",
            self.members.len(),
            self.layout.as_ref().map_or(0, |l| l.projects.len()),
            self.walkers.len(),
            self.frame_times.len(),
            self.camera.zoom,
            self.mail.active.len(),
            self.mail.pending.len(),
            self.members.iter().filter(|m| m.news).count(),
            self.world_preparations,
        ) + " "
            + &format!(
                " weather_particles={} weather_impacts={} weather_veils={}",
                self.weather.drawn, self.weather.impacts, self.weather.veils
            )
            + &self.lighting.debug()
            + &self.satellites.ecology_debug()
            + &format!(
                " flow_births={} flow_live={} flow_peak={} flow_pending={} flow_arrivals={} flow_drawn={} flow_occluded={} flow_quads={} idle_illumination={} background_draws={} background_kib={} background_us={}",
                self.flow.model.births,
                self.flow.model.packets.len(),
                self.flow.model.peak,
                self.flow.model.pending(),
                self.flow.model.receptions,
                self.flow.drawn,
                self.flow.occluded,
                self.flow.quads,
                idle_illumination::enabled(&self.settings),
                self.atmosphere.count,
                self.atmosphere.bytes / 1024,
                self.atmosphere.update_us
            )
            + &self.ambient.debug()
            + &format!(
                " spires_drawn={} spire_successes={} spire_releases={} spire_flights={}",
                self.spires.drawn, self.spires.model.successes, self.spires.model.releases, self.spires.flights
            )
            + &format!(
                " scenery_renders={} hearth_renders={} combat_drawn={} combat_fx={} combat_victories={} combat_foes={} combat_hit_draws={} combat_rush_draws={} combat_block_draws={} combat_crowded={} hub_dragging={}",
                self.scenery_renders,
                self.hearth.renders,
                self.combat.drawn,
                self.combat.effects,
                self.combat.model.victories,
                self.combat.foes,
                self.combat.hit_draws,
                self.combat.rush_draws,
                self.combat.block_draws,
                self.combat.crowded,
                self.gestures.pressed().is_some()
            )
            + &format!(
                " hearth_layout={} reward_target={:?} hearth_busy={} hearth_stage={} hearth_redraws={} field_renders={} particles={} emitters={} sprites={} particle_us={:.0}",
                "sanctuary_v2",
                self.reward_target().map(|p| (p.x.round(), p.y.round())),
                self.hearth.activity_count(),
                hearth::stage(self.hearth.activity_count()),
                self.hearth.redraws,
                self.field_renders,
                self.particles.len(),
                self.particles.emitter_count(),
                self.sprites.borrow().len(),
                self.particle_us
            )
            + &format!(
                " hearth_ground_renders={} beacon_visual_stage={} sky_beam={:.2} sky_flares={} sky_swirl={}",
                self.hearth.ground_renders,
                self.hearth.stage(),
                self.hearth.beam.level(),
                self.hearth.beam.flared,
                self.hearth.swirl_drawn
            )
            + &format!(
                " terrain_generated={} terrain_cached={} terrain_kib={} pixel_cache_kib={} pixel_resamples={}",
                self.landscape.generated,
                self.landscape.ready.len(),
                self.landscape.ready.values().map(|c| c.raster.bytes()).sum::<usize>() / 1024,
                (self.images.bytes() + self.hearth.pixel_cache_bytes()) / 1024,
                self.images.resamples + self.hearth.pixel_resamples()
            )
            + &{
                let anchors = self.mail_anchors();
                let f = mail::frame(&self.mail, &|p| anchors.lookup(p), epoch_ms(), false);
                let mut sprites: Vec<(String, f64, f64)> = vec![];
                if let Some(l) = &self.layout {
                    for t in &l.projects {
                        for c in &t.camps {
                            for m in &c.members {
                                if let Some(w) = self.walkers.get(&m.key()) {
                                    let [_, by, _, bh] = w.bounds(&self.bounds);
                                    sprites.push((
                                        m.character.clone(),
                                        (t.x - t.r + c.x - c.r + w.x).round(),
                                        (t.y + (c.y - t.r - c.r) * self.satellites.projection.0
                                            + self.satellites.projection.actor_y(w.y, by + bh))
                                        .round(),
                                    ));
                                }
                            }
                        }
                    }
                }
                format!(
                    " letters={:?} glows={:?} anchors={:?} sprites={:?} camera=({:.0},{:.0}) moving={}",
                    f.letters.iter().map(|l| (l.id.clone(), l.x.round(), l.y.round(), l.p)).collect::<Vec<_>>(),
                    f.glows.iter().map(|g| (g.key.clone(), g.x.round(), g.y.round(), g.strength)).collect::<Vec<_>>(),
                    anchors.0.iter().map(|(k, (_, a))| (k.clone(), a.x.round(), a.y.round())).collect::<Vec<_>>(),
                    sprites,
                    self.camera.x,
                    self.camera.y,
                    self.motion_debug()
                )
            }
    }
}
