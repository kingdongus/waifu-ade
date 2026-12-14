//! Only the structured question fields are suitable for a messenger.
//! The summary, raw tool request, permission rules and details stay on the Mac.
use super::{Signal, Target};
use crate::{AskRecord, Question};

fn ordinary(ask: &AskRecord) -> Option<&[Question]> {
    match (ask.tool.as_str(), &ask.codex) {
        ("request_user_input", Some(_)) | ("AskUserQuestion", None) => {}
        _ => return None,
    }
    ask.questions.as_deref().filter(|qs| !qs.is_empty() && qs.iter().all(|q| !q.question.trim().is_empty()))
}

fn format_questions(questions: &[Question]) -> String {
    let mut lines = Vec::new();
    for (index, q) in questions.iter().enumerate() {
        if questions.len() > 1 {
            if index != 0 {
                lines.push(String::new());
            }
            lines.push(format!("Q{} · {}", index + 1, q.question.trim()));
        } else {
            lines.push(q.question.trim().to_owned());
        }
        if q.multi_select == Some(true) {
            lines.push("Choose one or more.".into());
        }
        for (i, o) in q.options.iter().enumerate() {
            let mut line = format!("{}. {}", i + 1, o.label.trim());
            if let Some(detail) = o.description.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                line.push_str(" — ");
                line.push_str(detail);
            }
            lines.push(line);
        }
    }
    let mut body = lines.join("\n");
    // Reserve room for the label and instructions, including non-BMP characters.
    let mut units = 0;
    for (byte, ch) in body.char_indices() {
        units += ch.len_utf16();
        if units > 3400 {
            body.truncate(byte);
            body.push_str("…\nOpen the full question on your Mac.");
            break;
        }
    }
    body
}

impl Signal {
    pub(super) fn question_text(&self) -> Option<&str> {
        self.id.starts_with("question:").then_some(&self.text)
    }

    pub fn request(target: &Target, ask: &AskRecord, share: bool) -> Self {
        let questions = ordinary(ask).filter(|_| share);
        // Enabling sharing while an ask is pending should send a new, readable
        // card. A previously hidden card never acquires the ability to answer.
        let kind = if questions.is_some() { "question" } else { "request" };
        let id = format!("{kind}:{}:{}:{}", target.terminal, target.spawn, ask.id);
        let text = match questions {
            Some(qs) => format_questions(qs),
            None if ask.is_permission() => "Permission requested.".into(),
            None => "Question waiting.".into(),
        };
        Self { id, revision: ask.ts, target: target.clone(), text, chat: false }
    }
}
