# Key items implementation

## Approved behavior
Each item is a container for user text, optionally a file reference. Keep title, text, scope and stable artifact identity independent. Scope is Global (all current and future projects) OR one or more project IDs. Collections and user-created groups are deferred. Project filtering provides visual organization now; never duplicate the same item because it belongs to multiple projects.

The row has a 40×40 artifact, title, then scope directly beneath. No excerpt and no far-right scope column. Clicking opens its details in the adjacent pane. Show “Global”, a single project name, or “2 projects” in the row; show all project names in details. Scope symbols supplement words, never replace them. Use stable project IDs internally; renaming a project updates its label everywhere.

## Layout and interaction
Reference implementation: ../previews/index.html, ui.css and ui.js. Match the approved material language and the native-size exports before adding decoration.

Desktop list/detail split: 40/60; list minimum 300px, row minimum 64px with 9px vertical/12px horizontal padding and 12px icon/text gap. Title 18px Georgia (or the app's existing serif), scope 13px with 4px separation. Long titles wrap and increase row height; do not shrink icons or squeeze text. Details have 24px padding, 48px icon, 27px heading and 17px/1.65 body text. List and detail scroll independently. At ≤600px the demo stacks panes; native implementation may navigate to a separate detail view with Back preserving search, selection and scroll position.

Normal rows remain quiet. Hover uses a muted stone/ivory inset edge and slightly lighter surface; selected uses persistent ivory border and subdued sage fill. Keyboard focus uses a distinct 2px ivory outline with 3px offset. Hover must not change assignment, move layout, or be the only cue. Stone actions reuse the Hearth ivory light. Reduced motion removes transitions. No continuous artifact animation; their silhouettes are the memory cue.

Search title, full user text and file path, case-insensitively. A project filter includes both that project and Global items. “Global only” means only Global. Search/filter must not alter underlying assignment usage counts. Keep selected item when it remains visible; otherwise select the first visible result. Empty results show an explanation and an empty detail pane. Creation resets filters in the demo so the new entry is visible; production can instead reveal it with an explicit filter update.

## Data and identity
See ../item_examples.json. Required production fields: stable item ID, kind (note/file), title, body, scope, artifactId, artifactCatalogVersion and artifactAssignment (auto/manual). File items additionally have filePath/reference according to the existing application model. Scope is not encoded into image color, shape or asset ID; changing scope never changes artwork. Preserve current file reference semantics; the demo only stores a path string and never reads/uploads files. Render user text as text; rich-text rendering should use the existing application renderer.

Global is a distinct scope kind, not an empty list of projects. Selected projects requires at least one valid project ID. Resolve deleted/unavailable project references explicitly rather than silently widening them to Global. Save edited fields atomically; cancellation leaves original data untouched. Keep a fallback title for invalid imported records without silently overwriting their source content.

## Stable image allocation
Use the full active inventory in the user's library, across all scopes. On creation, count each catalog ID's use. Choose among the least-used IDs; zero-use IDs win until all 128 are used. Sort ties by immutable asset ID and use a stable item-ID hash to choose a candidate. Persist the result ONCE. Reference algorithm and tests: ../previews/model.js and ../tools/test_model.js.

Run allocation and insertion in one serialized transaction, or retry on conflicting concurrent allocation. The JS demo is single-user/in-memory and does not implement a backend transaction. Do not derive artwork repeatedly from title, list order, filters or scope. Renaming, sorting, editing and project changes must preserve it.

128 assets allow 100 simultaneous items with spare choices. Beyond 128, reuse the least-used image rather than unbounded random assignment. Existing identities never move. Manual picker: unused first, searchable by descriptive asset label, current image marked, used-count visible. Permit deliberate reuse; changing one item must not modify any other item. Count usage excluding the current item in the picker. Deleting releases usage; restoring retains the original ID even if it is now shared. Unknown/missing imported asset IDs retain their stored value and display a neutral fallback plus reassignment action; never reshuffle the library to repair one missing file. Future catalog versions are additive; never reuse IDs for different art.

## Accessibility and integration
Use real buttons for rows and expose current selection (aria-current in demo); keep keyboard activation and visible focus. Images adjacent to item titles are decorative in rows/details; picker images have descriptive labels. Native modal dialogs must trap focus, support Escape/Cancel, and return focus to their trigger. Form validation announces empty title/path and missing project selection. Text-only selection and scope remain understandable if an image fails. Keep the app's existing delete/recovery behavior; the preview's confirmation deletes disposable demo data only.

Ship individual exports, not the source atlases. Use 80px at 40 CSS px for 2× displays; 96px at 48 for details. No icon sizes below 40 are approved. Preserve aspect ratio and transparency. Do not apply global gold tint, thin outlines, sharpness filters or glow to the artwork; these erase the small-size silhouettes.

## Production acceptance
- 100 distinct active items remain unique under automatic assignment; 150 reuses without changing existing identities.
- Identity survives restart, scope/title edits, filtering and manual reassignment of another item.
- Concurrent creations, import, deletion/restore and missing assets follow the rules above.
- Global and multi-project scopes persist correctly; no empty-project save or unintended Global widening.
- Long titles, long text, missing files, zero results and unavailable projects remain readable.
- Native40 rendering at 1× and 2×; keyboard selection/dialog focus; narrow windows and text scaling.
- Remove the review strip/demo data. Connect application storage, project list and existing file reference workflow. Do not ship demo data reset controls as product UI.
