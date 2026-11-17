# Hearth ruined sanctuary vision

The Hearth is a damaged sanctuary that still remembers how to function. Its surviving inhabitants occupy chambers within a much older magical apparatus. The same stone, channels and motifs run through the buildings, central Beacon, aperture and island bedrock.

The world should feel quiet, mysterious and purposeful. Ruin is structural: roofs are absent, upper chambers are open, arches terminate in fractured stone, and foundations meet exposed bedrock. A building remains recognizable and useful even when part of its original form is gone.

## Palette

| Anchor | Hex | Use |
|---|---|---|
| Ink plum | `#11121F` | Void, deepest openings and interface backplates |
| Aubergine slate | `#29283E` | Shadow planes, recesses and faults |
| Violet stone | `#515169` | Most architecture and exposed bedrock |
| Ash lavender | `#858099` | Worn edges and light-facing stone |
| Mineral green | `#354B49` | Quiet ground, dark vegetation and patina shadows |
| Oxidized sage | `#71877B` | Lichen, leaves, roofs and faded mineral surfaces |
| Resonance teal | `#70B7AD` | Small inlays, energy paths and working-state accents |
| Spectral gold | `#E3D7A3` | Energy cores, selected inscriptions and essential focus |

The runtime palette adds eight fixed midpoint shades, listed in `palette.json`. They connect the anchor colors without introducing new hue families. This is a 16-color base-art palette, not a claim that additive light and antialiased UI text must stay within 16 colors.

Stone and vegetation carry most of the image. Avoid orange window washes, copper roofs, vivid flowers, pure white beams and saturated green lawns. Inlays may be visible as material when unpowered; their surrounding light is controlled by app state. Do not make every pale architectural trim an emitter.

## Architecture and functions

| Existing destination | New structure | Recognizing feature |
|---|---|---|
| Tavern / workers | Refectory of returning workers | Broad arcade, missing roof and surviving sage-roofed chamber |
| Archive | Archive of echoes | Fractured dome and exposed internal ribs |
| Workshop / settings | Resonance workshop | Stone mechanism ring held in ruined buttresses |
| Hall of legends / progress | Roofless hall of remembrance | Tall broken gable and worn laurel |
| Dispatch hall | Signal belfry | Suspended pale resonator inside an open tower |
| Library / guide | Cloister library | Low three-bay reading arcade with exposed shelves |
| Quest board | Oath tablet | Cracked stone slab supported between unequal piers |

The small home waystone, work plinth, codex slate and sealed reliquary use the same materials. Their glyphs aid recognition; text labels, keyboard access and action handlers remain available in the interface.

Shared pointed arches, recessed inlays and triple incisions establish a common origin. Damage varies by structure: the archive loses its dome, the refectory loses a roof, the hall loses its upper enclosure, and the belfry loses part of its crown. Avoid covering every surface with identical cracks.

## Composition

The broken aperture defines the skyline. Its opening remains empty; the void seen through it is essential. The Beacon stands in a quiet central space in front of the arch, with clear lateral room for workers. The arch is larger, but the Beacon owns activity and the brightest moment of successful work.

Group the inhabited structures around the outer portions of the ground. Tall forms occupy the back, broad low structures occupy the sides, and smaller interaction monuments sit near the approach. This gives the middle of the island room to breathe. Preserve the authored asymmetry; do not place the destinations at equal angles around the Beacon.

The supplied foundation establishes a raised rear shelf and a broad main court, with a low front approach. Its cliff silhouette has unequal hanging masses and deep faults rather than a smooth cylinder or a regular inverted cone. The procedural version may add a third genuine elevation tier, while keeping the same destination arrangement and central clearing.

## Materials and scale

Use broad rock planes before adding cracks. Put lichen in sheltered seams and along selected lips. Ground texture should be quieter than buildings and workers. Paving should suggest repeated passage between destinations, with breaks that expose the underlying mineral ground.

The canopy tree is sparse sage foliage over a dark twisted trunk. One strong tree is enough for the supplied layout. Any additional tree should frame a boundary rather than fill an empty patch. Avoid a ring of evenly spaced scenery.

Judge the result at the actual app overview scale. Missing roof sections and dark openings should remain legible there. Detail that reads only when enlarged should not decide the placement or lighting hierarchy.

## Magic and work

Magic resides within the structure. A narrow inlay gathers light, an inscription briefly responds, and a confirmed work result travels into the central Beacon. The island should retain its identity with particles disabled.

At rest, the Beacon is a low broken stump with a dim core. As the ADE's current aggregate satellite workload rises, the monument reconstructs itself into taller forms and separates its crown fragments. As that signal falls, it settles back into the ruin. This is reversible live workload visualization, not permanent milestone progression. A gentle local rhythm can communicate activity without implying a percentage complete. Successful completion causes a separate short directional response; it does not lock or increment the growth stage. Failure and waiting have distinct interface signals and do not use the success pulse.

The desired emotional balance is ancient, damaged and quietly inhabited. A damaged place can still offer shelter without becoming a brightly lit town.
