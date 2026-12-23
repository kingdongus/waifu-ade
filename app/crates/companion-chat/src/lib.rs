//! The companion chat's logic: prompt display (`text`), rich-text layout (`layout`),
//! faces and the reply row (`portrait`), text effects (`fx`), turn labels
//! (`time`), slash commands, file references and the roster (`extras`).
//!
//! `tests/goldens.rs` checks it against the recorded results in app/fixtures/chat. They are
//! regression fixtures with no generator: an intended change updates the fixture.

pub mod busy;
pub mod extras;
pub mod fx;
pub mod layout;
pub mod links;
pub mod persistent;
pub mod portrait;
pub mod snippets;
pub mod text;
pub mod thinking;
pub mod time;
pub mod viewport;

/// Chat defaults.
pub mod defaults {
    pub const CHARS_PER_SECOND: f64 = 45.0;
    pub const LINE_HEIGHT: f64 = 1.45;
    pub const MAX_COLUMNS: f64 = 90.0;
    pub const EFFECT_SECONDS: f64 = 8.0;
    pub const LINGER_DONE_MS: u64 = 8000;
    pub const MAX_TYPE_MS: f64 = 4000.0;
    pub const TICK_MS: f64 = 40.0;
    /// Fixed pieces of a row in logical px (the frame is 2 + 2 px a side).
    pub const FRAME: f64 = 8.0;
    pub const TEXT_PAD: f64 = 16.0;
    pub const GAP: f64 = 8.0;
}

/// The dialogue palette.
pub mod colors {
    pub const FILL: u32 = 0x141428;
    pub const LIGHT: u32 = 0xe9e6f5;
    pub const DARK: u32 = 0x3b3a5c;
    pub const TEXT: u32 = 0xf4f2ff;
    pub const DIM: u32 = 0xa7a3c2;
    pub const OFF: u32 = 0x55536f;
    pub const WELL: u32 = 0x1d1d3a;
    pub const YOU: u32 = 0x262645;
    pub const CODE: u32 = 0x8fe3c0;
    pub const LINK: u32 = 0x8cc4ff;
    pub const RULE: u32 = 0x2c2b4a;
}
