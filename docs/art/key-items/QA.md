# Validation record — 2026-11-15

Browser review of the local interactive preview: 100-item scenario rendered, all 103 current DOM images loaded with no broken images. Verified empty search feedback, editing Global to two projects, rejection of empty project selection, saving multi-project scope, selecting an already-used dragonfly image, creating a file-reference entry with a path, and resetting to the100-item scenario. Screenshot: ../previews/interactive_preview.jpg. This is a browser reference check, not native-app integration testing.

Pure model checks pass: 128 unique allocations; 256 allocations balanced at two uses each; stable tie-breaking with reordered catalog input; existing IDs unchanged; empty catalog fallback; released-slot reuse; title/body/path search; project filters including Global; multi-project validation. Run node tools/test_model.js.

Technical package checks verify catalog counts, all640 image dimensions, nonempty transparent assets, unique40px image content, source crop bounds and UI dimensions. Run python3 tools/validate_package.py. Readability inspection is documented separately in READABILITY_REVIEW.md.

Pending production checks: persistence/concurrency, native file references, assistive-technology review, device-density and narrow-window behavior. The supplied demo includes responsive rules and keyboard focus styling, but these are not a claim of full device or screen-reader certification.
