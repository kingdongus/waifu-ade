# Abyssal Seafloor Weather & Surface Response

Standalone developer handoff. Slow submerged-current language: particles travel horizontally with gentle vertical oscillation; no rain or bubbles implying a waterline.

Open [the comparison](previews/index.html) for stills and opt-in animated previews, or [the contact sheet](previews/comparison.png). All three states use the same mature composition, fixed dusk lighting and zero activity. Weather is environmental, independent of workload.

- [Art direction](docs/vision.md)
- [Implementation guidance](docs/developer_guidance.md)
- [Weather settings](weather_profile.json)
- [Individual effect PNG manifest](asset_manifest.json)
- [Rust reference controller](tools/weather_controller.rs)
- [Validation](docs/validation.json)

States: Calm → Current Haze → Marine Snow. These are alternative settled conditions, not a mandatory linear progression.

Assets are individual white coverage masks for runtime tint #71868A. FX canvases deliberately keep registration borders; unlike bottom-anchored clutter, trimming them would change animation registration. Copied scenery lives under references and is included solely to reproduce the comparison. No sheets, new enemies or workers.

This is an offline art study, not a live-engine change. Terrain is the prior clutter study's schematic ground, not the procedural terrain implementation. Local emitter and surface probes illustrate placement rules; developers must replace them with actual geometry, sockets and materials. Existing scene lighting must remain intact. GIFs are 8-second excerpts, not seamless 48-second veil loops.

Rebuild on macOS with Python 3, ImageMagick 7 and Swift/AppKit: run `python3 tools/build_weather.py` from any directory. No third-party Python libraries are needed. The Arial path in the tool may need adjustment on other machines. These are preview dependencies, not Rust application dependencies.
