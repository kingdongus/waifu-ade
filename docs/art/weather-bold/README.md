# Weather and surface response revision 2

A bolder weather direction for all 14 island biomes: distinct moving mist banks, brighter and denser events, larger particles, and clearer impacts. This revision replaces the conservative visual tuning in the forest pilot and the thirteen subsequent weather packages. The revised gallery was reviewed and accepted as a stronger direction on 15 November 2026.

## Start here

1. [Compare Original and Bold animations](previews/index.html): select a biome and art direction; all three states play side by side. Open locally in a browser, or serve this directory over HTTP.
2. [Art direction and changes](docs/vision.md)
3. [Migration and renderer integration](docs/developer_guidance.md)
4. [Acceptance and validation](docs/acceptance.md) · [Recorded checks](docs/validation.json)
5. [Biome index](biomes.json) · [Replacement map](replacement_map.json) · [Shared integration contract](integration_contract.json)

Each directory in `biomes/` includes white runtime effect masks, an asset manifest with dimensions and pivots, a complete revision-2 weather profile, Bold stills/GIFs, Original comparison stills/GIFs, and portable scene references. Import `assets/` and the two manifests. `references/` and `previews/` are review/rebuild material, not production scenery or masks for live actors.

The original mask IDs and bytes are retained. The change is in tint, draw scale, opacity, count, motion, and surface-effect presentation. Copying only the PNGs will not produce the new appearance. Calm previews are retained exactly from revision 1.

## Delivery boundary

This is an art and developer handoff, not an integrated application change. The Swift renderer reproduces the approved Bold veil/event studies. The dependency-free Rust controller demonstrates stable scheduling, gradual material response, and per-island budgets. Production depth, actual receiver hits, local emitter sockets, lighting, actor masks, and shared budgets still require engine integration.

The gallery intentionally autoplays GIFs for comparison. It is not the accessibility behavior to ship. The application must preserve reduced-motion and weather-off controls.

## Reproduce and verify

Requirements: Python 3, ImageMagick 7 (`magick`), macOS Swift/AppKit for rebuilding, and Rust for controller tests. No third-party Python packages are required.

From this directory:

```sh
python3 tools/rebuild.py --biome forest
python3 tools/validate.py
rustc --test tools/weather_controller.rs -o /private/tmp/bold-weather-tests
/private/tmp/bold-weather-tests
```

Omit `--biome` to rebuild all 28 Bold veil/event GIFs and stills. Calm and Original previews are preserved comparison inputs. Regenerated GIF bytes may vary by macOS encoder version; refresh checksums only after review. The archive excludes compiler binaries, caches, and development frame dumps. `SHA256SUMS.txt` covers all packaged files except itself.
