# Ambient life

The Rust Hub has 30 cosmetic species across all 14 biomes and the Hearth,
independent of agent activity:

| Island | Residents | Behaviour |
| --- | --- | --- |
| Hearth | Cat, sparrows | Short walks and stretches; long perches and occasional hops |
| Desert | Lizard, dung beetle | Brief local walks, tongue flicks and ball pushing |
| Crystal Cavern | Crystal beetle, luminous moth | Crawling and shimmer; slow eased drifting and folded wings |
| Forest | Squirrel, woodland butterfly | Ground wandering and local hovering |
| Cave | Bat, cave cricket | Perching and crawling |
| Ancient Ruins | Scarab, gecko | Short walks around masonry |
| Cyberpunk City | Maintenance drone, neon moth | Drifting near neon plants and machinery |
| Volcano | Ember salamander, ash moth | Ground wandering and hovering |
| Crypt | Ghost moth, skeletal mouse | Hovering and crawling |
| Poison Swamp | Bog frog, toxic firefly | Ground wandering and hovering |
| Flesh Garden | Eyeball fly, flesh crawler | Hovering and crawling |
| Clockwork Garden | Clockwork bird, mechanical beetle | Perching and crawling |
| Abyssal Seafloor | Jellyfish, glowing minnow | Bounded floating/swimming |
| Dreamscape | Dream butterfly, floating sheep | Slow local drifting |
| Ashen Cathedral | Ashen moth, spectral raven | Hovering and perching |

Homes and random pauses use island/species seeds. Camera changes never reseed
them, and rebuilding a habitat preserves safe existing positions. Restarts
recreate the same initial homes; temporary animation state is not persisted.
Stable per-instance phase offsets stagger looping animations. Signature actions
start at frame zero and can play even without a safe movement destination.
Ordinary islands receive two residents, or three when large enough. The Hearth
supports a cat and two sparrows. Crowded terrain can receive fewer. No more than
two creatures per island translate at once.
On supported biomes, this roster replaces the old static wildlife decorations
and their baked terrain contacts, keeping the total population restrained.

Spawn tags come from scene composition: permanent Hearth benches/crates,
building approaches, rocks, shade, crystal formations and flowers. Fallback
positions must pass the same clearance checks. Full routes are checked against
the island silhouette, scenery, worktree clearings and controls. Perches align
feet with the supporting prop. Changing the Beacon stage cannot move homes or
invent a perch on a decoration that has not appeared yet.
Biome-specific scenery tags live in `app/assets/ambient/habitats.json`; the pack's
species preferences choose among safe tagged positions. New scene composition
retains identity, RNG, animation phase and safe in-flight movement. Removed or
blocked habitat positions release/re-home their residents.

The supplied 4×3 RGBA atlases render at native world size using their authored
anchors and frame durations. Ground residents have small contact shadows;
airborne residents do not. All art uses uniform scaling and the existing bounded
nearest-neighbour cache. These nodes have no IDs, event handlers or collision
bodies; companion/building interaction and combat overlays retain priority.

Offscreen island clocks pause, as do critters close to companions. Reduced motion
freezes translation and uses static idle frames. Below 55% zoom flying critters
disappear and ground critters become static; below 30% all are culled. Returning
to a view never fast-forwards missed motion. There are no new timers, polls,
settings, task events or reward semantics. Cached terrain and Hearth buildings
remain independent of ambient animation.

Art lives in `app/assets/ambient`; all 30 atlases, 90 strips and 360 source frames
are retained unchanged. V1's 96 PNG files remain byte-identical. Source handoff
documents are in `docs/art/ambient-life` and its `v2` subfolder.
Pure Rust tests verify pixel equivalence, seeds, timing, motion caps, clearance,
real scene placement and paused clocks. Native checks:

```sh
python3 scripts/smoke-hearth.py ambient-hearth ambient-desert ambient-crystal \
  ambient-small ambient-reduced ambient-distant ambient-crowded
```

These use isolated fixtures and never send tasks to live companions.
`wildlife-<biome>` cases cover every additional biome at 100% zoom; for example
`wildlife-forest wildlife-cyberpunk_city wildlife-abyssal_seafloor`.
