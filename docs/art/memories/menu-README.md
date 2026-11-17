# Memories menu — approved concept handover

[Browse the concepts and icon sizes](index.html). Approved states: [actor roster + memory list](references/roster.png) and [memory detail](references/detail.png). These raster mockups define visual direction; text and portraits must remain real UI components in production.

The menu uses the existing light stone materials. Keep a persistent actor roster on the left and swap the right pane between that actor's memory list and a selected memory's detail. No third column, no collections, no key-item artwork assigned to individual memories.

Read [implementation spec](IMPLEMENTATION.md) and [shared icon rules](../docs/MEMORY_ICON.md). Layout values and state rules are in layout_profile.json; example records are in example_data.json. Counts, dates, portraits and text in the concept are illustrative. Reuse actual actor portraits and stored memory data.

This folder provides concepts, reusable materials and implementation contracts. It does not implement the memory backend or a live memory browser. The separate Rootmind animation preview remains runnable.
