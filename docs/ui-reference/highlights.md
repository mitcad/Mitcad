# Highlights, pick markers and toolpaths

[Behavior index](README.md) · [UI standard](../ui-conventions.md)

**A region without fill** (mitcad#2194): Show profiles fills a sketch's
regions with `ProfileFill`, but a region outside the sketch's outline
set (a hole's disc in a plate) has no fill at all, only its outline in
the sketch's color, so that it reads as the hole it is. Not a paler
`ProfileFill`, which would read as material that is merely inactive.
The pointer over it and its selection fill it in the hover's and the
selection's own styles, as any region's, so it is still found and
picked. A sketch whose closed curves cross has no outline set: all its
regions are filled. The same in sketch mode and for the sketches shown
in the design, in the Docked and the Floating layout.

**The plane Create Sketch would take** (mitcad#3231): `Hover`, not a
role of its own. A plane is large and pale, and a hovered face's tint
over it did not tell it from the other planes, so the plane under the
pointer is filled more strongly (transparency 0.35) with an outline twice
a highlighted face's, as the plane is drawn (its size on the screen too)
and behind the bodies in front of it. Only what a click takes is marked:
a face in front that takes the sketch gets the face's hover instead, and
a plane behind a face that cannot take it is not marked at all. The
same in the Docked and the Floating layout.

**A hover of something hidden** (mitcad#5486; the Browser row's hover of
a body or component, mitcad#1022, and the timeline's hover of a step's
faces, mitcad#1041): `Hover`, in two looks of one meaning. Where its
faces are in sight they get the hover's tint (half the hover color over
the face) at their own depth, so they are hidden exactly where another
body's face is in front of them, at every zoom and in every visual style
that draws faces or edges. Where other bodies hide them they show
through as an x-ray: the faces at a quarter of the hover color, without
depth, and their outline (the face boundaries, at the highlight's
boundary width) opaque in the hover color. So a hover answers "where is
it?" also for a body hidden behind or inside others, and the hidden part
never reads as one in sight: the x-ray is fainter than the tint in sight
(two hidden faces over one another, both sides of a thin stiffener behind
a plate, reach about 0.44 of the way to the hover color, the tint in
sight at least 0.5) and keeps its opaque outline, which a face in sight
does not have through the bodies in front of it. The same in the four
edge styles (Shaded with Visible Edges Only, Shaded with Hidden Edges,
Wireframe with Visible Edges Only, Wireframe with Hidden Edges), in the
Docked and the Floating layout. A selection's faint copy through the
bodies is the selection's (View › Selection Through Bodies), not a hover.

**A pick's marker** (mitcad#3467, Blend Curve's ends; `CommandDef::pickMarkers`
and `hoverMarker`): the command inputs' colors, not a role of their own.
The point a pick chooses (the end of Curve 1 or Curve 2 a Blend Curve
joins) is a dot filled with its input's swatch color (`Input1` …, as the
panel shows it beside the input) inside a white ring over the handles'
dark halo, so that the dot reads on a light and a dark view background and
over the curve whatever the input's color, with its label (*End 1*, *End
2*) in the ink of the boxes over the view on their near-white box and a
strip of the input's color at the box's left as its legend: the label and
the shape carry the meaning without the color. What a click on the item
under the pointer would choose is the same point as a hollow, dashed ring
round a small dot in the input's hover color (its color lighter, as the
view's hover in a command, rule 12), with the hover's fallback where that
is under 3:1 against the view's background: `Hover`, then `Hover` darker
or lighter (`readableHoverColor`). Only the commands that ask for it; the
preview's other markers keep their orange cross. The same in the Docked
and the Floating layout. A marker with a way it points (mitcad#4350: a
joint origin's Z axis under the pointer in Joint, As-Built Joint and Joint
Origin) adds a short arrow of the same color from the ring's edge, over the
handles' dark halo; seen end-on, the ring alone. Its label is then a
caption that says what the point is (*Circle center*, *Face center*,
sentence case), on the same near-white box with the strip of the input's
color, beside the ring on the side away from the arrow so that it never
covers it.

