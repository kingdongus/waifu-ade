//! The fixed V2 foundation and a small, independently retained layered Beacon.
//! No terrain regeneration, whole-settlement redraw, or per-frame asset decoding.
use crate::hub::settlement::patch;
use crate::hub::{HubView, epoch_ms, idle_illumination, lighting, poly, rgba};
use companion_hub::hearth::{RADIUS, Target, growth, sanctuary, skybeam};
use companion_hub::world::Pt;
use gpui::prelude::*;
use gpui::{AnyElement, Bounds, Pixels, Window, canvas, div};

impl HubView {
    pub(super) fn sanctuary_ground(&mut self, window: &mut Window) -> AnyElement {
        if !self.hearth_visible() {
            return div().into_any_element();
        }
        self.hearth.ground_images.begin(window);
        let s = self.camera.zoom;
        let origin = Pt { x: -RADIUS * s - self.camera.x, y: -RADIUS * s - self.camera.y };
        let root = self.repo.join("app/assets/hearth");
        let mut quads = vec![];
        for d in &self.hearth.composition.ground_decals {
            let sprite = &self.hearth.art.0[&d.asset];
            let at = Pt { x: (RADIUS + d.at[0]) * s, y: (RADIUS + d.at[1]) * s };
            let material = if idle_illumination::enabled(&self.settings) {
                idle_illumination::hearth_material(&self.repo, &sprite.path, d.at, sprite.anchor, d.scale)
            } else {
                Default::default()
            };
            quads.extend(self.hearth.ground_images.idle_quad(
                &root.join(&sprite.path),
                material,
                Pt { x: at.x - sprite.anchor[0] * d.scale * s, y: at.y - sprite.anchor[1] * d.scale * s },
                sprite.size[0] as f64 * d.scale * s,
                origin,
                window,
            ));
        }
        for b in self.hearth.composition.buildings.iter().filter(|b| b.target != Target::Rootmind) {
            let sprite = self.hearth.art.building(&self.hearth.composition, b, 0).0;
            let width = ((sprite.opaque_bounds[2] - sprite.opaque_bounds[0]) as f64 * b.scale * 0.6).clamp(14., 100.) * s;
            quads.push(
                self.hearth
                    .ground_images
                    .shadow_quad(
                        Pt { x: (RADIUS + b.at[0]) * s - width / 2., y: (RADIUS + b.at[1]) * s - width / 8. },
                        width,
                        origin,
                        window,
                    )
                    .faded(0.3),
            );
        }
        crate::hub::pixels::batch(quads)
    }

    /// How far Ubermode has taken hold, 0 to 1: what the beam's colour and the colour of its light go by.
    pub(in crate::hub) fn uber_gain(&self) -> f64 {
        self.uber_fx.state.gain(self.settings.reduced_motion)
    }

    /// Where and how brightly the Beacon stands now: what its drawing and `beacon_look` both start from.
    fn beacon_pose(&self, now: u64) -> BeaconPose {
        let frame = self.hearth.growth.frame(now, &self.hearth.growth_art.growth);
        let art = &self.hearth.growth_art;
        let b = self.hearth.composition.buildings.iter().find(|b| b.target == Target::Beacon).unwrap();
        let scale = b.scale * self.camera.zoom;
        let ground = Pt { x: (RADIUS + b.at[0]) * self.camera.zoom, y: (RADIUS + b.at[1]) * self.camera.zoom };
        let pulse = self.hearth.energy.frame(now, false).1;
        BeaconPose {
            frame,
            scale,
            top: Pt { x: ground.x - art.ground_anchor_px[0] * scale, y: ground.y - art.ground_anchor_px[1] * scale },
            origin: Pt { x: -RADIUS * self.camera.zoom - self.camera.x, y: -RADIUS * self.camera.zoom - self.camera.y },
            emission: (0.35 + frame.intensity * 0.30 + pulse * 0.5) as f32,
            lit: lighting::emission_enabled(&self.settings.lighting, "beacon"),
            hovered: self.hearth.pointer.hovered() == Some(Target::Beacon),
        }
    }

