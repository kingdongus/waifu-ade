//! Letter flights for companion-to-companion deliveries (mod/companion/mail.js):
//! the relay feed's fresh events become short flights from sender to receiver,
//! with a glow at each end. Pure: the view supplies anchors and the clock.

use crate::js::hypot;
use crate::world::Member;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const FRESH: f64 = 8000.0;
pub const LAUNCH: f64 = 140.0;
pub const GLOW: f64 = 420.0;
pub const MINIMUM: f64 = 900.0;
pub const MAXIMUM: f64 = 1400.0;
pub const ACTIVE: usize = 6;
pub const QUEUED: usize = 24;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Party {
    pub terminal: String,
    pub spawn: String,
    pub character: String,
}

impl Party {
    /// mail.js `session`.
    pub fn key(&self) -> String {
        format!("{}:{}", self.terminal, self.spawn)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub ts: f64,
    pub from: Party,
    pub to: Party,
}

/// Where a sprite stands, in world units, and its colour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flight {
    pub event: Event,
    pub from: Anchor,
    pub at: f64,
    pub duration: f64,
    pub arc: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MailState {
    pub since: f64,
    /// Event ids already taken, with their time; insertion order, oldest first (a JS Map).
    pub seen: Vec<(String, f64)>,
    pub pending: Vec<Event>,
    pub active: Vec<Flight>,
}

fn clamp(v: f64, a: f64, b: f64) -> f64 {
    f64::min(b, f64::max(a, v))
}

impl MailState {
    pub fn new(now: f64) -> MailState {
        MailState { since: now, seen: vec![], pending: vec![], active: vec![] }
    }

