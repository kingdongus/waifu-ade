# Acceptance

## Visual checks in the application

- Compare the same Quest Board view with the approved lighter concept. Thin frames and small corner joints; no pillars, broad gold outlines, texture behind text, or excessive glow.
- Frame, panel, input and buttons match one material family. Test resting state with hover and bloom disabled; the UI remains legible.
- Hover illuminates the control edge locally. Resting neighbors stay quiet. Selected marker remains distinguishable from hover.
- No geometry jump, label shift, doubled border or transparent seam between resting, hover, pressed and selected states.
- Resize to the application's minimum, typical and maximum window size. Check 100%, 125%, 150%, 200% display scale. Corners retain their intended visual size.
- Check wide panels, narrow icon buttons, wrapped project names, a populated quest list, empty results, retry/error views and a long localized title. No clipping, overlap or unreachable controls.
- Check light/dark world backgrounds and active/idle Beacon. Menu lighting is unaffected by world exposure or workload.

## Interaction and accessibility

- All original routes, filters, counts and actions work and retain their existing persistence semantics.
- Mouse hover, keyboard focus, selected+hover, selected+focus, press/cancel and disabled all behave per the state table.
- Full keyboard traversal, Enter/Space, search editing, scrolling, window close/minimize/restore, and application-specific Escape/focus return work.
- Controls have accessible names; selection is programmatically exposed. Error and selected states have a non-color cue.
- At least 44×44dp interactive targets; text remains readable at 200% scaling. Confirm contrast over the actual textured background.
- Reduced motion removes transitions; system high-contrast mode preserves operability. No dependence on glow to identify focus.

## Rendering and lifecycle

- Correct alpha premultiplication, sRGB decoding, atlas gutters and mask tint. No black/white fringe at transparent corners, seams at slice boundaries or light outside the intended edge.
- No asset rebuild or texture allocation on hover; animations use existing frame scheduling. Report render cost on the normal target device.
- Reopen, reload and resize retain valid state. Modal focus/drag/resize remains owned by the existing application.

## Required evidence

Provide native app captures at normal and enlarged UI scale, resting/hover/keyboard focus/selection/disabled examples, populated and empty Quest Board, a short keyboard walkthrough, and the chosen renderer slice/filter settings. Record outstanding deviations from the concept and their reason.

## Package versus runtime

The package validates exported files, dimensions, transparency, slice metadata, links, checksums and ZIP contents. Browser preview inspection is evidence for the reference only. It does not establish native game behavior, native renderer performance or full accessibility compliance. Do not report those checks as passed without the in-app evidence above.
