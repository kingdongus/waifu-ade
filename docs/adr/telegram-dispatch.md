# A private Telegram chat for Dispatch Hall

## Decision

Waifu ADE runs a single outbound [Bot API poller](https://core.telegram.org/bots/api#getupdates) on the Mac.
The user creates a dedicated bot and pairs one private account. This avoids exposing an inbound
port, running a relay, or giving each waifu a credential. It also means the Mac must be awake
with Waifu ADE running. A second client for the same bot would compete for updates.

The Workshop stores the token and paired owner together in macOS Keychain. A random single-use
code expires after five minutes. Only the exact command from a private chat whose sender owns
that chat can pair. The user chooses each project after pairing. Telegram is a cloud service,
so the Workshop states what leaves the Mac before asking the user to share anything.

## Routing

The UI builds a view of eligible sessions and signals. The worker keeps message IDs, session
identities, display labels and signal revisions under `telegram/` in Waifu ADE's home. It saves
the bot ID, settings, project sharing times and update offset in `telegram.json`. This lets a
reply survive restarting the app and distinguishes a replaced session or changed request from
the one shown on the phone. A missing signal must stay absent for two polls before the bot
edits the notice. This avoids flashing a false resolution during reconnects.

Only plain text sent in reply to a known message can enter a chat. The UI checks the live
session again and uses the existing chat queue. It checks access and open requests again
at delivery. Pausing, disconnecting or unsharing cancels pending delivery and answer tracking
for affected projects. Work already started by a waifu can continue. There is no remote
action for approving a permission, reviewing a submission or answering a harness question.

## Question previews

Telegram and Signal each have a separate opt-in for structured Codex and Claude questions.
Notice previews do not grant it. Only question text, choice labels and choice descriptions
are forwarded. Permissions remain generic. A newly shared question gets its own card so
a waiting request can be read immediately. A resolved card can keep the question below
its status while the bridge still holds it in memory. Routing history omits that text.
Long questions are shortened with a pointer to the full prompt on the Mac.

## Failure modes

- Acknowledge the update locally before enqueueing. A crash in this interval can lose a prompt.
  Replaying it could start the same work twice. Check the Mac if a queue confirmation is missing.
- Updates older than 30 minutes and updates sent while paused are skipped. Unsent prompts in
  the saved chat queue expire after 30 minutes.
- A sent prompt is matched against the first new user message in that session. Only the final
  answer to an unambiguous turn goes back. Answer tracking lives in memory for up to six hours.
  Restarting the app or losing the session can leave the answer available only on the Mac.
- Long answers are split into up to eight messages. Delivery can repeat a message if the network
  fails after Telegram accepts it and before the app receives the message ID.

## Offline verification

Build the app with `--features selftest` and run `python3 scripts/smoke-telegram.py --output /tmp/telegram-shots`.
It runs the native app with isolated directories, a simulated core and a file-backed bot.
The fixture bypasses Keychain and HTTP. Pairing a real bot is a separate manual check.
