//! The Hub's world: layout and camera (`world`), generated islands and ground (`islands`),
//! the backdrop, walking and lineage links (`scene`), letter flights (`mail`).
//!
//! `tests/goldens.rs` checks it against the recorded results in app/fixtures/hub. They are
//! regression fixtures with no generator: an intended change updates the fixture.

// The generators keep the `min(a, max(b, x))` shape their recorded results were made with.
#![allow(clippy::manual_clamp, clippy::should_implement_trait)]

pub mod ambient;
pub mod away;
pub mod card_effects;
pub mod combat;
pub mod copy;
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
pub mod visitors;

pub mod idle_illumination;

pub mod uber;
pub mod waiting;

pub mod weather;

pub mod lifecycle;

pub mod pillars;

pub mod sky;
