//! The few values the interface is built from: its fonts, its type sizes, its spaces and the colours
//! that carry a meaning. A view names one of these; a number or a family name written at a call
//! site is a value nobody chose.
//!
//! The Hub's own drawing (`hub/`) keeps its values: it is measured, not themed. The type and spacing
//! entries of `assets/ui/design_tokens.json` belong to the art it came with and are not read; its
//! colours are (`rpg::color`).

/// The font of running text and controls.
pub const UI_FONT: &str = "Helvetica Neue";
/// The font of headings and of names set as titles.
pub const HEADING_FONT: &str = "Georgia";
/// The font of code, paths and anything read character by character.
pub const MONO: &str = "Menlo";

/// Something failed or cannot be done: the red of the status "Error".
pub const ERROR: u32 = companion_hub::world::ERROR_COLOR;

/// Type sizes, in px.
pub mod text {
    /// Small print: a badge, a count, a hint under a control.
    pub const CAPTION: f32 = 11.;
    /// Running text and labels.
    pub const BODY: f32 = 12.;
    /// A line that leads its block: a row's title, a button's word.
    pub const EMPHASIS: f32 = 14.;
    /// What is read at length: a chat's messages.
    pub const READING: f32 = 16.;
    /// The heading of a section inside a panel.
    pub const SECTION: f32 = 18.;
    /// A panel's own heading.
    pub const PANEL: f32 = 22.;
    /// A single figure shown large.
    pub const DISPLAY: f32 = 30.;
}

/// Spaces between things, in px. Nothing is further apart than `L` inside a panel.
pub mod space {
    pub const XS: f32 = 4.;
    pub const S: f32 = 8.;
    pub const M: f32 = 12.;
    pub const L: f32 = 16.;
}
