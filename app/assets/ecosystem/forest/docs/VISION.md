# Forest ecosystem art direction

An old, root-held woodland in the same material world as the ruined Hearth. Broad sage canopies, dark old wood, violet-gray stone and restrained ivory plants. Magic appears in a few narrow fungal gills and a lichen seam. No garden flowers, bright seasonal tree skins, decorative mushrooms in every clearing or blanket bloom.

## Scale hierarchy
- Ground and early growth: 24–52 px tall. These leave sightlines open and form connected patches.
- Understory and structural props: 64–128 px tall. Shrubs, logs, stumps, deadwood and stone form grove edges and grounded groups.
- Mature ordinary trees: 160 px birch, 176 px oak, 191 px pine.
- Landmarks: 320 px hollow oak; 256 px root-bound monolith; 220 px root arch spanning 454 px in width. These are intentional world-size assets, not random scale multipliers.

One pixel in these sizes means the project's reference art unit before camera zoom. The 96px and 160px height guides in the scale preview are measurement probes, not measurements of the current characters and not new worker art. Calibrate the global art-unit mapping against the live app. A broad root arch needs far more horizontal space than its height alone suggests.

## Composition
Place mature canopy on glade shoulders. Keep the central clearing, interaction labels and travel spine readable. Arrange a principal tree with younger subordinate trees, one structural companion, and sparse ground accents. Favor coherent patches near roots, deadwood or damp pockets instead of uniform scatter.

Choose at most one landmark for an eligible large island; a large island may have none. The three landmarks are alternatives. The root arch requires both feet on supported ground and does not create a traversable doorway or bridge. Ancient objects appear as newly supported terrain exposes their stable slot, never as an oak sapling suddenly turning into a rock monolith.

## Asset delivery
Every clutter piece is an individual transparent PNG in assets/. No runtime sheet or atlas is supplied. Visible art is tightly bounded on all four sides, with zero transparent rows under the lowest visible pixel. Source generation images in art/ are provenance only and are not runtime assets. Fixed palette and binary alpha keep edges clean at nearest-neighbor scale.
