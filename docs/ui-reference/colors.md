# Color semantics and exceptions

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

## 4. Colors

The same color means the same thing everywhere. The color roles are one
table in `app/framework/Theme.hpp` (`ColorRole`; mitcad#1041): each role
has a light and a dark value, `themeColor(role, palette)` gives the
chrome's by the palette it is drawn on and `viewColor(role, dark)` the
3D view's by the view's background. The AppKit chrome reads the same
table through dynamic colors that follow the appearance
(`app/platform/macos/NativeColors.hpp`, `roleColor`). No other code
writes a color literal (see [The checks](checks.md#5-the-checks)).

1. **Status hues are reserved.** Saturated red means error, yellow
   warning, green success, and only with the level's icon or word. A
   domain palette avoids them, or differs by shape and is a recorded
   exception. Orange is the color of handles, free construction geometry
   and datums. The light orange of `DraftUnder` is a face's fill, a
   recorded exception (mitcad#7080). Fully constrained construction
   curves keep their dashes and use `SketchFixed` or the active custom
   constrained-curve style.
   A user's own color overrides two of these defaults (mitcad#4680):
   Preferences › Display › Plane color fills origin and construction
   planes (their outline drawn from it, a middle lightness of its hue that
   reads on light and dark backgrounds), and Preferences › Sketch ›
   Construction curve color draws free construction curves, their
   previews, guide lines and the cursor's construction badge. Without one
   the roles' values (`DatumPlane` with the `DatumAxis` outline,
   `SketchConstruction`) are used unchanged; axes, points and handles
   keep their orange, and a hover or a plane pick cue over a chosen plane
   color is made readable against it (`readableHoverColor`).
2. **Recorded exceptions**: the cut / remove preview stays red (a CAD
   convention; it is a fill, the error is a dashed outline with a
   message); the X / Y / Z axes stay red / green / blue, one set for
   the view cube, the joint triad, Free Move's arrows and rings
   (mitcad#1581) and Joint's X Offset, Y Offset and Z Offset arrows and
   Angle ring (X, Y and Z, the ring about Z; mitcad#5789: the offsets
   move along the joint's own axes, which the view shows no other way),
   which take `HandleActive` (white), not an axis' color, while hovered
   or dragged (mitcad#1707), the panel's value rows keeping their look
   (no swatches: a swatch is the legend of a pick), and Measure's Δx, Δy and Δz
   lines and name tags in the view (mitcad#3551), which keep their hue
   while hovered and show the hover by a wider halo and line instead (the
   Z blue is close to the selection blue; a tag's row gets a `Hover`
   outline); the favorite star is yellow and
   told apart from a warning by its shape; the cut sheet's red and blue
   are a file convention, not UI; a drawing annotation's Color
   (mitcad#3188: red, yellow, green, …) is drafting ink the user chose
   from the model's palette (the standard DXF color indices), drawn on
   the paper and written to the files, not a status, and is always named
   in words beside its swatch; the command inputs' green and the
   components' green are categories with a legend (the panel's swatches,
   the timeline's bands); a lathe insert in Simulate's player is drawn in
   carbide gold (`CamToolInsert`, mitcad#4008), a lit solid picture of the
   insert on its holder that is never a status, told apart from a warning
   by its shape; Open Ends' marks in 2D sketch mode are red hollow
   squares (`SketchOpenEnd`, mitcad#5753, as GitHub mitcad/Mitcad#1810
   asked): told apart from an error by the square shape round a curve's
   end, and named in words by the palette's check box and its
   **Open ends: N** beside it; Simulate's Color Scale choices **Green to
   Red** (green, yellow, orange, red) and **Thermal** (dark blue through
   purple, red and orange to pale yellow) (mitcad#6728) use status hues
   for a value's place on the scale, not for a status: the user chooses
   them, the default **Blue to Violet** avoids the status hues, and the
   legend with its values is always shown.
3. **One meaning, one role.** Selection and hover use the same role in
   the 3D view, sketch, drawings, dimension picker and Timeline.
4. **Light, dark and the view background.** Every chrome role has light
   and dark values; a role drawn in the 3D view follows the view
   background, not the widget palette. Recorded exception: Draft
   Analysis' three roles have one value on both backgrounds
   (mitcad#7080). Recorded exception: the 2D sketch
   editor's filled readouts at the view's lower corner (the pointer's
   place, the view's size and the solve status badge) follow the app's
   theme, whatever the view background (mitcad#4493, app/COMMANDS.md
   "Sketch readouts in the app's theme").
5. **Contrast.** Text at least 4.5:1 against what it is drawn on,
   indicators and badges at least 3:1 (WCAG 2.2 AA).
6. **Never color alone.** Every status color comes with an icon or a
   word; category colors come with a legend.
7. **One table for both frontends.** AppKit reads the roles through
   dynamic colors that follow the appearance.
8. **Configuration rule blocks**: category colors that no status uses;
   validation and execution states are overlays (outline and badge),
   never fills; the palette's swatches are the legend
   ([configurations.md](../configurations.md), "Block colors").
9. **States are opacity, not hue.** Suppressed and rolled back objects
   show at one opacity (`kStateDimOpacity`, 0.35) on both frontends.
10. **Shared Qt** uses the shared accent on every platform, including
    macOS. The 3D view keeps its selection role.
11. **The accent** (`Action`, `accentColor`) marks the current action or
    choice in the chrome, including the shown tab's
    filled rectangle, the primary button (one per card or dialog), the
    focus ring, a checked toggle's outline, a selected row's band in every
    list, tree and card, the Browser's markers of what is set now (the Make
    tab's dot, an isolated component's filter, mitcad#3243). Never a line or a bar for decoration, and no
    surface picks a blue of its own.
12. **Selection** in the 3D view, the sketch, the drawings, the pickers
    and the Timeline is `Select`, and what the pointer is over there is
    `Hover` (in the view and sketch mode the user's Hover color,
    mitcad#3270, whose default is `Hover`). The timeline's marker is
    `TimelineMarker`, not the accent.
    In a command, the 3D view's hover takes the active selection input's
    color (its `Input1` to `Input4`, lighter), so that the hover shows
    which input a click fills; where that color is under 3:1 against the
    hovered object's resting color (rule 5), the view's `Hover` is used
    instead, and where `Hover` too is under 3:1 against it, `Hover` made
    darker on a light object or lighter on a dark one, just far enough to
    reach 3:1 (`readableHoverColor`, mitcad#3180). The case: the datums'
    and construction curves' orange under the second input's orange
    (Sweep's Path over a Helix Curve, Revolve's Axis over a construction
    axis), about 1:1, and `Hover`'s blue on that orange, about 1.5:1.
    Applies to the construction planes, axes, points and curves and the
    sketch curves in the view.
    **The geometric constraints' picks are the exception** (mitcad#3648,
    GitHub mitcad/Mitcad#1243): what Tangent, Parallel and the other
    geometric constraints have accepted (clicked, or carried in from the
    selection) is the geometry they take, as a selection is, so it is
    painted in the user's Selection color (`selectionColor()`, `Select`
    by default), in the curve's own line type and the highlight's width,
    and the pick still to come under the pointer in the Hover color; the
    other command inputs keep their own colors: Sketch Dimension's and the
    2-Tangent and 3-Tangent Circle's references `SketchPicked`, the trim
    and repair previews theirs. Not `SketchPicked`'s green, which an
    unhighlighted curve's Constrained curve color could match, so a pick
    read as "fully constrained".
    **A window selection's box while it is dragged** (mitcad#3651,
    mitcad#5419) has one look in the 3D view, sketch mode and on the
    drawing sheet (`app/view/WindowBoxLook.hpp`): a 1 px line (times the
    device pixel ratio where the drawing takes device pixels) over a fill
    of the same color at alpha 30, solid while the pointer is right of the
    press point (a window: what lies inside) and dashed while it is left
    of it (a crossing: also what it crosses), switching as the pointer
    passes the press point. The line type tells the two apart (rule 6),
    not a hue: both are the selection's color (the 3D view's the user's
    Selection color, `selectionColor()`; the drawing sheet's `Select`), no
    red or green fill (rule 1).
13. **Support**: the Boost development pill's outline and rocket only;
    its label is `Text`, and it fills with a translucent tint only under
    the pointer. **DiscordFill** and **DiscordMark**: the Discord pill
    only (mitcad#2159), Discord's own blurple under its logo mark and ×
    in white; a brand color, not the accent, used nowhere else.
14. **Design tags** (mitcad#3634, GitHub mitcad/Mitcad#1232): each open
    design takes the first of `DesignTag0`–`DesignTag7` no other open
    design has (cycling when more than eight are open), shown as a dot on
    its document tab and on the title row of the floated Browser, Command
    panel and Timeline, beside the design's name so ownership reads
    without the color. The system title bar shows the panel's own name
    (mitcad#4502).
    The name follows the design's at once, as the tab's does (Save As, a
    rename in the Projects panel, mitcad#4330).
    The chosen tab keeps its accent block and the dot gets a ring in
    `AccentText` there; focus keeps its own ring. Tab Color in the tab's
    menu sets another tag by its name (Teal, Orange, …), Other Color… any
    color, Automatic the design's own again. A category color with its
    name, not a status.
15. **Card material**: `cardFillColor` and a hairline of
    `cardBorderColor` for every card and bar, `cardShadowColor` for its
    shadow. **Lines**: the separators between groups and under the tab
    row are `windowColors(…).line` or `cardBorderColor`, one pixel (a
    hairline on a high-density screen).
