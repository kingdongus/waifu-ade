# Dispatch Hall through a dedicated Signal account

## Decision

Link Waifu ADE to a separate Signal account so alerts arrive as incoming messages
on the user's personal phone. Linking a personal account would also give the helper
access to unrelated conversations. A dedicated account costs a second registration
and requires a primary phone for [linking](https://support.signal.org/hc/en-us/articles/360007320551-Linked-Devices).

The Mac launches the unofficial [signal-cli](https://github.com/AsamK/signal-cli)
from a Homebrew location and speaks [JSON-RPC](https://github.com/AsamK/signal-cli/blob/master/man/signal-cli-jsonrpc.5.adoc)
over pipes. This keeps the interface local and avoids a separate listening service.
The helper runs only for setup or an enabled bridge. It uses its own data directory.
Check the helper contract on upgrades. The initial implementation targets 0.14.11.

## Pairing and local data

- The linked device belongs to the dedicated account. The QR code is generated locally
  from the provisioning URI. The URI and pairing command stay out of app logs.
- The first direct sender of the exact five-minute pairing command becomes the owner.
  macOS Keychain binds their Signal account identifier (ACI) to the linked ACI and a
  pairing generation. A different device identity or mismatched binding stops delivery.
  The user checks the confirmation on their personal phone before sharing projects.
- Under Waifu ADE's home, `signal/device/` holds signal-cli's keys and account data.
  `signal/bridge.json` holds preferences, sharing times and the linked account identifier.
  `signal/routes.json` holds message timestamps, project paths, session identities,
  display labels and signal revisions. It contains no message bodies. The chat queue and
  transcripts keep their usual local copies of prompts and answers.
- Disconnect removes the local device and pairing. Also unlink the device on the
  dedicated phone. The existing message history on the phones remains.

## Routing and reliability

Signal and [Telegram](telegram-dispatch.md) share the snapshot, card, reply and queue
logic. Each has a separate worker, account binding, project list, routing history and
answer mailbox. Routes include their service. Existing saved Telegram queues continue
to route to Telegram. A Signal reply must come from the owner, quote the dedicated
account's message, and match its timestamp in the route store. Groups, edits, sync
messages, attachments and self-sends cannot start work. Approvals stay local.

The same queue expiry, final-answer matching and in-memory answer limits apply as
on Telegram. Pausing stops the helper. Messages older than 30 minutes or from before
resume are skipped. Unsharing removes pending delivery and routes for the project.
Already running work can continue. Editing resolved messages is best effort. A stale
card cannot bypass a fresh check of the session and request.

A helper interruption can lose inbound messages already consumed by the device.
Failed sends can repeat after reconnection. If a queue confirmation or answer fails
to arrive, check the desktop chat before repeating work. Keep both the Mac and the
app awake to receive alerts.

## Verification

Build with `--features selftest`. Run `python3 scripts/smoke-signal.py --output /tmp/signal-shots`
and `python3 scripts/smoke-telegram.py --output /tmp/telegram-shots`. The Signal fixture
uses an isolated child process, simulated identities and a test binding outside Keychain.
For the live check, follow the [setup guide](../RUST-MANUAL.md#dispatch-hall-on-signal),
verify the pairing confirmation and use a harmless reply to a waifu card. Check the
answer arrives on the personal phone and the other bridge stays quiet.
