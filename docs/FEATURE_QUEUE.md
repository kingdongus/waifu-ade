# Feature queue

No pending items from the current queue.

## Completed

- System-clock time sync: Workshop → Light & atmosphere → Time of day. Local timezone, smooth dawn/dusk and clock-change transitions; choosing a preset returns to manual time. Weather and sky schedules stay independent.
- Chat header: actions stay inline above 540 logical pixels, with smaller portrait/type retained below 720. Verified with Wojak Kujo & Pepe Platinum and narrow chat layouts.
- Waifudex icon: imported the new portrait medallion from `ui/hearth_waifudex`, including normal/hover states at 28/32 pixels and both densities. Header, toolbar, keyboard focus and fallback menu access use the new artwork; Party retains its own icon.
- Missing cliff coverage beneath recessed ledges: satellite rasters extrude every exposed top interval while preserving terrain seeds and navigation. See [terrain notes](RUST-SATELLITE-TERRAIN.md#recessed-cliff-faces).

Validation: six lighting tests, two settings tests, native clock captures at 00:00/07:00/12:00/19:00, saved sync/manual transitions, chat widths and long-name header, and Waifudex toolbar/focus checks passed. Local evidence: `/tmp/clock-tests.log`, `/tmp/clock-settings-tests.log`, `/tmp/queue-ui`, `/tmp/queue-final-ui`, `/tmp/queue-controls`.
