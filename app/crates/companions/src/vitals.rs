//! Shared, static HP/MP meters for Party cards and every chat surface.
use crate::ui::hex;
use companion_state::{Vitals, vitals::Resources};
use gpui::prelude::*;
use gpui::{Div, SharedString, Stateful, div, img, px};
use std::path::Path;

pub fn meters(repo: &Path, record: Option<&Vitals>, compact: bool, key: &str) -> Stateful<Div> {
    let now = crate::chat::now_ms();
    let Resources { health, mana, stale } = Resources::read(record, now);
    let percent = |n: Option<f64>| n.map_or("?".into(), |v| format!("{v:.0}%"));
    let (hp, mp) = (percent(health), percent(mana));
    let time = |ms| companion_chat::time::turn_label(ms, now, companion_chat::time::local_utc_offset_min());
    let sampled = record.map_or(String::new(), |v| {
        format!(" Last reported {}.{}", time(v.ts), if stale { " Last known reading; awaiting a waifu update." } else { "" })
    });
    let health_tip = if let Some(h) = record.and_then(|v| v.health.as_ref()).filter(|_| health.is_some()) {
        let minutes = h.window_minutes;
        let window = if minutes >= 1440. {
            format!("{:.0}d", minutes / 1440.)
        } else if minutes >= 60. {
            format!("{:.0}h", minutes / 60.)
        } else {
            format!("{minutes:.0}m")
        };
        format!(
            "Health: {hp} of the {window} account allowance remaining. Shared across sessions.{}{}",
            h.resets_at.map_or(String::new(), |r| format!(" Resets {}.", time(r))),
            sampled
        )
    } else {
        format!("Health: allowance unavailable or awaiting a fresh report.{sampled}")
    };
    let mana_tip = if mana.is_some() {
        let capacity =
            record.and_then(|v| v.mana.as_ref()).and_then(|m| m.capacity).map_or(String::new(), |n| format!(" Capacity: {n:.0} tokens."));
        format!("Mana: {mp} context remaining.{capacity} Refills when context is compacted.{sampled}")
    } else {
        "Mana: context capacity not yet reported.".into()
    };
    let (count, side, text) = if compact { (5, 13., crate::tokens::text::CAPTION) } else { (10, 18., crate::tokens::text::CAPTION) };
    // As wide as the row of hearts above it.
    let bar = count as f32 * side + (count - 1) as f32 * crate::tokens::space::XS;
    let label_width = if compact { 20. } else { 24. };
    let label = |s: String, color| div().flex_none().w(px(label_width)).text_size(px(text)).text_color(hex(color)).child(s);
    let mut hearts = div()
        .id(SharedString::from(format!("{key}-health")))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(crate::tokens::space::S))
        .aria_label(health_tip.clone())
        .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(health_tip.clone()).build(window, cx))
        .child(label("HP".into(), 0xc9a86a));
    let mut icons = div().flex_none().flex().items_center().gap(px(crate::tokens::space::XS));
    for i in 0..count {
        let quarter =
            health.map_or("unknown".into(), |h| (((h / 100. * count as f64 - i as f64) * 4.).round().clamp(0., 4.) as u8).to_string());
        icons = icons.child(img(repo.join(format!("app/assets/icons/heart-{quarter}.png"))).size(px(side)));
    }
    hearts = hearts.child(icons);
    let magic = div()
        .id(SharedString::from(format!("{key}-mana")))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(crate::tokens::space::S))
        .aria_label(mana_tip.clone())
        .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(mana_tip.clone()).build(window, cx))
        .child(label("MP".into(), 0xc9a86a))
        .child(if let Some(mana) = mana {
            div()
                .flex_none()
                .w(px(bar))
                .h(px(if compact { 9. } else { 12. }))
                .p(px(1.))
                .border_1()
                .border_color(hex(0xc9a86a))
                .bg(hex(0x172329))
                .child(div().w(px((bar - 4.) * mana as f32 / 100.)).h_full().bg(hex(if mana <= 15. { 0xcfac5d } else { 0x64d899 })))
        } else {
            div().flex_none().text_size(px(text)).text_color(hex(0xb4acc2)).child("Unknown")
        });
    div()
        .id(SharedString::from(key.to_string()))
        .min_w_0()
        .flex_none()
        .flex()
        .font_family(crate::tokens::UI_FONT)
        .flex_col()
        .gap(px(crate::tokens::space::XS))
        .child(hearts)
        .child(magic)
}

/// Trading-card meters retain the provider adapter and hover-only exact values.
/// Missing/invalid telemetry is visibly unknown, not an empty resource meter.
pub fn party_meters(repo: &Path, record: Option<&Vitals>, key: &str) -> Div {
    let Resources { health, mana, .. } = Resources::read(record, crate::chat::now_ms());
    let mut out = div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(crate::tokens::space::S))
        .font_family(crate::tokens::HEADING_FONT)
        .text_size(px(crate::tokens::text::EMPHASIS))
        .line_height(px(18.));
    for (label, value) in [("HP", health), ("MP", mana)] {
        let tip = match value {
            Some(v) => format!("{label}: {v:.1}% {}", if label == "HP" { "account allowance remaining" } else { "context remaining" }),
            None => format!("{label}: Unknown — awaiting a valid provider report"),
        };
        let mut row = div()
            .id(SharedString::from(format!("{key}-{label}")))
            .w_full()
            .flex()
            .items_center()
            .gap(px(crate::tokens::space::S))
            .aria_label(tip.clone())
            .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
            .child(div().w(px(27.)).flex_none().text_color(hex(0xe3d7a3)).child(label));
        row = if let Some(value) = value {
            if label == "HP" {
                let mut hearts = div().flex().gap(px(crate::tokens::space::XS)).items_center();
                for i in 0..5 {
                    let fill = (value / 20. - i as f64).clamp(0., 1.) as f32;
                    hearts = hearts.child(
                        div()
                            .relative()
                            .w(px(19.))
                            .h(px(18.))
                            .flex_none()
                            .child(img(repo.join("app/assets/ui/sprites/party-cards/heart_empty@2x.png")).w(px(19.)).h(px(18.)))
                            .child(div().absolute().left_0().top_0().w(px(19. * fill)).h(px(18.)).overflow_hidden().child(
                                img(repo.join("app/assets/ui/sprites/party-cards/heart_full@2x.png")).w(px(19.)).h(px(18.)).flex_none(),
                            )),
                    );
                }
                row.child(hearts)
            } else {
                row.child(
                    div()
                        .w(px(115.))
                        .h(px(14.))
                        .p(px(2.))
                        .border_1()
                        .border_color(hex(0xe3d7a3))
                        .bg(hex(0x151622))
                        .child(div().h_full().w(px(109. * value as f32 / 100.)).bg(hex(0x69cf9a))),
                )
            }
        } else {
            row.child(div().min_h(px(18.)).text_color(hex(0xc2bccf)).child("— Unknown"))
        };
        out = out.child(row);
    }
    out
}
