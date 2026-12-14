//! Signal setup in Workshop. Keep the provisioning URI off disk and out of diagnostics.
use super::{Action, MenuView};
use crate::rpg::color;
use companion_state::telegram::Action as Request;
use gpui::{Context, Div, RenderImage, div, img, prelude::*, px};
use gpui_component::switch::Switch;
use qrcodegen::{QrCode, QrCodeEcc};
use std::sync::Arc;

pub(super) fn qr(uri: &str) -> Option<Arc<RenderImage>> {
    if uri.is_empty() {
        return None;
    }
    let qr = QrCode::encode_text(uri, QrCodeEcc::Medium).ok()?;
    // Whole modules with a four-module quiet zone. Generated only on URI change.
    let side = (qr.size() as u32 + 8) * 8;
    let raster = image::RgbaImage::from_fn(side, side, |x, y| {
        let v = if qr.get_module((x / 8) as i32 - 4, (y / 8) as i32 - 4) { 0 } else { 255 };
        image::Rgba([v, v, v, 255])
    });
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(raster)])))
}

impl MenuView {
    pub(super) fn workshop_signal(&mut self, mut body: Div, cx: &mut Context<Self>) -> Div {
        if !self.shows("signal", "signal messenger signal-cli linked device qr phone pairing notifications privacy questions choices") {
            return body;
        }
        let s = self.data.signal.clone();
        let gap = px(crate::tokens::space::S);
        let mut card = self.card().flex().flex_col().gap(gap).child(self.heading("Dispatch Hall on Signal")).child(self.label(
            "Get alerts from selected projects. Use /pending or /waifus and reply to a card to start work. Approvals stay on your Mac.",
        ));
        if s.account.is_some() {
            card = card
                .child(self.label("Paired with one personal Signal account. Your notices and full answers go to that account."))
                .child(div().flex().child(div().relative().children(crate::probe::mark("signal-enabled")).child(self.keyed_switch(
                    "signal-enabled",
                    Switch::new("signal-enabled").label("Enable Signal").checked(s.enabled),
                    s.enabled,
                    |on| Action::Signal(Request::Enable(on)),
                    cx,
                ))))
                .child(self.label(if s.enabled {
                    "Pausing stops the helper and cancels queued Signal prompts and answers."
                } else {
                    "Paused. Messages sent while paused will be skipped when you resume."
                }));
        } else if !s.link_uri.is_empty() {
            let qr = match &self.signal_qr {
                Some(qr) => div().relative().children(crate::probe::mark("signal-qr")).child(img(qr.clone()).size(px(212.))),
                None => self.label("Could not display the QR code. Cancel and try again."),
            };
            let scan = "On the dedicated phone, open Signal → Settings → Linked Devices. Scan this code and confirm. Skip history transfer if asked.";
            card = card
                .child(self.heading("1. Link the dedicated account"))
                .child(self.label(scan))
                .child(div().flex().justify_center().child(qr))
                .child(self.label("Keep this QR code private. Your personal phone is used in the next step."))
                .child(
                    self.button("signal-cancel", "Cancel linking", Action::Signal(Request::Disconnect), cx)
                        .children(crate::probe::mark("signal-cancel")),
                );
        } else if s.bot.is_empty() {
            let install = "brew install signal-cli";
            let copy = crate::panels::button("signal-install".into(), "Copy command".into())
                .on_click(cx.listener(move |_, _, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(install.into()))));
            let command =
                div().flex().items_center().flex_wrap().gap(gap).child(div().text_color(color("goldHighlight")).child(install)).child(copy);
            let link = if s.busy { "Preparing QR code…" } else { "Link Signal device" };
            let privacy =
                "Use a separate Signal account on another phone. Linking gives the local helper access to messages on that account.";
            card = card
                .child(self.heading("1. Prepare a dedicated account"))
                .child(self.label(privacy))
                .child(
                    self.label("Install the unofficial signal-cli helper in Terminal. Its keys stay in Waifu ADE’s local Signal folder."),
                )
                .child(command)
                .child(self.label("2. Link this Mac, then pair your personal account. No projects are shared until you choose them."))
                .child(self.button("signal-link", link, Action::Signal(Request::Link), cx).children(crate::probe::mark("signal-link")));
        } else {
            card = card
                .child(self.heading("2. Pair your personal phone"))
                .child(self.label("Send this command from your personal Signal account directly to the dedicated account."))
                .child(self.label("The first sender to use it becomes the only recipient."));
            if !s.code.is_empty() {
                let command = format!("/pair {}", s.code);
                card = card
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_wrap()
                            .gap(gap)
                            .child(
                                div()
                                    .relative()
                                    .children(crate::probe::mark("signal-code"))
                                    .text_color(color("goldHighlight"))
                                    .child(command.clone()),
                            )
                            .child(crate::panels::button("signal-copy".into(), "Copy command".into()).on_click(
                                cx.listener(move |_, _, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(command.clone()))),
                            )),
                    )
                    .child(self.label(
                        "This code expires in five minutes. Wait for a confirmation on your personal phone before sharing projects.",
                    ));
            }
            card = card.child(
                self.button("signal-pair", "New pairing code", Action::Signal(Request::Pair), cx)
                    .children(crate::probe::mark("signal-pair")),
            );
        }
        if !s.error.is_empty() {
            card = card.child(div().text_color(color("failed")).child(s.error.clone()));
        }
        if !s.bot.is_empty() {
            if self.signal_forget_armed {
                let confirm = self
                    .button("signal-confirm", "Remove local device", Action::Signal(Request::Disconnect), cx)
                    .children(crate::probe::mark("signal-confirm"))
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.signal_forget_armed = false;
                        cx.notify();
                    }));
                let cancel = crate::panels::button("signal-keep".into(), "Cancel".into()).on_click(cx.listener(|v, _, _, cx| {
                    v.signal_forget_armed = false;
                    cx.notify();
                }));
                card =
                    card.child(self.label(
                        "Remove device keys, routing data and pairing from this Mac? Also unlink Waifu ADE on the dedicated phone.",
                    ))
                    .child(div().flex().gap(gap).child(confirm).child(cancel));
            } else {
                card = card.child(
                    crate::panels::button("signal-forget".into(), "Disconnect and forget…".into())
                        .children(crate::probe::mark("signal-forget"))
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.signal_forget_armed = true;
                            cx.notify();
                        })),
                );
            }
        }
        body = body.child(card);
        if s.account.is_some() { body.child(self.mobile_filters(&s, "signal", Action::Signal, cx)) } else { body }
    }
}