    pub fn is_live(&self) -> bool {
        !self.active.is_empty() || !self.pending.is_empty()
    }
}

fn party(v: &Value) -> Option<Party> {
    let o = v.as_object()?;
    let spawn = o.get("spawn")?.as_str()?;
    if spawn.is_empty() {
        return None;
    }
    Some(Party {
        terminal: o.get("terminal").and_then(Value::as_str).unwrap_or("").to_string(),
        spawn: spawn.to_string(),
        character: o.get("character").and_then(Value::as_str).unwrap_or("").to_string(),
    })
}

/// mail.js `receiveMail`: fresh, unseen events between two live, matching companions become pending.
/// Events are raw JSON: the feed may carry entries without a sender (a human's message), which are skipped.
pub fn receive(state: &mut MailState, events: &[Value], members: &[Member], now: f64) {
    state.seen.retain(|(_, ts)| *ts >= now - FRESH);
    for e in events {
        let Some(o) = e.as_object() else { continue };
        let Some(id) = o.get("id").and_then(Value::as_str) else { continue };
        let Some(ts) = o.get("ts").and_then(Value::as_f64) else { continue };
        if ts < state.since || ts < now - FRESH || ts > now + 1000.0 || state.seen.iter().any(|(k, _)| k == id) {
            continue;
        }
        let (Some(from), Some(to)) = (o.get("from").and_then(party), o.get("to").and_then(party)) else { continue };
        let live_from = members.iter().find(|m| m.key() == from.key());
        let live_to = members.iter().find(|m| m.key() == to.key());
        let (Some(lf), Some(lt)) = (live_from, live_to) else { continue };
        if lf.character != from.character || lt.character != to.character || lf.key() == lt.key() {
            continue;
        }
        state.seen.push((id.to_string(), ts));
        state.pending.push(Event { id: id.to_string(), ts, from, to });
    }
    if state.pending.len() > QUEUED {
        let drop = state.pending.len() - QUEUED;
        state.pending.drain(..drop);
    }
    while state.seen.len() > 256 {
        state.seen.remove(0);
    }
}

/// mail.js `advanceMail`: expired flights leave, pending events take off (a short stagger between them). True while anything is in the air or waiting.
pub fn advance(state: &mut MailState, anchor: &dyn Fn(&Party) -> Option<Anchor>, now: f64) -> bool {
    state.active.retain(|f| now < f.at + LAUNCH + f.duration + GLOW && anchor(&f.event.from).is_some() && anchor(&f.event.to).is_some());
    let mut stagger = 0.0;
    let mut remaining = state.pending.len();
    while remaining > 0 && state.active.len() < ACTIVE {
        remaining -= 1;
        let event = state.pending.remove(0);
        if now - event.ts > FRESH {
            continue;
        }
        let (Some(from), Some(to)) = (anchor(&event.from), anchor(&event.to)) else {
            state.pending.push(event);
            continue;
        };
        let distance = hypot(to.x - from.x, to.y - from.y);
        state.active.push(Flight {
            event,
            from,
            at: now + stagger,
            duration: clamp(850.0 + distance * 0.35, MINIMUM, MAXIMUM),
            arc: clamp(distance * 0.18, 32.0, 130.0),
        });
        stagger += 70.0;
    }
    state.is_live()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Letter {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub p: f64,
    pub opacity: f64,
    /// Reduced motion parks the letter on an anchor and carries that anchor's box and colour along (the mod spreads the point).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlowSpot {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub color: String,
    pub key: String,
    pub strength: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub letters: Vec<Letter>,
    pub glows: Vec<GlowSpot>,
}

/// mail.js `mailFrame`: where every letter and glow is at `now`. Reduced motion keeps letters at an endpoint.
pub fn frame(state: &MailState, anchor: &dyn Fn(&Party) -> Option<Anchor>, now: f64, reduced: bool) -> Frame {
    let mut letters = vec![];
    let mut glows: Vec<GlowSpot> = vec![];
    let mut glow = |endpoint: &Party, point: &Anchor, strength: f64| {
        let key = endpoint.key();
        let old = glows.iter_mut().find(|g| g.key == key);
        if strength > 0.0 && old.as_ref().is_none_or(|o| o.strength < strength) {
            let spot = GlowSpot { x: point.x, y: point.y, w: point.w, h: point.h, color: point.color.clone(), key, strength };
            match old {
                Some(o) => *o = spot,
                None => glows.push(spot),
            }
        }
    };
    for f in &state.active {
        let age = now - f.at;
        let (Some(from), Some(to)) = (anchor(&f.event.from), anchor(&f.event.to)) else { continue };
        if age < 0.0 {
            continue;
        }
        let arrival = LAUNCH + f.duration;
        glow(&f.event.from, &from, clamp(1.0 - age / GLOW, 0.0, 1.0));
        if age >= arrival {
            glow(&f.event.to, &to, clamp(1.0 - (age - arrival) / GLOW, 0.0, 1.0));
            continue;
        }
        let p = clamp((age - LAUNCH) / f.duration, 0.0, 1.0);
        let t = p * p * (3.0 - 2.0 * p);
        let letter = if reduced {
            let end = if p < 0.5 { &from } else { &to };
            Letter {
                id: f.event.id.clone(),
                x: end.x,
                y: end.y,
                p,
                opacity: (p - 0.5).abs() * 1.6 + 0.2,
                w: Some(end.w),
                h: Some(end.h),
                color: Some(end.color.clone()),
            }
        } else {
            Letter {
                id: f.event.id.clone(),
                x: f.from.x + (to.x - f.from.x) * t,
                y: f.from.y + (to.y - f.from.y) * t - 4.0 * f.arc * t * (1.0 - t),
                p,
                opacity: 1.0,
                w: None,
                h: None,
                color: None,
            }
        };
        letters.push(letter);
    }
    Frame { letters, glows }
}

/// mail.js `mailArt`: the envelope's side in pixels at this zoom (16, 32 or 48).
pub fn letter_size(zoom: f64) -> f64 {
    16.0 * clamp(crate::js::round(zoom * 2.0), 1.0, 3.0)
}

/// mail.js `glowArt`: the three rings of a glow, in pixels at this zoom: `(left, top, w, h, alpha 0..255)`, widest first.
pub fn glow_rings(g: &GlowSpot, zoom: f64) -> Vec<(f64, f64, f64, f64, u8)> {
    let (w, h) = ((g.w + 22.0) * zoom, (g.h + 20.0) * zoom);
    let (left, top) = (g.x * zoom - w / 2.0, g.y * zoom - h / 2.0);
    [(8.0, 18.0), (4.0, 30.0), (0.0, 48.0)]
        .iter()
        .map(|(spread, opacity)| {
            (
                left - spread * zoom,
                top - spread * zoom,
                w + spread * zoom * 2.0,
                h + spread * zoom * 2.0,
                crate::js::round(opacity * g.strength) as u8,
            )
        })
        .collect()
}
