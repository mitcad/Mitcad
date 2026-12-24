<!-- SPDX-License-Identifier: MIT -->
# A rounding's piece past a seam with the sections of the piece before (5549)

mitcad#5549, follow-up of mitcad#5545. Back to the [port's README](../README.md).

## Overview

- **5549** gives a piece of a constant-radius rounding that the walk starts
  past the seam of one of its faces, on the same two faces as the piece
  before it, the piece before's quasi-angular sections. Each piece chose
  its sections' form from its own widest section, so that a rounding whose
  section narrows below a third of a turn just past a hole wall's seam came
  out as two surfaces of other forms across. The faces' join of a
  rounding's pieces on B-spline surfaces of their own (mitcad#4936) joins
  pieces of one form across only, and the rounding stayed two faces where
  the stored body has one.

## 5549-chfi3d-piece-past-a-seam-takes-the-quasi-angular-sections-of-the-piece-before

[The patch](../opencascade/5549-chfi3d-piece-past-a-seam-takes-the-quasi-angular-sections-of-the-piece-before.patch).

### The case

A design of the `.f3d` corpus (content id 648b0272): two holes of radius 3.5
through an arm's end, their rims running over the arm's side, its top
chamfer (1.9) and the chamfer's foot rounding (2), each rim's chain of three
edges rounded with 0.5 (the fifth rounding, item 11, on the file's own state
before it). The import's trace with `MITCAD_TRACE_FILLET_WALK` showed, for
each rim, a walk of pieces that end where a contact changes face, and one
more split: at the guide's parameter 11.2164 on the one rim and 12.1376 on
the other, the contact on the hole's wall reaches the wall's edge (its
seam: the next piece starts on the same face, its parameter a period on)
and the next piece starts on the same two faces.

The sections there, from the walk's contact points (radius 0.5):

| rim | piece before the seam | at the seam | piece past the seam |
|---|---|---|---|
| first | 130 degrees at its start | 101 degrees | 90 degrees at its end |
| second | 137 degrees at its start | 111 degrees | 102 degrees at its end |

BlendFunc::GetShape gives a piece whose widest section is over a third of a
turn the quasi-angular form (degree 6, 7 poles across) and any other piece
the rational form of one span (degree 2, 3 poles). The pieces before the
seam were quasi-angular, those past it rational: in the import's trace
"two pieces of one B-spline surface left apart (other surfaces, degrees
6/7 and 2/7, poles 7x8 and 3x14 ...)", their joint rows 0.0112 and 0.0154
mm apart at like parameters (the same section in two parametrisations).
The stored body has one face of each rounding across the seam (1.802 and
1.853 mm2, the two pieces' areas together). The body came in with 142
faces against the file's 140.

### The change

PerformSetOfSurfOnElSpine marks the walk of a general piece that starts at
the end of the piece before it, a side's face taken again and both faces
those of that piece, while that piece has the quasi-angular sections;
ChFi3d_FilBuilder::PerformSurf's constant-radius walk between two surfaces
then takes BlendFunc_QuasiAngular instead of the rational shape. The piece
past the seam has the piece before's form across, the two meet along the
section at the seam, and the faces' join makes them one face as for any
rounding's pieces of one form.

Not covered: a piece before the seam that is rational while the piece past
it needs the quasi-angular sections (the piece before is built first and
keeps its form). The walk traces such a piece under
`MITCAD_TRACE_FILLET_WALK`: "the piece past a seam has the quasi-angular
sections, the piece before the rational ones (two forms across)"
(mitcad#5557), and under `MITCAD_TRACE_FILLET_SEAM_FORMS`, which says that
line alone (mitcad#5859, below).

### The synthetic case (mitcad#5557)

A block whose top falls to one side through a 45-degree chamfer, a vertical
hole of radius 3.5 across the chamfer's top edge, its rim on the chamfer
(from -120 to 120 degrees round the hole's axis, 0 on the downhill side)
rounded with 0.5. The rim is open, ending at corners on the chamfer's top
edge; its section is 135 degrees at 0, 111 at 60 degrees either way and 69
at the ends. The walk starts at the spine's start, at one end of the rim,
so that of the hole's seam at 60 and at -60 degrees one is crossed from the
piece with the widest section into the narrower one (the order the patch
covers) and the other the opposite way. In OCCT alone:

| hole's seam | without the patch | with the patch |
|---|---|---|
| crossed after the widest piece | degree 6 and degree 2 across, the joint 0.015 mm apart at like parameters | both degree 6, 7 poles across, the joint within 1e-14 mm |
| crossed before the widest piece | degree 2 and degree 6 | the same (traced as the opposite order) |
| on the top's arc, not crossed | one piece, degree 6 | the same |

The opposite order is the synthetic body's as much as the patched one; no
design of the `.f3d` corpus is known to have it (the reported design's two
roundings both cross the seam after the widest piece). A run of the corpus
with the trace finds such a rounding by the line above; until one does,
the opposite order keeps its two forms.

### The corpus search (mitcad#5859)

The walk's whole trace is too long to run over the whole corpus in its
check. The line of the opposite order is therefore also said under a trace
of its own, `MITCAD_TRACE_FILLET_SEAM_FORMS` (that line only; the walk's
whole trace says it too), and the import corpus check (`f3d.corpus_designs`,
`tools/cli/f3d-designs.cmake`) runs every design's import with it. A design
whose trace has the line gets a note in the check's output, not a failure:
`f3d designs: <id>: <n> rounding pieces past a seam have the quasi-angular
sections after a piece with the rational ones (two forms across the seam,
mitcad#5859)`. So every corpus check searches the corpus for the opposite
order. A design with the note is the case to make both pieces one form in
the real walk for. None of the 85 designs searched by 23.12.2026 has it
(one more, in the lab queue, is not searched:
[the result](opencascade-patch-tests.md#5549)).

In OCCT alone (the lab case 5859-rim-rounding-seam-forms-trace-alone, the
synthetic body above with only the new trace set): with the hole's seam
crossed before the widest piece the run says the line once and no other
line of the walk's trace; crossed after it, nothing. The roundings' forms
are the same with and without the trace.

### Reports and tests

The patch's test: [opencascade-patch-tests.md](opencascade-patch-tests.md#5549).
