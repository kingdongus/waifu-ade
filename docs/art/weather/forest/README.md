# Forest Weather & Surface Response

A standalone forest pilot for **calm, local mist and light rain**, all shown on the same mature island at fixed dusk light and zero activity.

- [Compare the three states](previews/index.html)
- [Side-by-side still](previews/comparison.png)
- [Calm animation](previews/calm.gif) · [Mist animation](previews/mist.gif) · [Light rain animation](previews/light_rain.gif)
- [Art direction](docs/vision.md)
- [Developer guidance](docs/developer_guidance.md)
- [Weather profile](weather_profile.json) · [Asset manifest](asset_manifest.json)
- [Rust controller reference](tools/weather_controller.rs)
- [Validation report](docs/validation.json)

The package contains individual effect PNGs, portable scene references, animated studies and implementation guidance. Effect assets are procedural renderer primitives plus two approved veil textures reused from Atmospheric Veils & Depth. No new scenery or character art is generated or changed.

The scene is an offline composition from the Forest Ecosystem Art Overhaul. Its receiving points and depth layers are illustrative proxies. Production terrain projection, material masks, dynamic actor occlusion and live lighting require integration. These are 8-second real-time GIF excerpts; the long-period mist resets when the GIF restarts. The three stills show settled weather states, not an instantaneous transition.

No work-activity dependency, lightning, camera shake or heavy full-screen fog. Forest foliage is static in these previews; optional sway is specified for a later renderer pass.
