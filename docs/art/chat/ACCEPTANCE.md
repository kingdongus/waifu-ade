# Chat acceptance checklist

- Wide avatars measure132px transcript/78px header; narrow36/40. Text remains16px in both. Latest user sizing overrides concept v2.
- Frame corners remain crisp and quiet; no texture or effects behind text; portrait/gutter never overlaps prose or code.
- At960,720,460,320 widths: no page horizontal overflow; code alone scrolls; context truncates; all utility/window actions remain accessible.
- Long messages, long names, code, attachments and multiple pinned entries fit. No fixed blank message heights.
- Stream at bottom follows smoothly; scroll up/selection stops following; New messages returns to bottom. Composer growth/resize preserves expected scroll anchor.
- Keyboard reaches all controls; pinned dialog Escape returns focus; pin toggling doesn't jump transcript. Touch actions aren't hover-only.
- Idle Send and working Queue/Stop reflect capabilities. Empty/whitespace draft without attachment doesn't submit; IME Enter doesn't submit; Shift+Enter inserts newline.
- Sending twice or retrying after timeout doesn't create duplicate messages. Failed send preserves draft and attachments. App reconnect doesn't auto-submit silently.
- Stop acknowledged/pending/failure states are handled; queue survives Stop; queued edits/removals and ordering are tested against actual backend.
- Missing vitals show unknown; provider/context/status remain readable; all app actions route to current actor/session.
- Uber doesn't animate the transcript; toggle failure restores authoritative state; global sleep logic still counts all eligible actors.
- Image upload failure/removal/retry works; limits come from backend; temporary URLs/resources are released.
- Reduced motion, zoom, keyboard, screen-reader and native-window behavior checked in the actual app before release.
- Demo toolbar, fake conversation and review-only queue do not ship as production behavior.
