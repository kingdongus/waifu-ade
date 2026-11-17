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

The `characters_batch_3` import adds nine characters, taking the cast to 41:
Chad, Virgin, Harambe, Handsome Starfish, Bee Pepe, Chad Pepe, Gold Pepe,
Ugandan Pepe, and Blobfish. First-pass voices are in `src/roster/batch-three.ts`.
Ugandan Knuckles receives all seven new portraits while retaining his identity
and personality. Sixteen existing companions receive walking art only.
`art/character-batches/batch-three.json` records the exact mapping; source PNGs
are copied unchanged. Bogdanoff maps to Boggi, Pepe Italy to Pepe, Joseph to
Tequila J (`joseph`), and The Archivist to `the-archivist`.

Harambe, Chad Pepe and Gigachad use 64px walking cells. Blobfish and Ugandan
Pepe use the supplied 16px versions; everyone else in this batch uses 32px,
including Knuckles to preserve his existing world size. Optional variants are
retained in `art/walks/<id>/variants/` but are not loaded by the app.

Reimport and regenerate the Rust app's shared art and metadata with:

```sh
node scripts/import-character-batch.ts art/character-batches/batch-three.json /path/to/characters_batch_3
npm run sprites   # the portraits and app/assets/roster.json
npm run walks     # the walking frames and app/assets/walk-bounds.json
```

The importer validates the complete batch before copying and supports `--check`
for a byte-for-byte source audit. Restart the Rust GUI to load the new roster.

The advertised 4×4 dimensions do not guarantee correctly spaced animation
frames: 28 current sheets have compressed horizontal spacing. `build-walks.ts`
registers these with `src/walks.ts`: find the four bodies in each row, split in
transparent gaps, remove the consistent column drift, and align the directional
ground lines. It preserves every visible source pixel and the within-cycle
vertical motion. Regular sheets retain their original slicing. Source PNGs
remain untouched; regenerated bounds follow the corrected display frames.
Miso also has an explicit `rowCuts` override in the batch manifest: her upward
ear tips begin above the nominal fourth row. Keep them with that row so they
cannot be mistaken for feet beneath the right-facing frames.

The `characters_batch_2` import adds twelve characters and refreshes Cheems,
Maurice, and Gilgamesh. Its exact source mapping is recorded in
`art/character-batches/batch-two.json`; all source PNGs are copied unchanged.
New voices are in `src/roster/batch-two.ts`.

Cheems replaces Biscuit's appearance and persona while retaining the `biscuit`
storage key for existing sessions and quests. `--character cheems` is an alias
for that same roster entry. The source note's “cheers” refers to Cheems.
Phrongo and James use the supplied 32px walking variants; Big Cheese and
Maurice use 16px, and Gilgamesh uses 64px. The two Maurice sets in the batch
are identical. The unused bunny sheet is saved in
`art/unreleased/overweight-bunny`, pending a future character and portraits.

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
