<!-- SPDX-License-Identifier: MIT -->
# A square notch rounded with a variable radius on cylinders and hollowed bodies (3500)

mitcad#3500, follow-up of mitcad#3425
([square-notch-variable-radius-3425.md](square-notch-variable-radius-3425.md),
"Not solved here"). Back to the [port's README](../README.md).

The stress corpus' "fillet wider than the face" group, the items with a
square notch centred on a top's outer edge and the top's outer loop rounded
with a variable radius (MitCad gives the set's law to each contour of the
chain: R at its ends, 2 R at its middle; the cylinder's rim is one contour
of two edges split at the seam):

| Item | Body | Notch | Law |
|---|---|---|---|
| the thin cylinder (two items) | cylinder of 1 by 1000 | 0.12, 0.5 deep (side walls 0.056) | 0.07 to 0.14 |
| the cylinder of 3 by 4 | cylinder of 3 by 4 (three holes of 0.3 far from the notch) | 0.36, 1.5 deep (side walls 0.169) | 0.21 to 0.42 |
| the hollowed block | block of 4 by 3 by 2 hollowed to 0.18 | 0.36, 1 deep, through the wall into the void | 0.21 to 0.42 |
| the hollowed cylinder | cylinder of 40 by 60 hollowed to 2.4 | 4.8, 20 deep, through the wall into the void | 2.8 to 5.6 |
| the hollowed spline outline | closed spline of 4 by 3, extruded 2, hollowed to 0.14 | 0.29, 1 deep, through the wall into the void | 0.17 to 0.34 |

## The cylinders: a mitred rounding exists

On a cylinder the rim curves back towards the notch: from about the
middle of each side wall to its front the wall's rounding (up to 2 R wide)
would touch the top past the rim (the thin cylinder: 0.14 from the wall at
its middle, where the top is 0.116 wide). It does not need to: the rim's
own rounding cuts the wall's rounding off before its arc leaves the body,
at every place along the wall (checked by sections of the two balls along
the wall, the rim's radius R there: the wall's arc enters the rim's
rounding 122 to 164 degrees round from its contact on the wall, at 0.48 to
0.50 from the axis on the thin cylinder). The corners are the usual
mitres: at the notch's front vertex the two roundings' contacts on the top
cross past the reflex vertex, on the wall's prolonged guide (the 3 by 4
cylinder: at (-0.39, 1.22)), and their intersection runs down to the
vertical edge at the depth R, where both contacts end.

The thin cylinder and the cylinder of 3 by 4 are the same shape scaled
(R over the cylinder's radius 0.14, the notch's half width 0.12); the
hollowed cylinder of 40 is the same shape again, hollowed.

### 3500-chfi3d-variable-radius-walk-on-a-short-wall-past-a-reflex-vertex

Traced in the OCCT lab with MitCad's laws (DRAW's mkevol and updatevol
given each edge's radii as dressup.cpp's add_variable gives them; the
rim's spine runs from the notch's -x vertex round through -y; lab case
3500-variable-square-notch-cylinders). Three deviations, in order:

1. **The walk's start on the thin cylinder's wall.** StartSol seeks the
   first section 0.0019 of the edge from the spine's start: on the wall of
   0.056, 1.07e-4 from the reflex vertex, within the walk's tolerance
   (1e-4) of the wall's edge there. The walk back towards the vertex
   counted every first step as leaving the face ("the walk drags": 171
   points from 1.035e-4 forwards, none back) and the fillet failed, with
   any law (0.05 to 0.07 too). The patch seeks the first (last) section
   three tolerances inside a spine end edge of a variable radius where
   0.0019 (0.0027) of it lies within two tolerances of its end (the larger
   of the spine's tolerance and the 3d approximation's). Constant radii and
   chamfers keep their places.
2. **The rim's stripe ends** (not this patch's: port patch 3383, which
   came to dev while this was traced, solves it): the rim is an open spine
   of two edges going nearly all round; the walk on past each end found the
   top's contact reaching the rim on the far side ((1.467, -0.314) on the 3
   by 4 cylinder), the piece's contact on the top held only the stretch
   near the seam, and the solid came out invalid (tolerance 0.68, the
   volume nonsense). With 3383 (or, in the lab, 3482's change for the same
   walk on) the cylinders are single valid solids, but with tolerances of
   0.0235 and 0.0704 (0.168 R each).
