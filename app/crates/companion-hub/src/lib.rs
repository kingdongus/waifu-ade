//! The Hub's world: layout and camera (`world`), generated islands and ground (`islands`),
//! the backdrop, walking and lineage links (`scene`), letter flights (`mail`).
//!
//! It began as a port of the Herdr mod and no longer has to match it
//! (docs/RUST-ARCHITECTURE.md, section 6). `tests/goldens.rs` checks it against
//! app/fixtures/hub, recorded from the mod's JavaScript at the time of the port and
//! kept as regression fixtures: an intended change updates the fixture.

// The ported generators keep the JS `Math.min(a, Math.max(b, x))` shape they were written in.
#![allow(clippy::manual_clamp, clippy::should_implement_trait)]

pub mod ambient;
pub mod card_effects;
pub mod combat;
pub mod ecology;
pub mod ecosystem;
pub mod hall;
pub mod hearth;
pub mod identity;
pub mod islands;
pub mod js;
pub mod lighting;
pub mod mail;
pub mod obstacles;
pub mod palette;
pub mod panels;
pub mod particles;
pub mod resonance;
pub mod resonance_flow;
pub mod rewards;
pub mod rpg_ui;
pub mod satellite;
pub mod scene;
pub mod swamp;
pub mod terrain;
pub mod world;

pub mod atmosphere;

pub mod idle_illumination;

pub mod uber;

pub mod weather;

pub mod lifecycle;

pub mod pillars;

pub mod sky;
