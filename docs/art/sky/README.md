# Hub sky cycles

Cloud seas, passing shadows, and warm clearings bring shared atmospheric motion to the Hearth and surrounding void. This handoff packages the reviewed whole-Hearth composition and its complete cycle settings using existing assets. The direction was reviewed and accepted for handoff on 15 November 2026.

## Start here

1. [Animated preview](previews/index.html): open in a browser; pause, scrub, select a phase, or disable Sky cycle for the original composition.
2. [Art direction](docs/vision.md)
3. [Developer integration and migration](docs/developer_guidance.md)
4. [Acceptance checks](docs/acceptance.md) · [Validation results](docs/validation.json)
5. [Cycle profile](sky_profile.json) · [Asset manifest](asset_manifest.json) · [Integration map](replacement_map.json)

The 90-second study defaults to 3.75× playback, showing one cycle in 24 seconds. Select 1× to see the study pace. Neither speed constitutes an approved production cadence; map the normalized cycle to a configurable world duration.

## Delivery contents

- `assets/`: six reused coverage textures; five are active in the new sky cycle. The manifest identifies the unused legacy ribbon separately.
- `sky_profile.json`: phase envelopes, cloud instances, colors, opacities, drift, shadow geometry, clearing light, and draw order.
- `previews/`: self-contained interactive animation and a captured clearing view. Animation runs directly from `sky.js`; no video build is required.
- `references/`: five unchanged composition layers, original layout, provenance, and the exact reviewed renderer before asset-path relocation.
- `tools/`: dependency-free Rust cycle sampler and a read-only package validator.
- `SHA256SUMS.txt`: hashes for every packaged file except itself.

Import coverage textures and profile values into the existing atmosphere/lighting systems. Do not import the flattened Hearth layer as runtime scenery or the browser's bright-pixel heuristic as an emission mask. No new raster artwork, hub precipitation, local weather scheduling, gameplay, or application code is included.

The reviewed composition contains the Hearth and distant ruins, not a live multi-island layout. Its shared atmosphere should extend across the hub, but live satellite placement, occlusion, lighting, and multi-island performance require engine acceptance.

## Reproduce and verify

Open `previews/index.html` directly in a browser, or serve this package directory using a local HTTP server. All image and script dependencies are bundled; no CDN or account is needed. The package renderer differs from the reviewed renderer only in image URL locations.

Validation requires Python 3 and ImageMagick 7. Controller tests require Rust:

```sh
python3 tools/validate.py
rustc --test tools/sky_controller.rs -o /private/tmp/hub-sky-tests
/private/tmp/hub-sky-tests
```

Validation is read-only. After intentional edits and review, regenerate checksums before redistribution. The ZIP excludes build binaries and caches.
