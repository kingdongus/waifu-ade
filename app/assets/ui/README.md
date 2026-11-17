# Hearth RPG UI

Imported unchanged from the art team's `Hearth_RPG_UI_P0_Quest_Journal_V2` pack.
The original handoff and QA report are in `docs/art/quest-journal`.

The Rust renderer repeats the 16px edge cells over separate surface textures,
then caches the chrome at device resolution using nearest-neighbour sampling.
Text and controls remain native. The asset manifest is checked by Rust tests;
the app bundle includes this directory automatically.

Journal V2 is the first consumer. The shared window, panel, card, button, tab
and status-icon skins are ready for the other menus. Reference icons are kept
for provenance; the journal continues to use the existing menu icon.