The command panel assigns **selection swatches** in palette order to the
flat fields shown for the current inputs (mitcad#5679). A click-only field keeps the next flat field's swatch
without advancing that order. Each list row takes the first swatch free of
flat fields and earlier rows of any list. On exhaustion, a list cycles
through its own swatches. A list that has yet to receive a swatch uses the
first one free of flat fields, or a neutral swatch if the flat fields
use the whole palette. A field's explicit `InputDef::color` takes precedence. The
form and the view use the same swatch, with the appropriate variant of
`Input5`–`Input8` for the view's background.

**A selection field's picks under the pointer** (mitcad#4636, GitHub
mitcad/Mitcad#1520; `CommandSession::hoverField`): the command inputs'
colors, not a role of their own. An item picked in two inputs is drawn
once, in the first input's swatch color (mitcad#656); while the pointer is
over an input's selection button, its picks (`InputDef::hoverPicks`: a
chain's row, its whole chain) are drawn in that input's swatch color over
the others, the same look as its picks otherwise (no hover tint), and
leaving the button draws them as before. The button itself and its
swatch keep their look: the view, not the panel, shows the answer. A
row of the pick list (mitcad#2064) keeps the view's hover color over it.
The same in the Docked and the Floating layout and the native form.

**A selection input's list of picks** (mitcad#2064, the target bodies'
list of mitcad#3545): the ▸ beside the chip opens the list under the row,
▾ closes it. Every command panel opens with its lists closed, a feature
edited again and a panel after a restart too, so that a panel keeps its
size; the open state belongs to that panel alone (opening a list leaves
every other panel's as it was) and is not remembered in the settings
(mitcad#4783). A list with a gone pick opens by itself (mitcad#1780).

**The point a click takes on dense geometry** (mitcad#3544, GitHub
mitcad/Mitcad#1191; Move/Copy's Origin Point and Target Point,
`InputDef::pickCloseUp`): the command inputs' hover color, not a role of
its own, as the provisional marker above: a hollow ring of eight dashes
round a small dot, centered on the exact point, in the input's color
lighter with the same fallback to `Hover` (`readableHoverColor`, at least
3:1 against the view's background), each stroke over a dashed halo of
`ViewInk`, so that it reads on a light and a dark view and over the edges
it lies on. It stays compact (a ring of 9 px) and open: its gaps and
middle leave the neighbouring points visible, so it does not grow with
the points around it; the extra separation is the close-up's. The
**close-up** beside the pick list is a picture of the scene twice as
large at the same camera (lines and markers at their own widths), framed
in `Line` as the list beside it, with each point the list offers as a
small ring of the same color over the halo and the point under the
pointer (a row's or a mark's) with the cue. It goes beside the list,
never over the list or the pressed area, clear of the cards where it can
be, and not at all where the view has no room. The same in the Docked and
the Floating layout.

**A milling toolpath's moves** (mitcad#1013, mitcad#3017): roles of the
view, not roles of their own, none of them a status hue: rapids dashed
in `HiddenEdge`, cuts in `PreviewTarget`, moves going straight down
(plunges) in `Input2`'s orange, moves going down along the way (ramps,
helices, a ramp down the contour) in `Input4`'s violet, so that a ramp
reads apart from both a cut and a plunge; the current operation in
`SelectLine`, one out of date dotted in `HiddenEdge`. A lathe's
toolpaths draw every move going down as a plunge.

**A curvature comb** (mitcad#2520): what an inspection points at, so
`PreviewTarget` (by the view's background), not a role of its own: the
teeth thin, the line through their tips heavier, and an inflection point
a ring of the same colour filled with the sketch's halo (the
background's tone), so that it reads over the curve and the teeth without
a status hue. Inspect › Curvature Comb draws the same lines as the
inspection's shape, with each inflection a labelled marker. In sketch
mode it is drawn under the selection's highlights, so that a selected
curve stays in the selection's colour.

**A trim's kept side** (mitcad#2733): a command that trims a body to a
plane or a tool and whose preview is its result (Sheet Cut's To Plane)
shows the trimmed body and no marker of the side kept: what remains is
the marker, and Flip swaps it in the preview. Where only one side can be
kept (a face's bend lies on the other), the other side is refused with
its reason in the panel's message, not drawn. A command that previews
its tool instead shows the material it takes away in `PreviewRemove`
(red), as a cut does.
