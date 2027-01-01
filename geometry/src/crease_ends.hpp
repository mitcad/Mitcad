// SPDX-License-Identifier: MIT
#pragma once

// Where a sheet's free edges cross its sharp creases, and the ends of a
// Thicken's wall there (mitcad#8161). Internal to the geometry library.

#include <map>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <Geom_Surface.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

namespace mitcad::geometry::detail {

// A vertex of a sheet's boundary at the end of a sharp crease: two free
// edges meet there, one on each of the crease's two faces.
struct CreaseCrossing {
  TopoDS_Vertex vertex;
  gp_Pnt at;
  gp_Dir along;        // the crease's direction there
  TopoDS_Edge free[2]; // the free edges, on
  TopoDS_Face face[2]; // these faces, with
  gp_Dir normal[2];    // these normals (the faces' orientations applied); from the crease the
  gp_Dir into[2];      // faces run this way
  bool square = false; // both free edges leave the crease at a right angle
};

// The crossings of the sheet's free edges with its sharp creases. Vertices
// where more than one crease ends are not among them (flat_wall() has those).
std::vector<CreaseCrossing> crease_crossings(const TopoDS_Shape& sheet);

// Whether a free edge crosses a crease other than at a right angle.
bool crosses_obliquely(const std::vector<CreaseCrossing>& crossings);

// The surfaces of the walls that stand on free edges of planar faces, by the
// edge's number in the sheet: given for both sides of a sheet, the two parts
// of a wall lie on one surface and can be made one face.
using WallSurfaces = std::map<int, occ::handle<Geom_Surface>>;

struct CreaseEnds {
  TopoDS_Shape solid;
  std::vector<std::pair<TopoDS_Face, TopoDS_Face>> replaced; // a face of the kernel's solid, and the one in its place
  std::vector<TopoDS_Face> added;                            // the ends across the creases
};

// The kernel's solid between `sheet` and its offset by `wall` along the
// faces' normals (BRepOffset_MakeOffset, thickening with the intersection
// join) with its ends at the crossings made exactly.
//
// The kernel lengthens or cuts the offset of each free edge up to the
// crease's offset. Two free edges that cross the crease at an angle get
// there at different points, and the kernel closes the triangle between
// them. On the outside of a crease that is a fin: past the crease there is
// no sheet that the lengthened edges would follow. Here the walls end where
// the free edges do, on the normals at the crossing, and the corner between
// the two normals is closed by a flat face square to the crease. On the
// inside, where the offsets are cut, each wall ends in the plane halfway
// between the two faces, and is the exact one there: the kernel joins the
// free edge and its shorter offset by straight lines that leave the normals.
// Flat faces in that plane close what lies between the two walls' ends, one
// from each crossing of the two to the next.
//
// Inside a crease with a face that is no plane the kernel's end stays: the
// surface between two walls that both follow the normals is no plane there.
//
// The same solid, with nothing replaced or added, where the kernel's walls
// are exact already. Nothing where its solid is not of that form or the new
// one is not sound; `why` then says what is wrong.
std::optional<CreaseEnds> with_crease_ends(const TopoDS_Shape& sheet, const TopoDS_Shape& solid, double wall,
                                           const std::vector<CreaseCrossing>& crossings, WallSurfaces& surfaces,
                                           std::string& why);

// Whether two sharp creases of the sheet or more end at one vertex of its
// boundary, as where its outline runs through a corner of a box, and a free
// edge leaves the crease beside it there other than at a right angle.
bool ends_creases_at_a_corner(const TopoDS_Shape& sheet);

struct FlatWall {
  TopoDS_Shape solid;
  std::vector<std::pair<TopoDS_Face, TopoDS_Face>> offsets; // a face of the sheet and its offset
  std::vector<std::pair<TopoDS_Face, TopoDS_Face>> walls;   // and the wall on a free edge of it
  std::vector<TopoDS_Face> ends;                            // the ends across the creases
};

// The solid between a sheet of flat faces and its offset by `wall` along the
// faces' normals, made face by face without the kernel's offset (W-676). At a
// corner of the boundary where several creases end, that one lengthens every
// offset to one point past the sheet, and gives no sound solid.
//
// The walls end as with_crease_ends() says, also where several creases end:
// on the outside a flat face square to each crease, two of them beside each
// other on the normal of the face between; on the inside each wall in the
// plane halfway between its crease's faces, and the face between two creases
// on the line where their two planes meet.
//
// Nothing where a face is not flat, where creases at one corner fold to both
// sides, where the walls on both sides of a face reach past that line on the
// inside and so cross each other, or where the solid is not sound or crosses
// itself; `why` then says what is wrong.
std::optional<FlatWall> flat_wall(const TopoDS_Shape& sheet, double wall, WallSurfaces& surfaces, std::string& why);

// The wall on one side of a sheet: the solid, and the copy of the sheet that
// it stands on (whose faces are among the solid's).
struct SheetSide {
  TopoDS_Shape sheet;
  TopoDS_Shape solid;
};

struct JoinedSides {
  // A face of the joined solid, and the one of a side's solid (0 the front,
  // 1 the back) that it was or, for a wall's two parts made one, begins with.
  struct Face {
    int side = 0;
    TopoDS_Face from;
    TopoDS_Face face;
  };
  TopoDS_Shape solid;
  std::vector<Face> faces;
};

// The solid of a sheet's walls to both sides: theirs without the sheet, joined
// at its free edges. The copies of the sheet have the same numbers, so the two
// share known edges and no boolean is needed. The two parts of a wall on one
// surface (WallSurfaces, or a plane) are one face, and straight edges that
// then run on in one line are one edge. Nothing where the solids do not stand
// on one sheet or the joined one is not sound; `why` then says what is wrong.
std::optional<JoinedSides> joined_sides(const SheetSide& front, const SheetSide& back, std::string& why);

} // namespace mitcad::geometry::detail
