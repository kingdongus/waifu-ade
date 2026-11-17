# Sprite stage and reusable assets

## Detail stage
assets/stage/stage_320.png, stage_640.png and stage_1280.png are identical framing at three densities. Canonical stage space is640×320. The center contact point is(320,224). The sample profile canvas is640×420 and places the stage at(0,100), so its contact point is(320,324). The usable central actor area is approximatelyx200–440, with open space above the floor; wide characters may use the front of the plinth rather than occluding the side pillars.

Draw order: stage geometry → subtle character-colored underlight ellipse → neutral grounding shadow → character sprite. The pillars sit at the sides; no foreground slice is required for the approved composition. Underlight is a steady accent at≤ .22 alpha, not a fire effect. Shadow is #090912 at .5 alpha. stage_profile.json lists ellipse centers/radii; underlight.svg and shadow.svg are portable masks. These effects are separate from the neutral art, so ocean/bee/cosmic characters can share the same stage.

The stage image is an image-generated reusable interpretation of the concept, not a cropped UI screenshot. It includes no actor or baked colored glow. Match this art rather than replacing the profile with another island scene. Keep the character the visual focus.

## Mini portrait ledge
ledge_96.png, ledge_192.png and ledge_384.png have a 3:1 canvas. At 96×32 logical units the contact point is(48,16). The mini canvas is96×96, with the ledge at(0,64), so its actor anchor is(48,80). A 48px square sprite frame is the initial display size. The ledge remains stationary; it is a visual overlap at the portrait's lower right, not a separate action.

## Character atlas contract
Never assume all sheets share a frame resolution. The included examples range from 16px to 128px per frame. Each source is 4 columns × 4 rows, directions down/left/right/up, 4 frames per direction. Frame interval 180 ms in these existing source packages. Use the character registry's metadata in production, including other direction layouts/frame counts/durations.

Map the source frame's anchor onto the stage contact point: destinationTopLeft = contactPoint − sourceAnchor * displaySize/frameSize. Scale the entire square frame uniformly. Preserve transparent padding across frames; independent trimming causes jitter. Use nearest-neighbor sampling. Do not redraw or regenerate walking sprites merely to match the concept illustration.

Atlantic Ocean anchor(32,63) in64px and Azathoth anchor(64,124) in128px come from their source manifests. Bee Pepe 32px and AWS OwO 16px use center-bottom anchors(16,31)/(8,15) as preview conventions because their copied packages lack equivalent anchor manifests; check these against the native renderer. The sample draws 224px square frames in its 640px detail canvas, around126px on a 360px displayed stage. stage_profile.json contains recommended starting sizes, not a claim all species should have the same physical size.

Idle fallback is the first walking frame; no separate idle animation is supplied by this handover. The actual source sprites can differ from the generated concept's miniature depictions. The functional preview intentionally uses the existing art.

## Rebuild
Run `python3 tools/build_stage.py` (Python3 + ImageMagick7) to resize the source stage and crop/pad the mini ledge without changing artwork. The supplied PNG exports need no build. UI/material/character references are unchanged copies whose source paths and hashes are recorded in references/provenance.json. Source stage/ledge and built-in image-generation prompts are under art/.

Then run `python3 tools/refresh_manifest.py`, `node tools/test_model.js`, `python3 tools/validate_package.py`, and `python3 tools/package.py`. No dependencies or local server are needed to open previews/index.html. The HTML/CSS/JS is an integration reference, not a required application framework.

The miniature source uses the explicit technical crop x526,y237,w1112,h264 before resizing/padding. This avoids faint alpha far outside the visible ledge; the exact rectangle is recorded in source provenance. The final96px export was inspected at native size and in the browser card grid.
