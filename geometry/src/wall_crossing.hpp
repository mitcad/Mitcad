// SPDX-License-Identifier: MIT
#pragma once

// The check of a shell's built wall for faces that cross each other or that
// came out broken (mitcad#6761). OCCT's checker (BRepCheck) looks at each
// face, wire and shell alone: a wall whose inside faces cross where they
// share no edge, or a face of which no triangle can be made, passes it.
// Internal to the geometry library; faceops.cpp's shell uses it.

#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace mitcad::geometry::detail {

// What the shell says of them: the refusal of a wall whose faces cross, and
// the notes (warnings) of a wall kept with faces that cannot be drawn; and
// the refusal of a wall whose offset faces do not close up, with the edges
// where they most likely do not (faceops.cpp, fading_creases_refusal).
// A wall whose check did not finish has a note too (mitcad#7333), but not
// where only the sections at a face that cannot be drawn were left: that face
// has its own note.
// The model lists all five for the translations: shell.rs,
// GEOMETRY_WALL_CHECKS.
inline constexpr const char* kWallFacesCross =
    "shell failed; the inside of the wall would cross itself where the walls of the painted faces meet";
inline constexpr const char* kWallFaceUndrawn =
    "the geometry kernel built the wall of a face broken, so it cannot be drawn there; try another wall thickness";
inline constexpr const char* kWallFacesUndrawn =
    "the geometry kernel built the walls of some faces broken, so they cannot be drawn there; try another wall "
    "thickness";

inline constexpr const char* kCreaseFadesOut =
    "shell failed; the offset faces do not close up, most likely along the painted edges: the angle between the "
    "faces there fades out towards an end of the edge, which the geometry kernel's offset often cannot follow";

inline constexpr const char* kWallUnchecked =
    "the check of the wall for faces that cross each other did not finish; look for them with Check Geometry";

// How long the check may take, in seconds: a wall is not held for its check.
inline constexpr double kWallCheckSeconds = 5.0;

struct WallFaults {
  // Faces that cross: the refusal as placed_error() gives it, its places the
  // faces of the body whose walls they are (the names in
  // <feature>:offset(<face>)) and a point of the crossing; empty where none
  // do.
  std::string crossing;
  // Faces that cannot be drawn: the note (one of the two above) and the faces
  // of the body whose walls they are; empty where every face can.
  std::string undrawn;
  std::vector<ErrorPlace> undrawn_places;
  // The check ended before it had looked at every face (its time ran out or
  // the kernel raised an error in it): what is above is what it had found.
  // Not set where only sections with the faces of `undrawn` were left, which
  // it looks at last.
  bool unfinished = false;
};

// The faults of `wall` (the shell `feature` of `body`, its thickest wall
// `thickness`), looked for no longer than `seconds`; `unfinished` where it did
// not come to its end.
//
// The faces looked at are those the shell made (on a surface that no face of
// `body` lies on) and the faces of `body` left beside them; two faces of
// `body` are not compared. They are triangulated on a copy, and only pairs of
// faces whose triangles overlap are looked at further, on the faces themselves
// at the places where the triangles meet, so that a sound wall costs little
// more than one triangulation. (Not by the geometry kernel's section of the
// two whole faces, which takes many seconds where they touch along a curve,
// mitcad#7401: only a face without triangles is looked at so.)
// A pair crosses where one face passes through the other at a point of both,
// inside both and away from their edges (past the edges' tolerances),
// and reaches farther than a hundredth of the wall beyond it on both sides:
// measured across the section, not along the faces. Faces that only touch,
// or that meet nearly smoothly along an edge a little off their section
// (where a micrometre between the surfaces moves the section far), do not
// count.
//
// A face the shell made cannot be drawn where the kernel can make no
// triangles of it at two deviations, the second a quarter of the first (the
// 3D view leaves such a face out, and shows what lies behind it); a strip
// narrower than a tenth of the wall is not judged so.
WallFaults wall_faults(const std::string& feature, const Shape& body, const Shape& wall, double thickness,
                       double seconds = kWallCheckSeconds);

} // namespace mitcad::geometry::detail
