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
Restart the app to see them. A character without a folder
here uses the procedural faces from `art/portrait.ts`.

What works best:

- One canvas size for all of a character's files, with the head in the same
  place, so only the face changes between expressions. Square is easiest.
- PNG with a transparent or plain background.
- Pixel art at its native size (64×64, 96×96, …) or saved upscaled by a
  whole factor: it is scaled with hard edges to fit 384×384. Smooth
  illustrations are resampled to 384×384; give them at least that.

## Walking sheets

The advertised 4×4 dimensions do not guarantee correctly spaced animation frames: some sheets
have compressed horizontal spacing. `build-walks.ts` registers these with `src/walks.ts`: find
the four bodies in each row, split in transparent gaps, remove the consistent column drift, and
align the directional ground lines. It preserves every visible source pixel and the within-cycle
vertical motion. Regular sheets keep their original slicing, and regenerated bounds follow the
corrected display frames. Miso has an explicit `rowCuts` override in her walk manifest: her
upward ear tips begin above the nominal fourth row, and stay with that row so they cannot be
mistaken for feet beneath the right-facing frames.
