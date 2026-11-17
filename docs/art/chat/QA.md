# Validation record — 2026-11-15

Browser-reviewed through a local preview server at960×1000,720×1000,460×1000 and320×850. Original wide portraits measured84px transcript and78px header; narrow36/40. Body text measured16px. All loaded images reported valid dimensions. No document horizontal overflow at tested widths after the minimum-width control fix. The comparison screenshot shows independent960px and460px frames.

Interaction checks: queued draft clears only after simulated acknowledgement; empty Queue disables; simulated send failure shows error and retains editable draft; disconnected Send disables. Pinned dialog closes on Escape and restores focus to Pinned; unpin updates count. Scrolling history with PageUp then appending a demo incoming message preserved scrollTop0 and displayed1 new message; clicking it returned to latest. Long context remained truncated without layout overflow. No app actions or real messages were sent.

Pure model tests cover capability gating, whitespace/attachment submission, duplicate-pending guard, IME/Shift+Enter handling, acknowledgement clearing, failure preservation and selection-aware bottom-follow threshold. Asset/ZIP validation checks portrait densities, final tokens, PNG readability/dimensions, JavaScript syntax, local HTML links and SHA-256 hashes.

One browser console entry reported a MutationObserver error without a source URL; this package uses ResizeObserver and contains no MutationObserver call. The reported interactions and screenshots completed successfully; no clean-console claim is made. Recheck within the native app's actual host.

Not tested here: real streaming transport/cancellation, persistent drafts or pins, upload/network failures, production queue management, screen-reader certification, touch hardware or long-history performance. Those are explicitly application integration responsibilities. Reduced motion disables the exterior Uber particles while preserving the static wine-red frame; production must also honor its own transition preferences. Preview file attachments stay local and use sample limits.

Final screenshot artifacts: wide.png, narrow.png and comparison.png. Concept v2 retains earlier smaller-avatar art; tokens and final screenshots reflect the user's latest additional48px enlargement request. All content is fictional.

Latest revision: wide transcript portraits measured132px; header is126px. Verified outgoing bubble and You label right edges match in both wide and narrow views. Narrow portraits retain36/40px. Refreshed all three screenshots. Prior interaction checks remain applicable; this revision changes layout/assets only.

Final header correction: browser measurement confirms78px wide header and132px conversation portraits. Narrow40/36 remains unchanged. Updated wide and comparison screenshots and rebuilt archive.

Uber-frame revision: checked active toggle, inactive particle hiding, reduced-effects particle hiding, eight fixed emitters, pointer-events:none and320px width without horizontal overflow. Rebuilt screenshots show active wine frame.

Particle-density revision: confirmed64 particle elements in browser (previously8), with shorter staggered cycles and unchanged exterior bounds. Refreshed all screenshots.

Randomized-particle revision: pure sampler tested4000 spawns for bounded independent widths, speeds and lifetimes; expiry, linear velocity and exterior fade passed. Browser observed64 distinct widths in64 emitters, visible moving droplets, and reduced-effects hiding. comparison.png refreshed; wide/narrow PNGs remain layout references from the prior density pass.

Final handover audit: effects_profile.json now includes frame slicing/tint/shadows, particle ranges, emitter coordinates, opacity envelopes, boundary formulas, random seed algorithm, clock clamp, pause/resume and teardown requirements. No visual behavior changed in this audit. Packaging reruns particle/composer tests, JavaScript syntax checks, asset dimensions, local HTML links, ZIP integrity and all archived SHA-256 checksums.
