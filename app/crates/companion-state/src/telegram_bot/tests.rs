use super::*;
use std::path::PathBuf;

const ME: i64 = 4242;
const BOT: i64 = 777;
const PATH: &str = "/Users/someone/secret-project";

/// Records every call and answers sendMessage with increasing message ids.
#[derive(Default)]
struct Fake {
    calls: Vec<(String, Value)>,
    next: i64,
    fail: bool,
    fail_at: Option<i64>,
}

impl Api for Fake {
    fn call(&mut self, method: &str, body: Value) -> Result<Value, String> {
        if self.fail_at == Some(self.next) {
            self.fail_at = None;
            return Err("rate limited".into());
        }
        if self.fail {
            return Err("network down".into());
        }
        assert!(!body.to_string().contains(PATH), "a local path was sent: {body}");
        self.calls.push((method.to_string(), body));
        if method != "sendMessage" {
            return Ok(json!(true));
        }
        self.next += 1;
        Ok(json!({"message_id": 1000 + self.next}))
    }
}

impl Fake {
    fn sends(&self) -> Vec<&Value> {
        self.calls.iter().filter(|(m, _)| m == "sendMessage").map(|(_, b)| b).collect()
    }
    fn last_id(&self) -> i64 {
        1000 + self.next
    }
    fn last_text(&self) -> String {
        self.calls.last().map(|(_, b)| b["text"].as_str().unwrap_or("").to_string()).unwrap_or_default()
    }
}