    /// Everything `sanctuary_beacon` draws from, with positions as the pixel renderer will snap them.
    /// The floating shards bob slowly: most frames leave every one of them on the same device pixel,
    /// and the Beacon's retained drawing is replayed rather than built again.
    fn beacon_look(&self) -> Vec<u64> {
        if !self.hearth_visible() {
            return vec![0];
        }
        let pose = self.beacon_pose(epoch_ms() as u64);
        let d = self.hearth.display_scale_seen as f64;
        let mut look = vec![
            1,
            d.to_bits(),
            pose.scale.to_bits(),
            pose.top.x.to_bits(),
            pose.top.y.to_bits(),
            pose.origin.x.to_bits(),
            pose.origin.y.to_bits(),
            u64::from(pose.hovered),
            u64::from(crate::hub::pixels::zooming()),
            u64::from(pose.lit),
            u64::from(self.settings.idle_illumination),
            pose.frame.from as u64,
            pose.frame.to as u64,
            u64::from(pose.frame.step),
            u64::from(pose.emission.to_bits()),
            u64::from(self.flow_envelope().to_bits()),
        ];
        let art = &self.hearth.growth_art;
        for piece in art.pieces(pose.frame, self.started.elapsed().as_secs_f64(), self.settings.reduced_motion) {
            if piece.alpha <= 0.001 {
                look.push(0);
                continue;
            }
            // As `PixelImages::sprite` snaps and sizes a piece.
            let (at, width) = pose.place(&piece);
            look.extend([
                std::ptr::from_ref(piece.art) as u64,
                u64::from(piece.alpha.to_bits()),
                (((at.x + pose.origin.x) * d).round() as i64) as u64,
                (((at.y + pose.origin.y) * d).round() as i64) as u64,
                width.to_bits(),
            ]);
        }
        look
    }

    /// Draw the Beacon again if it would look different now, and say so. Before a frame (the Hub's
    /// tick) the new drawing lands in that frame; from within a drawing it lands in the next, as it
    /// always has.
    pub(in crate::hub) fn sync_beacon(&mut self, cx: &mut Context<Self>) -> bool {
        let look = self.beacon_look();
        let changed = look != self.hearth.beacon_look;
        if changed {
            self.hearth.beacon_look = look;
            self.hearth.beacon_view.update(cx, |_, cx| cx.notify());
        }
        changed
    }

