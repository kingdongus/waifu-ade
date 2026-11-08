# Portrait art

Your portraits live here, one folder per character (the roster id from
`src/roster/characters.ts`):

```
art/portraits/<character>/
  idle.png      waiting for you                       required
  working.png   the agent is busy                     required
  blocked.png   it needs your approval                required
  done.png      a message arrived / the turn is over  required
  error.png     something failed                      required
  talk.png      mouth open: flaps while a box types   optional
  blink.png     eyes closed: now and then when idle   optional
```

Bring them in with `waifu art import <dir>` (it checks and copies them
here, then rebuilds), or copy them here by hand and run `npm run sprites`.
Then `waifu install` updates the Herdr mod. A character without a folder
here uses the procedural faces from `art/portrait.ts`.

What works best:

- One canvas size for all of a character's files, with the head in the same
  place, so only the face changes between expressions. Square is easiest.
- PNG with a transparent or plain background.
- Pixel art at its native size (64×64, 96×96, …) or saved upscaled by a
  whole factor: it is scaled with hard edges to fit 384×384. Smooth
  illustrations are resampled to 384×384; give them at least that.

The mod shows portraits at 192 px (`portrait_px` in the mod's
settings.json), which is exactly 1:1 on a 2x display.

## Current roster sources

The eleven `ch_*` Downloads sets were copied here without modifying their
original PNGs. `ch_the_archivist` maps to `the-archivist`, and `ch_joseph`
to `joseph`. Soleil uses the primary warm set, not the bonus dark set.
Numbered source frames map as follows: 01 → idle, 02 → working,
03 worried/waiting → blocked, 04 happy → done, 05 devastated → error,
06 idle talking → talk, 07 idle blink → blink.

These are 256×256 illustrations, resampled for the two display sizes.
Blink frames can contain small pose changes; they are not guaranteed to
align pixel for pixel with idle.

Blink frames were replaced on 7 Nov 2026 from Downloads/
`all_cast_blinks_v2_replacements_only`, matched by character name.
Vesper maps to `the-archivist`; Soleil uses the primary warm version.
The extra Elara set is not part of the current roster.


The four additions use these Downloads folders, copied without changing the
source PNGs, with the same seven-state mapping above:

- Gonku: `gonku_portraits_256` (`02_working_hair_transformation.png` → working).
- Gilgamesh: `Gilgamesh_v2_portraits_256` (the v2 individual frames).
- Maurice: `maurice_portraits_256`.
- Pepe: `pepe_conversation_portraits_complete_256`.

Shrenk remains shelved and has no active roster entry or portrait import.

The five new arrivals use these `Downloads/assets` folders, copied unchanged
with the same seven-state mapping:

- Gigachad: `Gigachad_Colossus_FIXED_256px_new`.
- Shrenka: `shrenka_anime_complete_256/shrenka` (distinct from shelved Shrenk).
- Monke: `monke_portraits_256`.
- Boggi: `boggi_hair_in_frame_256/boggi`.
- Ugandan Knuckles: `ugandan_knuckles_complete_256/ugandan_knuckles`,
  imported under the stable id `ugandan-knuckles`.

On 8 Nov 2026, all seven frames for the 11 active original characters were
replaced from `Downloads/assets/Original_Cast_QA_Remastered_256`. This supersedes
the original imports and earlier blink replacements. The source PNGs are copied
unchanged; the remaster fixes border artifacts, Biscuit's letterboxing, and
animation alignment. `Soleil_Golden` remains the selected warm variant;
`Soleil_Golden_dark` and `Elara_Silver_Rose` are not imported.

Remaster folder mappings: Soleil_Golden → soleil; Mina_Dark_Hair → mina;
Vesper_Archivist → the-archivist; Mimi_Bunny → mimi; Vera_Savant → vera;
Rosalie_Goth_Lolita → rosalie; Biscuit_Retriever → biscuit;
Roxie_Powerhouse → roxie; Joseph_Tequila → joseph; Marina_Beach → marina;
Miso_Catgirl → miso.
