# Character packs

The app ships a base cast (`src/roster/`). Waifus of your own go in a **pack**: a folder outside
this repository that the `waifu` CLI and the app read at start. A pack can hold any number of
waifus, and you can have several packs.

```sh
waifu pack new my-waifus        # ~/.config/waifu/packs/my-waifus/ with an example pack.json
# edit pack.json, add the art (below)
waifu pack build my-waifus      # check everything and build the art the app draws
waifu pack list                 # what is there, what changed since the last build, what was skipped and why
```

Restart the app after a build. A new waifu can then be launched by name
(`waifu spawn claude --character <id>`), is in the random draw and the Waifudex, and walks on
the islands like everyone else.

## The folder

```
~/.config/waifu/packs/<pack>/
  pack.json
  portraits/<id>/idle.png       waiting for you                        required
  portraits/<id>/working.png    the agent is busy                      required
  portraits/<id>/blocked.png    it needs your approval                 required
  portraits/<id>/done.png       a message arrived / the turn is over   required
  portraits/<id>/error.png      something failed                       required
  portraits/<id>/talk.png       mouth open while a box types           optional
  portraits/<id>/blink.png      eyes closed now and then when idle     optional
  walks/<id>/sheet.png          a 4×4 walking sheet
  walks/<id>/manifest.json      what the sheet holds
  build/                        written by `waifu pack build`: what the CLI and the app read
```

A change to `pack.json` or the art counts once the pack is built: until then the CLI and the app both
keep the last build, so a typo while editing never takes a waifu away mid-session. `waifu pack list`
says what changed since the last build.

The folder's name is the pack's id: lower-case letters, digits and dashes.

### pack.json

```json
{
  "name": "My waifus",
  "characters": [
    {
      "id": "astrid",
      "name": "Astrid",
      "plate": "#8FD3FF",
      "tagline": "The Navigator: calm, exact, quietly funny.",
      "personality": "Four or five sentences of temperament …",
      "idioms": ["How the character talks …", "Typical phrases (use naturally, not as a checklist): “…” · “…”"],
      "examples": ["Bad day: “…”", "What are you doing? “…”", "Good news: “…”"],
      "avoid": "The caricature the archetype slides into, and what must survive it.",
      "stageDirections": ["points at the diff", "taps the changed line"],
      "font": { "family": "Pixelify Sans", "size": 17 }
    }
  ]
}
```

A character has the same fields as one in `src/roster/characters.ts`, whose comment above the
cast says how to write a voice that holds. `font` and `effects` are optional; without a font the
chat box uses PxPlus IBM VGA 8x16 at 16. `aliases` lists other names the waifu can be launched by.

**Ids are permanent.** Sessions, chats, quests and the Hall of Legends are keyed by a waifu's id:
renaming one later loses that history. An id or alias the base cast (or an earlier pack, in
alphabetical order) already uses is skipped and reported by `waifu pack list`; a pack never
replaces a waifu.

### Portraits

One canvas size for all of a waifu's files, with the head in the same place, so only the face
changes between expressions. PNG with a transparent or plain background. Pixel art at its native
size (64×64, 96×96, …) or upscaled by a whole factor is scaled with hard edges; smooth
illustrations are resampled to 384×384, so give them at least that. `art/portraits/README.md`
has more on what works.

### Walking sheet

A PNG with four rows (down, left, right, up) of four frames each, and a manifest like:

```json
{
  "atlas": "sheet.png",
  "frameWidth": 32,
  "frameHeight": 32,
  "imageWidth": 128,
  "imageHeight": 128,
  "columns": 4,
  "rows": 4,
  "directionOrder": ["down", "left", "right", "up"],
  "directionRows": { "down": 0, "left": 1, "right": 2, "up": 3 },
  "framesPerDirection": 4,
  "durationMs": 180,
  "filtering": "nearest-neighbor",
  "anchor": { "x": 16, "y": 31 }
}
```

`anchor` is the point between the feet in a frame. Any `art/walks/<id>/` in this repository is a
working example.

## Trust

A pack's personality text goes into its waifus' prompts, and its PNGs are decoded by the CLI and
the app. Install packs you trust, as you would a script.
