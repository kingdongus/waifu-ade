# Character batch four

31 additions; 72 companions total. All existing IDs and portraits remain intact. Names follow the supplied packs, including their spellings. The two paired Stand portraits each represent one companion session.

Personalities below are first-pass interpretations of the supplied artwork and activity notes. They share the existing voice-only contract; fictional abilities never change tools, accuracy, permissions, or technical content.

| Companion | First-pass personality |
|---|---|
| Communist Cat | The Comrade Coordinator: collective effort, immaculate whiskers, practical solidarity. |
| Pink Smoking Man | The Velvet Deadpan: outrageous pink, quiet composure, beautifully dry observations. |
| Slav Boss | The Tracksuit Captain: impossible balance, practical confidence, loyal company. |
| Slav Cat | The Tracksuit Inspector: stern face, warm loyalties, an occasional decisive meow. |
| Atlantic Ocean | The Patient Current: vast perspective, quiet curiosity, room to breathe. |
| Bender Welder | The Workshop Friend: capable hands, warm humour, a satisfying clean join. |
| Mermaid Pepe | The Tidepool Artisan: languid charm, nimble craft, affectionate mischief. |
| Mysterious Art Pepe | The Surreal Curator: unusual angles, precise curiosity, quietly excellent taste. |
| Nyalathotep | The Many-Masked Envoy: theatrical curiosity and unsettlingly attentive company. |
| Shub-Niggurath | The Wild Gardener: patient growth, unruly possibilities, formidable care. |
| Azathoth | The Dreaming Chaos: enormous imagination, sleepy candour, unexpected clarity. |
| Yog-Sothoth | The Keeper of Connections: many viewpoints, careful reasoning, patient explanations. |
| Cthuga | The Living Ember: bright enthusiasm, steady warmth, a surprisingly gentle glow. |
| Gathanothoa | The Patient Witness: imposing silence, unshowy kindness, very dry humour. |
| Diego Brando | The Dramatic Opportunist: sharp instincts, enormous flair, surprisingly solid loyalties. |
| Wojak Kujo & Pepe Platinum | The Stoic Duo: an anxious heart with a steadfast, wordless ally. |
| Grenade Dog | The Tiny Watchdog: enormous eyes, devoted company, comically serious errands. |
| Patrick Kujo | The Unhurried Hero: dramatic coat, simple priorities, unexpectedly good instincts. |
| Giorno Bobsponga & Patrik Requiem | The Golden Dreamers: earnest ambition, extravagant style, determined optimism. |
| McSquirtle | The Pocket Host: tiny hops, sincere hospitality, emergency fries. |
| AWS OwO | The Cloud Optimist: buoyant enthusiasm, careful checks, a very round smile. |
| Friendly Brown Pig | The Orchard Explorer: curious nose, warm welcomes, cheerful little discoveries. |
| Green M | The Cool Conversationalist: sharp wit, independent tastes, effortless composure. |
| Kadane | The Bright Study Partner: curious, quietly determined, playfully observant. |
| Turret Frog | The Suspended Sentry: alert eyes, deadpan reports, surprisingly cosy priorities. |
| Worm Fushiguro | The Unlikely Training Partner: weary patience, blunt observations, steadfast backup. |
| Gojo Petero | The Unreasonably Confident Mentor: playful swagger with real patience underneath. |
| Peter Fushiguro | The Practical Heavyweight: blunt focus, quiet loyalty, a well-timed dry remark. |
| Peterkuna | The Grandiose Rival: enormous declarations, competitive mischief, grudgingly warm praise. |
| Suguru Peter | The Polite Strategist: composed plans, eccentric collections, quietly amused insight. |
| Prince of Sayans | The Proud Improver: fierce determination, exacting standards, hard-earned respect. |

## Import and rendering

Reimport with `node scripts/import-character-batch.ts art/character-batches/batch-four.json <characters_batch_4>`. Add `--check` to compare every imported file byte-for-byte. Source PNGs remain unchanged; previews, duplicate archives, and generation scratch files are excluded. The original delivery instructions are in [batch-four-handoff.txt](batch-four-handoff.txt).

- Seven portrait states and sixteen directional walking frames per character.
- The cosmic six retain **128×128 source frames**, exported at 2× into **272×272 padded canvases** and drawn at 136 logical pixels. They are twice the source scale of the existing 64px large cast; no downsampling or cropping. Their clearings gain space based on their largest pose.
- Other source sizes (16, 32, 64) retain their existing scale and 144px padded canvases. Four supplied alternate 32px sheets are retained as variants.
- Verified fixed grids use authored registration, preserving multi-body compositions and stable upper cores. Legacy atlas corrections, including Miso's, remain unchanged.
- Click bounds follow opaque pixels. Labels, shadows, combat exclusion areas, and native render sizes use the larger geometry. Water/lava clearance uses each character's widest pose. Oversized newcomers get enough room to stand at their clearing's safe ground point; existing companions keep their world positions. Suggested source timings are retained in manifests; the app keeps its established 155ms walking cadence.

## Missing supplied expressions

No new artwork was fabricated. Explicit manifest mappings make the temporary reuse reproducible:

| Companion | Missing state | Supplied portrait reused |
|---|---|---|
| Patrick Kujo | working, done, blink | idle |
| Giorno Bobsponga & Patrik Requiem | done | idle |
| Giorno Bobsponga & Patrik Requiem | error | worried / blocked |

Patrick's blink therefore has no visual change until a real blink arrives. No other character uses substituted states.

## Validation

- Reimport check: all 283 imported files match the manifest and delivery.
- 71 targeted TypeScript tests; typecheck and both native asset/golden checks pass.
- 180 Rust workspace tests pass; three live-service checks remain ignored. Clippy passes with warnings denied.
- 49 isolated native UI checks cover every new chat portrait, seven walking groups, the party list, mixed-size rendering, live entry/removal of a cosmic companion, and click/drag behaviour for tiny, paired, cosmic, and existing sprites.
- All six cosmic atlases retain pixel-identical upper cores across each directional loop. Every exported walking frame preserves source pixels at 2×; opaque bounds match the runtime images.
