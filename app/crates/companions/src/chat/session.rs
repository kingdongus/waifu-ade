//! What is saved of a chat between runs, and what the self-test asks of one.
use super::{ChatView, now_ms};
use crate::terminal::TerminalView;
use companion_state::Answer;
use gpui::{App, Context, Entity, Window};

impl ChatView {
    pub(crate) fn saved_session(&self, spawn: &str, cx: &App) -> companion_state::workspace_view::SavedSession {
        let input = self.input.read(cx);
        let selection = input.selected_range();
        companion_state::workspace_view::SavedSession {
            terminal: self.terminal.clone(),
            spawn: spawn.into(),
            draft: self.draft(cx),
            selection: Some(companion_state::workspace_view::SavedSelection {
                start: selection.start,
                end: selection.end,
                reversed: input.is_selection_reversed(),
            }),
            attachments: self.attachments.clone(),
            terminal_open: self.term_open,
            queue: self.queue.clone(),
            queue_paused: self.queue_paused,
        }
    }

    pub(crate) fn restore_session(
        &mut self,
        saved: &companion_state::workspace_view::SavedSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_draft(&saved.draft, window, cx);
        self.input.update(cx, |s, cx| {
            if let Some(selection) = &saved.selection {
                s.set_selected_range_with_direction(selection.start..selection.end, selection.reversed, cx);
            } else {
                let end = saved.draft.len();
                s.set_selected_range(end..end, cx);
            }
        });
        self.attachments = saved
            .attachments
            .iter()
            .filter(|a| std::path::Path::new(&a.path).is_file())
            .take(companion_chat::text::MAX_IMAGES)
            .cloned()
            .collect();
        self.set_terminal(saved.terminal_open, cx);
        cx.notify();
    }

    /// For the self-test: type into the field.
    pub fn set_draft_for_test(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.set_draft(text, window, cx);
    }

    pub fn paste_for_test(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.paste_text(text, window, cx) {
            self.input.update(cx, |input, cx| input.replace(text, window, cx));
        }
    }

    /// Puts the keyboard focus in the message field, as a click there would (the field's handle is the one
    /// its "Input" key context hangs on; `focus` is not tracked by any element).
    pub fn focus_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |s, cx| s.focus(window, cx));
    }

    pub fn send_for_test(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.send(window, cx);
    }

    pub fn open_terminal_for_test(&mut self, cx: &mut Context<Self>) {
        self.set_terminal(true, cx);
    }

    /// What is written in the message field, for the self-test's report.
    pub fn draft_text(&self, cx: &gpui::App) -> String {
        self.draft(cx)
    }

    pub fn terminal_view(&self) -> Option<Entity<TerminalView>> {
        self.term.clone()
    }

    pub fn answer_for_test(&mut self, kind: Answer, cx: &mut Context<Self>) {
        self.answer(kind, cx);
    }

    pub fn debug_state(&self) -> String {
        let n = self.render_times.len().max(1) as f64;
        let avg = self.render_times.iter().map(|d| d.as_secs_f64() * 1000.0).sum::<f64>() / n;
        let max = self.render_times.iter().map(|d| d.as_secs_f64() * 1000.0).fold(0.0, f64::max);
        format!(
            "queued={} moving={} key_titles={:?} width={:.0} at_bottom={} renders={} avg_render_ms={avg:.2} max_render_ms={max:.2} term_open={} auto_opened={} items={} pending={} typing={:?} revealed={} face_inputs=(file={:?} linger={}) ask={:?} error={:?} rows={} visible_rows={} sender_faces={}/{} vitals={:?}",
            self.queue.len(),
            self.moving.get(),
            self.key_titles,
            self.size.0,
            self.at_bottom(),
            self.render_times.len(),
            self.term_open,
            self.auto_opened,
            self.items.len(),
            self.pending.len(),
            self.typing_id,
            if self.revealed == usize::MAX { 0 } else { self.revealed },
            self.file_status,
            self.done_until > now_ms(),
            self.ask.as_ref().map(|a| &a.id),
            self.error,
            self.rows.as_ref().map_or(0, |r| r.1.len()),
            self.visible_rows,
            self.sender_faces.0,
            self.sender_faces.1,
            companion_state::vitals::Resources::read(self.vitals.as_ref(), now_ms())
        )
    }

    /// Verify copying still reaches the unmounted history; restore the user's selection afterwards.
    pub fn check_history_selection_for_test(&mut self) -> bool {
        let (Some((first, _)), Some((last, text))) = (self.selection_lines.first(), self.selection_lines.last()) else { return true };
        let previous = self.sel.replace(((first.clone(), 0), (last.clone(), text.len())));
        let copied = self.selected_text().unwrap_or_default();
        self.sel = previous;
        copied
            == self
                .selection_lines
                .iter()
                .filter(|(_, text)| !text.is_empty())
                .map(|(_, text)| text.as_str())
                .collect::<Vec<_>>()
                .join("\n")
    }
}
