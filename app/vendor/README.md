# GPUI world-lighting extension

These are gpui-pre and gpui-pre-apple **0.3.12**, from the crates.io source
distribution (upstream Zed revision d2a4fb6ded7c470be25d1541281da3882495b65b).
They retain their Apache-2.0 license. They are upstream code, not AI-generated
project code. Cargo's patch table keeps every dependency on the same GPUI types.

Local changes opt images into world illumination, carry a per-scene lightmap
description, and add a reusable Metal lightmap pass. Ordinary GPUI images and
text remain unlit. Metal shader bindings read the adjacent patched GPUI sources
instead of a second bundled schema. No other UI rendering behavior is changed.
The light pass bins sources into 32×32 map tiles in the vertex shader, keeping
the stable accumulation order. Local fields use projected elliptical falloff and
a 1.4 per-channel local-gain cap, independently of ambient. `WorldLight.color[3]`
carries the Y/radius ratio without increasing the 32-byte light record. `lightmap-proof` verifies
native pixels against the full light loop at all mask-word boundaries and
25/50/100% resolution; `lighting-proof` checks actual world/UI captures.

`Window::with_element_opacity` is public (it was crate-private): the Hub paints many sprites
from one element and fades some of them. Its behaviour is unchanged.

When upgrading GPUI, reapply these small hooks and rerun the native lighting,
camera, hit-testing, retained-scene, chat and menu smoke checks. The public API
is backend-neutral; the lighting shader currently targets macOS/iOS Metal.

The background pass adds `paint_background_image` and `WorldBackground` to the
same image pipeline. Source alpha is tinted without world illumination; explicit
nearest sampling preserves distant pixel silhouettes and linear sampling keeps
finite veils smooth. Up to 64 unioned exclusion rectangles (plus their previous
positions for a 450 ms release) suppress only background sprites. Coordinates are
physical window pixels. Sprite material values 2/3 select these paths; ordinary
images (0), world-lit images (1), and text retain their previous behavior.
`PolychromeSprite` gains a 16-byte tint and fragment buffer 5 carries the bounded
mask; regenerate the Metal bindings when upgrading either vendored crate.

Idle illumination adds `RenderImage::with_world_radiance` (material 4). Its atlas
allocation contains albedo above linear radiance/2; `paint_image` exposes only
the albedo half and carries the original half-height for the second sample.
The Metal shader adds radiance after ambient/local-light multiplication and
before sRGB conversion. Masks do not change UI images or their blend path.
`idle-material-proof` checks the exact result and clipped atlas coordinates,
including an adjacent unlit image. Packed material images are used only through
explicitly sized world drawing, not intrinsic-size UI layout.

Exceptional skies add two zero-default material vectors to `PolychromeSprite`, exposed through `paint_sky_image`: finite transmission/vertical-fade windows and a procedural aurora. Static moon and cloud-rim textures are cached by the Hub. Ordinary UI/world sprites retain zero vectors and their existing shader paths. This changes the Rust/Metal sprite ABI together; rebuild the native renderer when updating either side.
