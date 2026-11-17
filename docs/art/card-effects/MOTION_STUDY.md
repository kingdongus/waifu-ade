# Party card motion — four-state comparison

Open `previews/index.html` in a browser. It works directly from disk with no build, server or network dependency.

Four copies of the same card make the effect differences easy to judge:

- Normal: original quiet stone.
- Hovered: ivory light on the outer frame, nameplate and portrait surround.
- Uber: continuous crimson seam, underlight, slow four-second pulse and rising side embers.
- Uber + hovered: ivory light over crimson, with extra embers.

Comparison mode holds the two hover states on. Enable **Live hover & keyboard focus** to test the same treatment on any card. Tab into a card or its buttons. Pause freezes the motion; reduced motion removes particles and pulsing while retaining steady state indicators. The portrait selector switches all four copies between original Cthuga and Miso artwork. Values are identical illustrative data, not live game state. Rest/Dismiss are inert preview controls.

## Visual tuning in this study

The cards do not translate, scale or move. The overlay never intercepts pointer events. Particles travel outside the side edges, not across names, stats or actions. Each Uber card uses 16 continuously looping particles; hover fades in 10 more. Lifetimes range from 2.2–3.3 seconds, travel 60–125 logical pixels upward, and use deterministic phases. The slow pulse changes crimson brightness by only 18% peak-to-peak. Hover settles over approximately 140ms; reduced motion makes it immediate.

Canvas bleed is 24px around each card, with 28px gaps in the comparison. A production implementation must respect scroll clipping, neighboring cards, foreground dialogs and a global visible-particle budget. This is a visual study for approval, not a production renderer patch. It doesn't change Uber logic or system sleep prevention.

## Files

- `previews/index.html`, `motion.css`, `motion.js`: the executable comparison.
- `previews/cards.css`: existing refined card styling.
- `assets/`: exact copies of the refined card materials and original portrait samples.
- `previews/comparison_browser.jpg`: final four-state browser capture.
- `previews/reduced_miso_browser.jpg`: steady-light variant with another portrait.

Browser-checked comparison/live modes, keyboard focus, alternate portrait, reduced motion, and pause/resume. Source syntax and local asset dependencies checked. No app integration or real gameplay action was performed.