3. **The wall's walk held at its bound past the reflex vertex.** The
   corner there prolongs the wall's guide by three radii (0.63 on the 3 by
   4 cylinder) and the walk runs on a hundredth of the guide further: to
   0.665 past the vertex (the guide is 3.52 long, the front corner having
   prolonged it by 2.72). Port patch 3425's bound (three radii past the
   wall's 0.169) held the wall's contact at 0.69 there: 35 sections were no
   solutions (the top's contact wandering, the wall's stuck), and the
   wall's contact curves failed OCCT's same-parameter check by 0.042 (top)
   and 0.070 (wall). Each corner of the wall's face took those as its
   tolerance; the corners themselves were exact (the intersections of the
   roundings within 1e-7). The patch adds a fiftieth of the guide's length
   to the three radii in directions that are not periodic.

(Not a deviation: the side wall's contact on the top crosses the rim at a
third of the wall; the walk goes on over the top's surface to the wall's
end and the corner cuts it there, as it should. Making the end of that
walk a point on no edge changed nothing.)

### Results

In the OCCT lab, with MitCad's laws, on dev's chain (with 3433 and 3383):

| Item | Without 3500 | With 3500 |
|---|---|---|
| thin cylinder, loop, 0.05 to 0.07 | fails (the walk drags) | valid, within 1e-4, takes 0.0025212773 |
| thin cylinder, loop, 0.07 to 0.14 (the stress items) | fails | valid, within 1e-4, takes 0.0079225739 |
| thin cylinder, the notch's edges, 0.07 to 0.14 | fails | valid, within 1e-4, takes 0.00063853683 |
| 3 by 4, loop, 0.21 to 0.42 (the stress item) | valid, tolerances 0.07 | valid, within 1e-4, takes 0.21391826 |
| 3 by 4, the notch's edges, 0.21 to 0.42 | valid, tolerances 0.0177 | valid, within 1e-4, takes 0.017240447 |
| hollowed cylinder of 40, loop, 2.8 to 5.6 | invalid | invalid (the kernel alone; below) |
| hollowed block, loop, 0.21 to 0.42 | fails | fails (the kernel alone; MitCad builds it, below) |

(The hollowed rows were measured on the chain before 3433 and 3383.)

Elsewhere (the lab's shared set of 137 cases, against the chain without
the patch): only 3425's case changes, through the wider bound. Its block
of 2400 by 1600 by 1000 keeps its volume (52559312) but its largest vertex
tolerance goes from 8.0e-5 to 1.58e-4 (7e-8 of its size); the block of
1000 by 200 by 1 with the notch 0.6 deep and the spline outline of 2 come
within 1e-4 (they were not); the block of 1000 by 200 by 1 with the notch
0.5 deep, where no rounding exists (3425's "Not solved here"), gives an
invalid solid instead of failing, which MitCad refuses alike. A first
version that let the solution run the whole guide's length past the face
moved 3383's variable rim rounding's volume by 3e-6 of it; the fiftieth
does not. The start's change is for variable radii only: on constant
roundings (2992's wrapped letters) it changed which of two failures came
out.

## The hollowed bodies: the rounding takes the back face away

The notch is cut through the side wall into the void, so the notch's back
face is only the top's thickness t high (0.18, 2.4, 0.14), with the opening
into the void below it. The back edge's rounding touches the top and the
back face's plane r under the top and r behind the back face, where r is
the law's radius, everywhere at least the law's end radius (0.21, 2.8,
0.17), more than t: its contact on the back face's plane lies below the
back face, in the opening, and the ball's centre lies in the void. The
geometry kernel alone has no such rounding (the hollowed block fails in the
lab, the hollowed cylinder comes out invalid with and without 3500), and
mitcad#3305 took the constant rounding of a hollowed block for a right
refusal on that ground ("a rounding of 2.8 would run through the top into
the void").

MitCad's rounding past narrow faces (dressup.cpp's past_narrow_faces and
over_narrow_faces, mitcad#1232 and mitcad#1819) builds it all the same: the
back face is narrower than the rounding reaches along it, so the rounding
is built at its full size with the back face continued past its far edge,
and the face beyond (the void's ceiling) meets it, the back face taken
away, as for any fillet wider than the face beside its edge. On the bundle
check the hollowed block's item (without its final placement) is one body:
`cli.fillet_square_notch_variable_hollowed`. (A first version of this
branch took the item for a correct refusal and worded the refusal so; the
check showed MitCad builds it, and that change was dropped.) The hollowed
cylinder and spline items were not run in MitCad here; their stress
scripts decide.