    pub(super) fn sanctuary_beacon(&mut self, window: &mut Window) -> AnyElement {
        self.hearth.pointer.beacon_drawn(false);
        if !self.hearth_visible() {
            return div().into_any_element();
        }
        self.hearth.beacon_images.begin(window);
        let pose = self.beacon_pose(epoch_ms() as u64);
        let (frame, top, origin, s, emission) = (pose.frame, pose.top, pose.origin, pose.scale, pose.emission);
        let receive = self.flow_envelope();
        let art = &self.hearth.growth_art;
        let root = self.repo.join("app/assets/hearth");
        let a = &art.stages[frame.from];
        let next = &art.stages[frame.to];
        let pieces = art.pieces(frame, self.started.elapsed().as_secs_f64(), self.settings.reduced_motion);
        let images = &mut self.hearth.beacon_images;
        let mut layer = div().relative().size_full();
        if pose.hovered {
            self.hearth.pointer.beacon_drawn(true);
            // All halos sit beneath the assembled art, so the foundation and
            // body hide each other's internal edges. Floating shards retain
            // their animated positions, fades and uniform scale on hover.
            layer = layer
                .child(images.outline(&root.join(growth::path(&art.shared_foundation.path)), None, top, 128. * s, origin, window))
                .child(images.outline(
                    &root.join(growth::path(&a.body.path)),
                    Some((&root.join(growth::path(&next.body.path)), frame.step)),
                    top,
                    128. * s,
                    origin,
                    window,
                ));
            for piece in &pieces {
                if piece.alpha <= 0.001 {
                    continue;
                }
                let (at, width) = pose.place(piece);
                layer = layer.child(div().absolute().size_0().opacity(piece.alpha).child(images.outline(
                    &root.join(growth::path(&piece.art.path)),
                    None,
                    at,
                    width,
                    origin,
                    window,
                )));
            }
        }
        let mut floor = if idle_illumination::enabled(&self.settings) && idle_illumination::modes().0 && lighting::emitter_enabled("beacon")
        {
            companion_hub::idle_illumination::Material {
                pools: vec![companion_hub::idle_illumination::Pool::new(
                    art.ground_anchor_px,
                    [36. / (s / self.camera.zoom), 18. / (s / self.camera.zoom)],
                    "#70B7AD",
                    0.55,
                    true,
                )],
                ..Default::default()
            }
        } else {
            Default::default()
        };
        if receive > 0. && pose.lit && idle_illumination::modes().0 {
            floor.pools.push(companion_hub::idle_illumination::Pool::new(
                art.ground_anchor_px,
                [18. / (s / self.camera.zoom), 9. / (s / self.camera.zoom)],
                "#70B7AD",
                0.08 * receive,
                true,
            ));
        }
        let idle = idle_illumination::enabled(&self.settings);
        let receiving_a = self.repo.join(format!("app/assets/resonance_flow/hearth_{:02}_{}_emission.png", frame.from, a.name));
        let receiving_b = self.repo.join(format!("app/assets/resonance_flow/hearth_{:02}_{}_emission.png", frame.to, next.name));
        layer = layer
            .child(images.idle(&root.join(growth::path(&art.shared_foundation.path)), floor, top, 128. * s, origin, window))
            .child(if (idle || receive > 0.) && pose.lit && idle_illumination::modes().1 {
                images.idle_mixed(
                    &root.join(growth::path(&a.body.path)),
                    &root.join(growth::path(&next.body.path)),
                    &root.join(growth::path(&a.body_emission_mask)),
                    &root.join(growth::path(&next.body_emission_mask)),
                    frame.step,
                    if idle { 0.35 } else { 0. },
                    (receive > 0.).then_some((receiving_a.as_path(), receiving_b.as_path(), receive * 0.12)),
                    top,
                    128. * s,
                    origin,
                    window,
                )
            } else {
                images.mixed(
                    &root.join(growth::path(&a.body.path)),
                    &root.join(growth::path(&next.body.path)),
                    frame.step,
                    None,
                    top,
                    128. * s,
                    origin,
                    window,
                )
            });
        if pose.lit {
            layer = layer.child(div().absolute().size_0().opacity(emission).child(images.mixed(
                &root.join(growth::path(&a.body_emission_mask)),
                &root.join(growth::path(&next.body_emission_mask)),
                frame.step,
                Some(0xe3d7a3),
                top,
                128. * s,
                origin,
                window,
            )));
        }
        for piece in pieces {
            if piece.alpha <= 0.001 {
                continue;
            }
            let (at, width) = pose.place(&piece);
            let base = root.join(growth::path(&piece.art.path));
            layer = layer.child(div().absolute().size_0().opacity(piece.alpha).child(images.file(&base, at, width, origin, window)));
            if pose.lit {
                layer = layer.child(div().absolute().size_0().opacity(piece.alpha * emission * 0.6).child(images.emission(
                    &base,
                    &root.join(growth::path(&piece.art.emission_mask)),
                    0x70b7ad,
                    at,
                    width,
                    origin,
                    window,
                )));
            }
        }
        layer.into_any_element()
    }

