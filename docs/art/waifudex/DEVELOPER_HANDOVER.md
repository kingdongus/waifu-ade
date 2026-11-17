# Cards, detail and dispatch implementation

## Collection
Use the existing Waifudex window and its light stone material system. Header: existing Party/Waifudex icon and “Waifudex”. Toolbar: actual registry count, name search and All/Favorites/Deployed filters. Filters combine with search; show visible and total counts when filtering. At desktop widths use an adaptive grid with a suggested 260px minimum card width and 16px gutters. Long names wrap, cards grow as necessary, and no control is clipped. At small window widths use one column.

Each card consists of a compact nameplate, square portrait, miniature sprite ledge in the lower-right corner of the portrait, a two-column Defeated/Quests record, current-session count with a quiet Random spawn checkbox, then Dispatch… and a smaller Memories action. Remove the former empty footer. The miniature stage is decorative and does not intercept the portrait click.

Clicking name or portrait opens the profile. Favorite is a separate labeled toggle with persistent user preference. Dispatch and Memories are separate buttons; do not nest interactive elements inside a clickable whole card. Random spawn only changes eligibility for automatic/random selection; it never starts, stops or moves a session and never disables deliberate Dispatch. Use a checkbox with an accessible actor-specific label rather than relying on its color.

Card hover/focus uses the established ivory edge and subtle light, not Uber crimson. Hover/focus animates only that card's walking sprite. Other cards show a still frame. Keep portraits stationary. Character accent color appears in name and stage underlight; do not invent rarity, class or power values. Preserve the actual artwork and the common material palette.

## Profile
Open a single profile view with the character name, portrait on the left and sprite stage on the right. The executable preview uses a modal; the native app may retain its established profile container. Use a visible close control and restore focus to the opening card on close. On narrow windows stack the portrait and stage, preserving labels and controls.

Stage controls: previous-facing / next-facing and Idle / Walk. Follow the atlas direction names rather than calling mirrored frames rotations. Idle uses a real idle atlas when the registry provides one; otherwise use the first walking frame. The preview explicitly labels this still-frame fallback. Field record: Defeated, Quests, Projects, Memories. Follow with a short biography/personality description only if stored; the sample biographies are illustrative.

Current sessions appear as project/branch rows with Jump to actions. These represent currently present sessions, not lifetime deployments. Profile footer keeps Memories and Dispatch… available. Previous/Next profiles navigate the current filtered/sorted collection snapshot; disable at boundaries and preserve the grid's filters and scroll on return. Do not jump between unrelated filtered lists when fresh data arrives.

## Data semantics
Use stable character IDs from the playable-character registry. A character definition, memory owner and active session are different identities: resolve the memory-owner actorId through the app's existing mapping; do not assume a session ID or display name identifies the brain. The demo uses character IDs as its actor keys for simplicity. Dispatch creates a session using a chosen character definition and the existing persona/memory ownership policy.

Defeated and Quests are lifetime recorded counts for the character, aggregated from actual events and deduplicated by stable event ID. Decide attribution for shared kills/completions in the existing game logic; the UI must not invent attribution. Projects is a distinct recorded project count, not a current session count. Memories comes from that character's mapped personal-memory owner. Never infer kills from session completion or invent old history.

Unknown/not collected = null → “Not tracked” (or “Not tracked yet” in expanded detail). A known zero remains 0. Loading, unavailable and failed are separate states; do not turn them into zero. Counts need clear source timestamps or refresh behavior in the integration. Statistics are supporting context, not permission or eligibility checks. The data_contract.json documents representative fields without prescribing a new backend schema.

## Dispatch flow
Dispatch… opens a destination picker that names the character. Choose a project, then a valid branch/workspace within that project. The primary button names the project (“Dispatch to herdr-companions”); the selected branch remains visible immediately above. Explicit explanation: “Dispatch starts a new session. It does not move or stop existing sessions.” Cancel/Escape closes without side effects.

Before submitting, resolve projects/branches by stable IDs and revalidate their existence/availability. Changing the project resets the branch to a valid choice and clears “Start another session” consent. Do not carry a stale branch from the previous project. If there are no projects or no valid branches, disable submission and show the relevant empty state with a route back to normal project management. Branch creation is not part of this picker.

If the selected character already has an active session in the exact project+branch/workspace destination, list matching sessions with Jump to. Disable the create action until the user explicitly chooses “Start another session here”, if the app supports parallel sessions. If parallel sessions are unsupported, omit that checkbox and keep Jump to as the route. Existing sessions on a different branch/project do not automatically block a new one. This must not silently move or restart an existing session.

On submit, snapshot the character/project/branch IDs and explicit duplicate intent. Show Dispatching…, disable editable destination and submission controls, and prevent duplicate requests. Use a server-side idempotency key and authoritative duplicate/eligibility check so concurrent requests and retries cannot create unintended duplicates. Refresh the conflict UI if the server reports a new existing session. The preview has only an in-memory pending guard; it is not a backend concurrency implementation.

Success: close the picker, announce the actual returned project/branch/session, update current-session displays, and expose the new session through the app's usual navigation. Failure: keep character and destination, display a readable error, restore focus to Retry/Dispatch, and allow cancel. Retry must reuse the request identity if the prior outcome is uncertain; reconcile with the service rather than blindly creating another session. Provide a bounded pending/error path for unreachable services. Avoid announcing success until the backend confirms it.

The preview offers Normal, Service failure and No projects scenarios in an OUTSIDE-PRODUCT review strip. Its500 ms wait and synthetic session IDs are for demonstration. Remove those controls/data in production.

## Memories and other navigation
Use the same `memories` brain/root icon already established across the app. Cards and profile pass the resolved memory-owner actorId to Memories. Header/general Memories entry points remain unscoped. The preview reports the intended action in its notice rather than opening another fake browser. Jump to uses the existing session navigation action. Waifudex Dispatch is session creation; it must not open Dispatch Hall messaging.

## Materials and dimensions
asset_manifest.json and ui_assets.json provide source slices and drawn-border dimensions. Do not scale corners with the whole card. Match card_shell/nameplate/portrait_surround/card_action skins from the refined Party package. Use normal alpha and preserve transparent portrait surrounds. The HTML uses the2× assets at logical sizes, stretching only nine-slice centers/edges. Do not stretch a sprite/portrait to fill a non-square box. UI text stays live and selectable where appropriate.

The preview starts with a 260px minimum card, square portrait, 52px minimum nameplate, 12px record labels, 15px values and 44px minimum Dispatch control. Use the app's existing typography/scale preferences. A dense card should never shrink below readable text or hit targets simply to force a fourth column.

## Accessibility and lifecycle
Use real buttons/checkboxes with actor-specific accessible names, visible keyboard focus and semantic pressed/selected states. Hover/focus may animate but must not be required to discover actions. Portrait artwork beside a character name is decorative; the stage has a text label describing character, direction and playback. Detail and dispatch dialogs trap focus; Escape returns it to the correct originating control. Opening dispatch from profile must restore focus inside that still-open profile, not behind it.

Reduced motion freezes sprites on frame 0 while preserving direction changes and every action. Pause hidden windows, stop offscreen sprite work and avoid playing all 100 characters continuously. The reference shares an image cache, checks visible miniature canvases and runs a clock only for the active hover/profile walk. A native implementation should use the registry's animation renderer, visibility culling and batched atlas draws. No production performance benchmark is claimed.

Use existing safe text rendering for descriptions and service errors. Long names/project names must wrap safely. Preserve actor/character selection while loading and ignore stale async responses after switching characters. Missing artwork uses a labeled placeholder; loading should not obscure dispatch state or fabricate a portrait.