fn home(name: &str) -> PathBuf {
    let h = std::env::temp_dir().join(format!("telegram-bot-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&h);
    h
}

fn target(n: u32) -> Target {
    Target {
        terminal: format!("t{n}"),
        spawn: format!("s{n}"),
        project: PATH.into(),
        label: format!("Waifu {n} · project · main"),
        state: "done".into(),
    }
}

fn signal(id: &str, revision: u64, t: &Target, chat: bool) -> Signal {
    Signal { id: id.into(), revision, target: t.clone(), text: format!("question {id}"), chat }
}

fn snap(targets: Vec<Target>, signals: Vec<Signal>) -> Snapshot {
    Snapshot { targets, signals, ..Default::default() }
}

fn msg(id: i64, text: &str, reply_to: Option<i64>) -> Value {
    let mut m = json!({"message_id": id, "chat": {"id": ME, "type": "private"}, "from": {"id": ME, "is_bot": false}, "text": text});
    if let Some(r) = reply_to {
        m["reply_to_message"] = json!({"message_id": r, "from": {"id": BOT, "is_bot": true}});
    }
    json!({"update_id": id, "message": m})
}

#[test]
fn notices_are_sent_once_across_restarts_and_scoped_to_the_bot() {
    let h = home("restart");
    let t = target(1);
    let s = snap(vec![t.clone()], vec![signal("a", 1, &t, true)]);
    let mut api = Fake::default();
    Bot::open(&h, ME, BOT).unwrap().sync(&mut api, &s).unwrap();
    assert_eq!(api.sends().len(), 1);
    assert!(api.last_text().contains("question a") && api.last_text().contains("Waifu 1"));
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    bot.sync(&mut api, &s).unwrap();
    bot.sync(&mut api, &s).unwrap();
    assert_eq!(api.sends().len(), 1, "a restart does not resend");
    Bot::open(&h, ME, BOT + 1).unwrap().sync(&mut api, &s).unwrap();
    assert_eq!(api.sends().len(), 2, "another bot has its own memory");
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn changed_signals_notify_again_and_gone_ones_are_resolved_once() {
    let h = home("resolve");
    let t = target(1);
    let mut api = Fake::default();
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    bot.sync(&mut api, &snap(vec![t.clone()], vec![signal("a", 1, &t, true)])).unwrap();
    bot.sync(&mut api, &Snapshot::default()).unwrap();
    bot.sync(&mut api, &snap(vec![t.clone()], vec![signal("a", 1, &t, true)])).unwrap();
    assert!(api.calls.iter().all(|(m, _)| m != "editMessageText"));
    bot.sync(&mut api, &snap(vec![t.clone()], vec![signal("a", 2, &t, true)])).unwrap();
    assert_eq!(api.sends().len(), 2);
    bot.sync(&mut api, &snap(vec![t.clone()], vec![])).unwrap();
    bot.sync(&mut api, &snap(vec![t.clone()], vec![])).unwrap();
    let edits: Vec<_> = api.calls.iter().filter(|(m, _)| m == "editMessageText").collect();
    assert_eq!(edits.len(), 1);
    assert_eq!(edits[0].1["message_id"], json!(api.last_id()), "edits the newest notice");
    assert!(edits[0].1["text"].as_str().unwrap().contains("No longer waiting"));
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn a_backlog_is_summarised_not_flooded() {
    let h = home("burst");
    let t = target(1);
    let signals: Vec<Signal> = (0..10).map(|i| signal(&format!("s{i}"), 1, &t, true)).collect();
    let s = snap(vec![t.clone()], signals);
    let mut api = Fake::default();
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    bot.sync(&mut api, &s).unwrap();
    assert_eq!(api.sends().len(), SEND_BURST);
    assert!(api.last_text().contains("8 more waiting"));
    bot.sync(&mut api, &s).unwrap();
    assert_eq!(api.sends().len(), SEND_BURST, "summarised signals are not sent later");
    bot.sync(&mut api, &snap(vec![t.clone()], vec![])).unwrap();
    bot.sync(&mut api, &snap(vec![t.clone()], vec![])).unwrap();
    assert_eq!(api.calls.iter().filter(|(m, _)| m == "editMessageText").count(), SEND_BURST - 1, "only real messages are edited");
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn a_reply_to_a_notice_routes_to_its_live_signal() {
    let h = home("route");
    let t = target(1);
    let s = snap(vec![t.clone()], vec![signal("a", 3, &t, true)]);
    let mut api = Fake::default();
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    bot.sync(&mut api, &s).unwrap();
    let notice = api.last_id();
    let calls = api.calls.len();
    let reply = bot.update(&mut api, &s, &msg(50, "  yes, go ahead ", Some(notice))).unwrap().expect("routed");
    assert_eq!(reply.text, "yes, go ahead");
    assert_eq!(reply.signal, Some(("a".into(), 3)));
    assert_eq!(reply.route, Route { channel: Channel::Telegram, account: ME, message: 50, target: t.clone() });
    assert_eq!(api.calls.len(), calls, "the caller confirms, not the bot");
    assert!(bot.update(&mut api, &s, &msg(50, "yes, go ahead", Some(notice))).unwrap().is_none(), "a redelivered update is ignored");
    // Survives a restart, still one delivery.
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    assert!(bot.update(&mut api, &s, &msg(50, "yes, go ahead", Some(notice))).unwrap().is_none());
    assert!(bot.update(&mut api, &s, &msg(51, "and again", Some(notice))).unwrap().is_some());
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn stale_changed_and_local_only_replies_are_refused() {
    let h = home("stale");
    let t = target(1);
    let mut api = Fake::default();
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    bot.sync(&mut api, &snap(vec![t.clone()], vec![signal("a", 1, &t, true)])).unwrap();
    let old = api.last_id();
    let changed = snap(vec![t.clone()], vec![signal("a", 2, &t, true)]);
    assert!(bot.update(&mut api, &changed, &msg(60, "hi", Some(old))).unwrap().is_none());
    assert_eq!(api.last_text(), text::CHANGED);
    assert!(bot.update(&mut api, &snap(vec![t.clone()], vec![]), &msg(61, "hi", Some(old))).unwrap().is_none());
    assert_eq!(api.last_text(), text::NOT_PENDING);
    let mut respawned = t.clone();
    respawned.spawn = "s9".into();
    assert!(bot.update(&mut api, &snap(vec![respawned], vec![]), &msg(62, "hi", Some(old))).unwrap().is_none());
    assert_eq!(api.last_text(), text::GONE);
    // A permission prompt: notified, never answerable from the phone.
    let local = snap(vec![t.clone()], vec![signal("p", 1, &t, false)]);
    bot.sync(&mut api, &local).unwrap();
    assert!(api.sends().last().unwrap()["text"].as_str().unwrap().contains("Answer on your Mac"));
    let last = api.last_id();
    assert!(bot.update(&mut api, &local, &msg(63, "allow", Some(last))).unwrap().is_none());
    assert_eq!(api.last_text(), text::LOCAL_ONLY);
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn waifu_cards_page_and_route_but_not_to_blocked_waifus() {
    let h = home("cards");
    let targets: Vec<Target> = (1..=7).map(target).collect();
    let s = snap(targets.clone(), vec![]);
    let mut api = Fake::default();
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    assert!(bot.update(&mut api, &s, &msg(70, "/waifus@my_bot", None)).unwrap().is_none());
    assert_eq!(api.sends().len(), PAGE + 1);
    assert_eq!(api.last_text(), "Page 1 of 2. Next: /waifus 2");
    let first_card = 1001;
    bot.update(&mut api, &s, &msg(71, "/waifus 2", None)).unwrap();
    assert_eq!(api.sends().len(), PAGE + 1 + 3);
    assert!(api.sends()[PAGE + 1]["text"].as_str().unwrap().starts_with("Waifu 6"));
    let reply = bot.update(&mut api, &s, &msg(72, "how is it going?", Some(first_card))).unwrap().expect("routed");
    assert_eq!((reply.route.target.terminal.as_str(), reply.signal), ("t1", None));
    // A command is never chat, even as a reply.
    assert!(bot.update(&mut api, &s, &msg(73, "/help", Some(first_card))).unwrap().is_none());
    assert_eq!(api.last_text(), text::HELP);
    let mut blocked = targets.clone();
    blocked[0].state = "blocked".into();
    assert!(bot.update(&mut api, &snap(blocked, vec![]), &msg(74, "hi", Some(first_card))).unwrap().is_none());
    assert_eq!(api.last_text(), text::LOCAL_ONLY);
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn pending_lists_signals_as_replyable_cards() {
    let h = home("pending");
    let t = target(1);
    let mut api = Fake::default();
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    bot.update(&mut api, &snap(vec![t.clone()], vec![]), &msg(80, "/pending", None)).unwrap();
    assert_eq!(api.last_text(), text::NOTHING_PENDING);
    let s = snap(vec![t.clone()], vec![signal("a", 1, &t, true)]);
    bot.update(&mut api, &s, &msg(81, "/pending", None)).unwrap();
    let last = api.last_id();
    let reply = bot.update(&mut api, &s, &msg(82, "sure", Some(last))).unwrap().expect("routed");
    assert_eq!(reply.signal, Some(("a".into(), 1)));
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn only_the_paired_user_in_a_private_chat_is_heard() {
    let h = home("strangers");
    let t = target(1);
    let s = snap(vec![t.clone()], vec![]);
    let mut api = Fake::default();
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    let mut other = msg(90, "/waifus", None);
    other["message"]["from"]["id"] = json!(ME + 1);
    let mut group = msg(91, "/waifus", None);
    group["message"]["chat"]["type"] = json!("group");
    let mut robot = msg(92, "/waifus", None);
    robot["message"]["from"]["is_bot"] = json!(true);
    let mut forwarded = msg(93, "/waifus", None);
    forwarded["message"]["forward_origin"] = json!({"type": "user"});
    let edited = json!({"update_id": 94, "edited_message": msg(94, "/waifus", None)["message"]});
    for u in [other, group, robot, forwarded, edited] {
        assert!(bot.update(&mut api, &s, &u).unwrap().is_none());
    }
    assert!(api.calls.is_empty(), "nothing is answered: {:?}", api.calls);
    // The paired user: no attachments, and plain text needs a reply target.
    let mut photo = msg(95, "", None);
    photo["message"].as_object_mut().unwrap().remove("text");
    bot.update(&mut api, &s, &photo).unwrap();
    assert_eq!(api.last_text(), text::ONLY_TEXT);
    assert!(bot.update(&mut api, &s, &msg(96, "hello?", None)).unwrap().is_none());
    assert_eq!(api.last_text(), text::REPLY_HINT);
    assert!(bot.update(&mut api, &s, &msg(97, "hello?", Some(12345))).unwrap().is_none());
    assert_eq!(api.last_text(), text::UNKNOWN_REPLY);
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn long_answers_are_split_and_each_part_is_replyable() {
    let h = home("respond");
    let t = target(1);
    let s = snap(vec![t.clone()], vec![]);
    let mut api = Fake::default();
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    let para = "word ".repeat(300); // 1500 chars
    let answer = [para.as_str(); 6].join("\n\n");
    let route = Route { channel: Channel::Telegram, account: ME, message: 55, target: t.clone() };
    let response = Response { route, text: answer };
    api.fail_at = Some(1);
    assert!(bot.respond(&mut api, &s, &response).is_err());
    bot.respond(&mut api, &s, &response).unwrap();
    let parts = api.sends();
    assert!(parts.len() >= 3, "{} parts", parts.len());
    for p in &parts {
        let body = p["text"].as_str().unwrap();
        assert!(body.encode_utf16().count() <= 4096 && !body.starts_with(' ') && !body.ends_with(' '));
        assert_eq!(p["reply_parameters"]["message_id"], json!(55));
    }
    assert!(parts[0]["text"].as_str().unwrap().starts_with("Waifu 1"));
    let words: usize = parts.iter().map(|p| p["text"].as_str().unwrap().matches("word").count()).sum();
    assert_eq!(words, 1800, "nothing is lost between parts");
    let second = 1002;
    let reply = bot.update(&mut api, &s, &msg(56, "thanks", Some(second))).unwrap().expect("a part routes back");
    assert_eq!(reply.route.target, t);
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn a_very_long_answer_is_capped() {
    let parts = text::split(&"x".repeat(100_000));
    assert_eq!(parts.len(), 8);
    assert!(parts.last().unwrap().ends_with("The rest is in the app."));
    assert!(parts.iter().all(|p| p.encode_utf16().count() <= 4000));
}

#[test]
fn a_failed_send_is_retried_on_the_next_sync() {
    let h = home("retry");
    let t = target(1);
    let s = snap(vec![t.clone()], vec![signal("a", 1, &t, true)]);
    let mut api = Fake { fail: true, ..Fake::default() };
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    assert!(bot.sync(&mut api, &s).is_err());
    api.fail = false;
    bot.sync(&mut api, &s).unwrap();
    assert_eq!(api.sends().len(), 1);
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn the_state_file_holds_no_message_text() {
    let h = home("private");
    let t = target(1);
    let s = snap(vec![t.clone()], vec![signal("a", 1, &t, true)]);
    let mut api = Fake::default();
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    bot.sync(&mut api, &s).unwrap();
    let last = api.last_id();
    bot.update(&mut api, &s, &msg(5, "my private words", Some(last))).unwrap();
    bot.respond(
        &mut api,
        &s,
        &Response { route: Route { channel: Channel::Telegram, account: ME, message: 5, target: t }, text: "an answer".into() },
    )
    .unwrap();
    let saved = std::fs::read_to_string(store::path(&h, ME, BOT)).unwrap();
    assert!(!saved.contains("question a") && !saved.contains("private words") && !saved.contains("an answer"));
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn revoking_a_project_invalidates_its_cards_and_pending_edits_across_restarts() {
    let h = home("unshare");
    let t = target(1);
    let s = snap(vec![t.clone()], vec![signal("a", 1, &t, true)]);
    let mut api = Fake::default();
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    bot.sync(&mut api, &s).unwrap();
    let old = api.last_id();
    bot.restrict(&Default::default()).unwrap();
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    bot.sync(&mut api, &Snapshot::default()).unwrap();
    bot.sync(&mut api, &Snapshot::default()).unwrap();
    assert!(api.calls.iter().all(|(m, _)| m != "editMessageText"));
    assert!(bot.update(&mut api, &s, &msg(33, "go", Some(old))).unwrap().is_none());
    Bot::forget(&h, ME, BOT).unwrap();
    assert!(!store::path(&h, ME, BOT).exists());
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn a_response_for_another_account_is_refused() {
    let h = home("account");
    let t = target(1);
    let mut api = Fake::default();
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    let r = Response { route: Route { channel: Channel::Telegram, account: ME + 1, message: 5, target: t.clone() }, text: "hi".into() };
    assert!(bot.respond(&mut api, &snap(vec![t], vec![]), &r).is_err());
    assert!(api.calls.is_empty());
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn restored_telegram_routes_and_signal_responses_never_cross_channels() {
    let h = home("channels");
    let t = target(1);
    let s = snap(vec![t.clone()], vec![signal("a", 1, &t, true)]);
    let mut api = Fake::default();
    let mut telegram = Bot::open(&h, ME, BOT).unwrap();
    let mut phone = Bot::signal(&h, ME).unwrap();
    phone.sync(&mut api, &s).unwrap();
    let id = api.last_id();
    let old = serde_json::from_value(json!({"account":ME, "message":100, "target":t})).unwrap();
    let reply = phone.incoming(&mut api, &s, 100, Some("go"), Some(id)).unwrap().unwrap();
    let a = Response { route: old, text: "Telegram only".into() };
    let b = Response { route: reply.route, text: "Signal only".into() };
    api.calls.clear();
    assert!(phone.respond(&mut api, &s, &a).is_err());
    assert!(telegram.respond(&mut api, &s, &b).is_err());
    assert!(api.calls.is_empty());
    phone.respond(&mut api, &s, &b).unwrap();
    telegram.respond(&mut api, &s, &a).unwrap();
    let mut restored = Bot::signal(&h, ME).unwrap();
    assert!(restored.incoming(&mut api, &s, 100, Some("go"), Some(id)).unwrap().is_none());
    let _ = std::fs::remove_dir_all(&h);
}

fn question_ask() -> crate::AskRecord {
    serde_json::from_value(json!({
        "id":"ask-1","ts":10,"spawn":"s1","tool":"request_user_input","codex":{"callId":"abc"},
        "summary":"private summary","detail":"private detail","request":"private tool request","rules":["private rule"],
        "questions":[{"question":"Which Signal setup?","options":[{"label":"Dedicated account"},{"label":"Note to Self"}]}]
    }))
    .unwrap()
}

#[test]
fn forwarding_is_separate_from_permissions_and_shows_only_question_fields() {
    let t = target(1);
    let mut ask = question_ask();
    let hidden = Signal::request(&t, &ask, false);
    assert!(!text::notice(&hidden).contains("Signal setup"));
    let visible = Signal::request(&t, &ask, true);
    let card = text::notice(&visible);
    assert!(card.contains("Which Signal setup?") && card.contains("1. Dedicated account") && card.contains("2. Note to Self"));
    assert!(!card.contains("private"));
    ask.tool = "Read".into();
    ask.codex = None;
    assert!(!text::notice(&Signal::request(&t, &ask, true)).contains("Signal setup"));
    ask.questions = None;
    let card = text::notice(&Signal::request(&t, &ask, true));
    assert!(card.contains("Permission requested") && !card.contains("private"));
}

#[test]
fn a_newly_shared_question_is_sent_and_stays_readable_on_resolution_without_disk_history() {
    let h = home("mobile-question");
    let t = target(1);
    let ask = question_ask();
    let mut api = Fake::default();
    let mut bot = Bot::open(&h, ME, BOT).unwrap();
    let mut s = snap(vec![t.clone()], vec![Signal::request(&t, &ask, false)]);
    bot.sync(&mut api, &s).unwrap();
    let hidden = api.last_id();
    s.questions = true;
    s.signals = vec![Signal::request(&t, &ask, true)];
    bot.sync(&mut api, &s).unwrap();
    assert!(api.last_text().contains("Dedicated account"));
    let visible = api.last_id();
    assert!(bot.update(&mut api, &s, &msg(61, "1", Some(hidden))).unwrap().is_none());
    assert!(!std::fs::read_to_string(store::path(&h, ME, BOT)).unwrap().contains("Dedicated account"));
    s.signals.clear();
    bot.sync(&mut api, &s).unwrap();
    bot.sync(&mut api, &s).unwrap();
    assert!(api.calls.iter().any(|(m, b)| m == "editMessageText"
        && b["message_id"] == visible
        && b["text"].as_str().is_some_and(|s| s.contains("No longer waiting") && s.contains("Which Signal setup?"))));
    assert!(bot.update(&mut api, &s, &msg(62, "1", Some(visible))).unwrap().is_none());
    let _ = std::fs::remove_dir_all(&h);
}

#[test]
fn multi_part_questions_keep_choices_and_bound_the_card_in_utf16() {
    let mut ask = question_ask();
    ask.tool = "AskUserQuestion".into();
    ask.codex = None;
    ask.questions = Some(
        serde_json::from_value(json!([
            {"question":"Which tests?","multiSelect":true,"options":[{"label":"UI","description":"Native smoke tests"},{"label":"Unit"}]},
            {"question":"Why?","options":[]}
        ]))
        .unwrap(),
    );
    let card = text::notice(&Signal::request(&target(1), &ask, true));
    assert!(card.contains("Choose one or more") && card.contains("UI — Native smoke tests") && card.contains("Q2 · Why?"));
    ask.questions.as_mut().unwrap()[1].question = "🙂".repeat(3000);
    let long = text::notice(&Signal::request(&target(1), &ask, true));
    assert!(long.encode_utf16().count() <= 4096 && long.contains("full question on your Mac"));
}