    pub(in crate::hub) fn sanctuary_effects(&mut self) -> AnyElement {
        let cam = self.camera;
        let viewport = self.viewport;
        let now = epoch_ms() as u64;
        let reduced = self.settings.reduced_motion;
        let shaft = self.hearth.shaft(now);
        let wisps = self.hearth.energy.wisps(shaft, now, cam, viewport, reduced);
        let seconds = self.started.elapsed().as_secs_f64();
        let visible = self.hearth_visible();
        // Red while anyone is in Ubermode, as its own effects are: the beam, and the wisps and sparks that feed it.
        let tint = skybeam::tint(self.uber_gain());
        // Motes swirling up around the Beacon, as many as the work being done; none under reduced motion.
        let core = cam.world_point(shaft.foot);
        // Zoomed far out they would pile up on the Beacon: fainter there, and without trails.
        let (faint, trails) = ((cam.zoom / 0.5).clamp(0.25, 1.) as f32, cam.zoom >= 0.5);
        let swirl: Vec<(f64, f64, [f64; 2], f64, f32, bool)> = if reduced {
            vec![]
        } else {
            self.hearth
                .beam
                .swirl()
                .into_iter()
                .map(|m| {
                    let at = |dx: f64, dy: f64| [core.x + dx * cam.zoom, core.y + dy * cam.zoom];
                    let [x, y] = at(m.dx, m.dy);
                    (x, y, at(m.trail[0], m.trail[1]), (m.size * cam.zoom).max(1.), m.alpha * faint, m.hot)
                })
                // Only what is in view and can be seen.
                .filter(|(x, y, _, side, alpha, _)| {
                    *alpha > 0.02 && *x + side >= 0. && *y + side >= 0. && *x - side <= viewport.width && *y - side <= viewport.height
                })
                .collect()
        };
        self.hearth.swirl_drawn = swirl.len();
        let beam = self.hearth.beam.shape(shaft.foot, now as f64 / 1000., cam, viewport, reduced);
        canvas(
            |_, _, _| (),
            move |b: Bounds<Pixels>, _, window, _| {
                window.paint_layer(b, |window| {
                    for (x, y, trail, side, alpha, hot) in &swirl {
                        let colour = if *hot { tint.core } else { tint.body };
                        if trails {
                            patch(
                                window,
                                b.origin,
                                1.,
                                [trail[0] - side / 2., trail[1] - side / 2., *side, *side],
                                colour,
                                alpha * 0.45,
                                false,
                            );
                        }
                        patch(window, b.origin, 1., [x - side / 2., y - side / 2., *side, *side], colour, *alpha, false);
                    }
                    if let Some(beam) = &beam {
                        paint_beam(window, b.origin, beam, tint, viewport.height, seconds, reduced);
                        paint_flare(window, b.origin, beam, tint, viewport.height, cam.zoom);
                    }
                    // Twelve deterministic, slow edge motes. No simulated emitters
                    // or ever-growing queues; none cross the central clearing.
                    if visible && !reduced {
                        for i in 0..12 {
                            let phase = seconds * 0.035 + i as f64 * 2.39996;
                            let [x, y] = sanctuary::world([650. + phase.cos() * 380., 540. + phase.sin() * 80.]);
                            let p = cam.world_point(Pt { x, y });
                            patch(window, b.origin, 1., [p.x, p.y, cam.zoom.max(1.), cam.zoom.max(1.)], 0x71877b, 0.22, false);
                        }
                    }
                    for spark in wisps.sparks.iter().step_by(3) {
                        patch(
                            window,
                            b.origin,
                            1.,
                            [spark.at.x, spark.at.y, 2., 2.],
                            if spark.hot { tint.core } else { tint.body },
                            spark.alpha * 0.65,
                            false,
                        );
                    }
                    for beam in &wisps.beams {
                        let dx = beam.head.x - beam.tail.x;
                        let dy = beam.head.y - beam.tail.y;
                        let length = dx.hypot(dy).max(1.);
                        let nx = -dy / length;
                        let ny = dx / length;
                        if let Some(p) = poly(
                            &[
                                [beam.tail.x - nx, beam.tail.y - ny],
                                [beam.head.x - nx, beam.head.y - ny],
                                [beam.head.x + nx, beam.head.y + ny],
                                [beam.tail.x + nx, beam.tail.y + ny],
                            ],
                            b.origin,
                            1.,
                        ) {
                            window.paint_path(p, rgba(tint.body, beam.alpha * 0.7));
                        }
                        patch(window, b.origin, 1., [beam.head.x - 1., beam.head.y - 1., 2., 2.], tint.core, beam.alpha, false);
                    }
                });
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }
}

/// The sky beam: stacked bands from the core upward, each fainter and a little wider than the one
/// below, as a halo, a body and a hot thread. Bands outside the view are not painted.
fn paint_beam(
    window: &mut Window,
    origin: gpui::Point<Pixels>,
    beam: &skybeam::Shape,
    tint: skybeam::Tint,
    view_height: f64,
    seconds: f64,
    reduced: bool,
) {
    const BANDS: usize = 28;
    let flare = f64::from(beam.flare);
    // Its light on the air around the Beacon: three faint discs, widest first.
    let aura = beam.half_width * skybeam::AURA;
    for (size, strength) in [(1., 0.030), (0.6, 0.035), (0.32, 0.045)] {
        let r = aura * size * (1. + (skybeam::FLARE_SPREAD - 1.) * flare);
        if beam.foot_y - r < view_height {
            patch(
                window,
                origin,
                1.,
                [beam.x - r, beam.foot_y - r, r * 2., r * 2.],
                tint.body,
                beam.alpha * strength as f32 * (1. + flare as f32),
                true,
            );
        }
    }
    // Where it leaves the core: a small bloom, so the column reads as coming from the Beacon.
    let bloom = beam.half_width * skybeam::BLOOM;
    if beam.foot_y - bloom < view_height {
        patch(window, origin, 1., [beam.x - bloom, beam.foot_y - bloom, bloom * 2., bloom * 2.], tint.body, beam.alpha * 0.22, true);
    }
    let length = beam.foot_y - beam.top_y;
    let band = length / BANDS as f64;
    for i in 0..BANDS {
        let (bottom, top) = (beam.foot_y - band * i as f64, beam.foot_y - band * (i + 1) as f64);
        if bottom <= 0. || top >= view_height {
            continue;
        }
        let t = (i as f64 + 0.5) / BANDS as f64;
        // Light running upward: a slow shimmer, and a brighter stretch where a pulse is.
        let shimmer = if reduced { 1. } else { 0.92 + 0.08 * (seconds * 2.1 - t * 10.).sin() };
        let pulse =
            beam.pulses.iter().map(|at| (1. - (t - f64::from(*at)).abs() / 0.09).max(0.) * (1. - f64::from(*at)).sqrt()).fold(0., f64::max);
        // A flare brightens the whole column, and its upper part most.
        let fade = (1. - t).powf(1.5 - 0.9 * flare) * shimmer;
        let alpha = f64::from(beam.alpha) * (1. + 0.6 * flare);
        // A pulse is light in the beam: no brighter than the beam it runs up.
        let glow = pulse * alpha;
        let half = beam.half_width * (1. + (skybeam::TOP_SPREAD - 1.) * t) * (1. + (skybeam::PULSE_SPREAD - 1.) * pulse);
        let mut layer = |half: f64, colour: u32, a: f64| {
            if a > 0.004 {
                patch(window, origin, 1., [beam.x - half, top, half * 2., bottom - top], colour, a.min(1.) as f32, false);
            }
        };
        layer(half * skybeam::HALO, tint.body, alpha * fade * 0.11 + glow * 0.06);
        layer(half * 1.8, tint.body, alpha * fade * 0.16 + glow * 0.10);
        layer(half, tint.body, alpha * fade * 0.38 + glow * 0.25);
        layer((half * 0.4).max(0.5), tint.core, alpha * fade * 0.75 + glow * 0.55);
    }
}

/// A turn of work that ended well: a burst near the top of the beam, kept inside the view so it
/// shows from wherever the camera is. Reduced motion has no flare (`Shape::flare` is zero).
fn paint_flare(window: &mut Window, origin: gpui::Point<Pixels>, beam: &skybeam::Shape, tint: skybeam::Tint, view_height: f64, zoom: f64) {
    let flare = f64::from(beam.flare);
    let y = (beam.foot_y - (beam.foot_y - beam.top_y) * 0.8).max(28.);
    if flare <= 0.01 || y >= view_height || y >= beam.foot_y {
        return;
    }
    let r = beam.half_width * 5. * flare;
    patch(window, origin, 1., [beam.x - r * 1.8, y - r * 1.8, r * 3.6, r * 3.6], tint.body, 0.22 * flare as f32, true);
    patch(window, origin, 1., [beam.x - r, y - r, r * 2., r * 2.], tint.core, 0.55 * flare as f32, true);
    // A glint across it, and one along it.
    let thick = zoom.max(1.);
    let reach = beam.half_width * skybeam::GLINT * flare;
    patch(window, origin, 1., [beam.x - reach, y - thick / 2., reach * 2., thick], tint.core, 0.7 * flare as f32, false);
    patch(window, origin, 1., [beam.x - thick / 2., y - reach * 0.6, thick, reach * 1.2], tint.core, 0.7 * flare as f32, false);
}

/// The Beacon's place on screen and its glow at one moment.
struct BeaconPose {
    frame: growth::Frame,
    /// Art pixels to view pixels.
    scale: f64,
    /// The art's top left corner, and the Hearth box's place in the view.
    top: Pt,
    origin: Pt,
    emission: f32,
    lit: bool,
    hovered: bool,
}

impl BeaconPose {
    /// A floating piece's top left corner and width.
    fn place(&self, piece: &growth::Piece<'_>) -> (Pt, f64) {
        (
            Pt {
                x: self.top.x + (piece.center[0] - piece.art.anchor_px[0] * piece.scale) * self.scale,
                y: self.top.y + (piece.center[1] - piece.art.anchor_px[1] * piece.scale) * self.scale,
            },
            piece.art.size_px[0] as f64 * piece.scale * self.scale,
        )
    }
}
