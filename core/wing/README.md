# mitcad-wing

The evaluated wing (mitcad#7196): where the surface of a wing of several panels
is, and what is made from that. Numbers in, curves and patches out: no kernel,
no parameters, no definition. What the values mean, the coordinates and the
whole interface are in [wings.md](../../docs/wings.md); the airfoils are
`mitcad_sketch::airfoil`'s.

## The wing and its outer shape

- `spec`: what a wing is given as, every value resolved.
- `wing`: `Wing`, its stations and panels, the section at any place along the
  span, any point of the two surfaces with its derivatives, the station a split
  panel gets.
- `law`: the chord of a panel along an arc of an ellipse, and where its faces'
  sections go.
- `shell`: the faces of the whole wing, of one panel or of the wingtip, as
  B-spline patches and plane faces that close, with their volume.
- `tips`, `rake`: the wingtips' faces, and the line that an aligned tip's end
  is on.
- `measure`: a section's area, the length round it, its greatest thickness.
- `spline`: cubic curves through exact points on as few knots as a tolerance
  needs.

All stations are fitted on one knot vector, so neighbors share their curve to
the last bit. A panel without a twist is ruled; with one it is a cubic spline
through as many exact sections as keep it within 0.000 002 of the longest
chord. So is a panel whose chord goes along an arc of an ellipse, its sections
closer together where the chord bends more. A wingtip's faces keep to the same share of the last chord. What cannot
be made within that is refused in words, never made worse.

## The structure inside it

- `keys`: `RibKey` as text and the bodies' numbers, both ways.
- `layout`: `layout` places the ribs of all groups on one half and
  `Layout::resolve` finds the rib an override or an exclusion means now;
  `seat` gives one rib's plane once its shape is known.
- `envelope`: `flat_outline`, the outline of a rib in the surfaces offset by
  the skin, and `conforming`, the rib between two of them.
- `spars`: `members`, a spar's bodies as straight runs between two planes.
- `openings`: `openings`, what clears the members through a rib's thickness.
- `checks`: `rib_findings` and `member_findings`, what does not fit.
- `refusal`: `Refusal`, why something cannot be made and which spar, rib group
  or rib that is about.
- `cut`, `fit`, `planar`: offset surfaces cut by a plane, splines through
  computed points, hulls and distances in a plane.

For a rib: `layout`, `seat`, `flat_outline`, `members` once for the half,
`openings`, `rib_findings`. An offset surface is never approximated: its
points are the wing's own moved along the normal, and only the curve through
them is fitted, within the sections' tolerance. An opening is a hull of exact
sections. The checks measure outlines as polylines, within a few thousandths of
a millimeter.

`tests/structure/` compares with closed formulas and with the airfoil's own
polynomial.

## Tests

`tests/wing/` holds points and volumes that
[wing-sections-reference.py](../../tools/wing-sections-reference.py) computes
from the definitions without a spline and without code of this crate; run it
again when a definition changes. The other volumes there are closed formulas.
