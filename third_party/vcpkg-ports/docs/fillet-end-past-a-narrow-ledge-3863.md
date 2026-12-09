<!-- SPDX-License-Identifier: MIT -->
# A rounding's end past a ledge narrower than its reach, capped (3863)

mitcad#3863, a reported design (a printable knob). Back to the
[port's README](../README.md).

## Overview

The knob's shaft hole is a bore with a flat: the straight edges between the
flat (a plane) and the bore's cylinder are convex, their faces 77 degrees
apart, and Fillet1 rounds both with 0.1, so the rounding touches the flat
0.126 from each edge. At the edges' top the bore meets a wider opening: a
ledge (the plane of the edges' top) lies between the bore's circle and the
opening's side, a line tangent to the circle. With the shaft's diameter
raised by 20 % the ledge is only 0.093 wide where it meets the flat (0.189
at 6.5 mm), and the flat goes on above the ledge's plane past the ledge's
far end, under the material beside the opening (whose side leans over the
ledge at 45 degrees). The rounding's end section, in the ledge's plane,
reaches 0.033 past the ledge, under that material.

OCCT gave an open shell (`BRepCheck_NotClosed`, unorientable); a rounding
of 0.05 (inside the ledge) was valid.

## 3863: the ledge's plane cuts the rounding, its piece past the ledge capped

### 3863-chfi3d-rounding-end-past-a-narrow-ledge-capped

Where OCCT went wrong: `ChFi3d_Builder::PerformOneCorner`. The three edges
at the top corner are convex, so the end is not OnSame. The walk ends when
the bore's contact leaves the bore across the circle (the arc between the
bore and the ledge); the flat's contact misses the ledge's edge with the
flat (it passes beyond that edge's far end) and was walked on up the flat to
the flat's top edge. No face holds both ends (`FindFace` fails), and
`PerformIntersectionAtEnd` cut the rounding with the faces round the
corner: the ledge, the opening's side and the faces beyond. On the knob
the shell stayed open; on synthetic plates (the opening's side upright, or
leaning over the ledge with the bore above it) the cut followed the
opening's side and the faces above up to the plate's top, a groove 0.03
wide through the material above the ledge: a valid solid, but not the
rounding.

The result needs one face more: a cap in the ledge's plane, its material
above, between the rounding's end section, the flat and the opening's side.
The flat gets an edge along it, the edge between the ledge and the
opening's side is split where the end section crosses it, and the ledge's
edge with the flat goes under the rounding.

The change:

- **`ChFi3d_LedgeNarrowerThanReach`** (the configuration). The face at the
  end Fv (the ledge) meets the opposite face Fop along the edge Arcprol from
  the corner's vertex to V2, and the opposite contact's point in Fv's plane
  lies on Arcprol's line past V2. At V2 three edges meet: Arcprol, Fv's edge
  Ew with a face Fw, and Fop's edge with the same Fw, which leaves V2 on the
  side of Fv's plane away from the rounding; that point lies inside Fop and
  under Fw (inside Fw's half-space: the material goes on over the cap's
  place; not so where the rounding adds material, a concave edge rounded
  up to a step lower than its reach, as OCCT's blend case complex F3).
  Fv, Fop and Fw are planes, Arcprol a line.
- **`ChFi3d_LedgeEndAsOnSame`**, called where the end's state is known: an
  end that is not OnSame, the contact on one side ending on an arc through
  the vertex (Fv beyond it) and the other's crossing Fv's plane (found on
  its curve) in that configuration, is taken as OnSame: Fv's plane cuts the
  rounding, the opposite contact ending where it crosses that plane
  (`IntersUpdateOnSame`, as at any OnSame end).
- **`ChFi3d_CapPastNarrowLedge`** at the cut: that configuration again, and
  the cut's one crossing Q with Ew. The cut is split at Q: its piece up to Q
  on Fv, its piece past Q on a cap; both on the rounding, oriented as
  `ChFi3d_FilDS` orients a stripe's end section (from side 1's contact; Fv
  may lie reversed in the shell). Arcprol is cut at its vertices, so that
  the builder drops it. No edge is prolonged.
- **`ChFi3d_CapPastLedgeCorner`** (the cap). A corner stripe of one surface
  datum, as `ChFi3d_CapAtEndSection`'s triangle: Fv's plane with its normal
  set as the rounding's is against the outside; its end at the rounding the
  cut's piece past Q, its other end the point V2; its side on Fop straight
  from the contact's end to V2 (oriented with the rest of Fop beyond it,
  checked against the rounding's own contact there), its side on Fw
  straight from Q to V2, taking the place of Ew's part from V2 to Q
  (oriented as Ew in Fw). Q's point lies on Ew with the transition that
  keeps Ew's part beyond Q.

Where the configuration does not hold, nothing changes.

Result on the knob's body before Fillet1 (the import's own state, the
shaft at 7.08 mm): one valid solid, four faces more (the two roundings and
a cap at each top), 0.0505098 taken away. On the synthetic plates the
volume taken away equals that of the same rounding on the plate cut off at
the ledge's plane (the same region), to six digits.

The same configuration with a vertical ledge: a D's top rim arc rounded
with 0.3 alone up to a notch 0.1 deep in the rim (the geometry suite's
test_rounding_carried_across_a_notch, its rounding without the carry
across the notch). The notch's wall is the ledge, its edge with the top
0.1 long, the notch's inner end Fw; the contact on the top lies past the
inner end. Before: not valid. With the patch: one valid solid, the rounding
and a cap in the wall's plane added, the volume that of the D's whole arc
rounded on the arc's side of the wall's plane and the notched body
unchanged on the other (within 3e-9).

## Tests

See [opencascade-patch-tests.md](opencascade-patch-tests.md#3863).
