# Creation and third-party notices

The project's custom code, character descriptions, portraits, walking sprites,
biome scenery, and UI artwork were generated with AI tools and iterated under
human direction. The project owner has identified these as AI-generated work.
This statement describes the creation process; it is not an independent audit
of training data or a claim of affiliation with depicted characters.

The biome undersides and sky visitors combine PixelLab artwork with existing
Waifu ADE scenery and custom animation.

Eight Fantasy Essentials icons (attention marker, question, speech bubble, quest scroll,
treasure chart, experience star, coin stack and money bag) and the messenger owl and
ambient dove, hare, pika, jerboa, tortoise, marsh wisp and sky lantern (from the Helos
Survivors critter sheets at revision `126fc7dbdcab`) are the project owner's own artwork
from their other projects, offered here under the same license. The ambient frames are
arranged for Waifu ADE's three-row animation layout.

The project is offered under the [MIT license](LICENSE), including its generated
artwork to the extent the contributors can license it. Existing third-party
notices remain applicable:

- The bundled Jersey 15, DotGothic16, Pixelify Sans, and Rubik Microbe fonts are
  third-party Google Fonts releases under SIL Open Font License 1.1. Their
  original notices are preserved in [the fonts directory](app/assets/fonts/README.md).
- PxPlus IBM VGA 8x16 is named as the chat's default font; its font file is not
  bundled here, and a Mac without it shows the system font.
- `app/crates/hc-client/schema/hc-0.1.19.openrpc.json` is herdr-core's protocol
  description (`schema/released.openrpc.json` at 0.1.19), unchanged, under Apache-2.0;
  its license is beside it. herdr-core itself is not included: it is installed separately
  from [its repository](https://github.com/herdrdev/herdr-core).
- Node.js development dependencies retain their own licenses. `node_modules`
  is not included in the repository or source release.
- `app/vendor/gpui-pre` and `app/vendor/gpui-pre-apple` contain GPUI 0.3.12
  upstream code under Apache-2.0, with a local world-lighting extension. Their
  original licensing is preserved; this code is not covered by the AI-generation
  statement above. Other Rust dependencies retain their respective licenses.

Herdr, Claude Code, Codex, OpenCode, Google Antigravity, and character/franchise names remain associated with
their respective owners. This is an independent community project. The project
license does not grant third-party trademark or character rights.
