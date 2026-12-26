// SPDX-License-Identifier: MIT
#pragma once

// Booleans of a large body with a small tool that work only on the body's
// faces near the tool (modelled threads; a cut of a small tool into a body
// of thousands of faces, mitcad#3167). Internal to the geometry library.
//
// OCCT's booleans rebuild the whole shell of every solid whose faces they
// split, and its checker goes through every face: on a body of thousands
// of faces both take seconds to minutes (quadratic in the faces), however
// small the change. Here the faces whose bounding boxes do not reach the
// tool's stay as they are: the general fuse splits only the near faces and
// the tool's, the pieces are classified by the faces around them, and the
// result's shell is the far faces with the kept pieces; the checker sees
// only the faces that changed. A body of one solid with several shells (a
// hollow body's cavities) keeps them, each a shell of the result with its
// far faces (mitcad#3081); shells the tools join (a cavity opened to the
// outside or to another) are one shell of the result (mitcad#3167). When
// that cannot be done (several solids, a tool of several solids, a result
// that falls apart, a piece that cannot be classified), the ordinary
// boolean runs instead.

#include <cstddef>
#include <functional>
#include <optional>
#include <string>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <Bnd_Box.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Trsf.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

enum class LocalOperation { Cut, Fuse };

struct LocalResult {
  // The result with the body's face names carried and the tool's faces
  // named `tool_name`; split names are not numbered yet (FaceNamer::finish).
  ShapePtr shape;
  // Whether only the near faces took part.
  bool local = false;
};

// `body` (one solid) with `tool` (solids) cut out of it or fused to it.
// Without `edge_names` the result has its faces' names only
// (FaceNamer::shape_with_face_names): for a result that only goes on into
// another local boolean (a modelled thread's batches of grooves before the
// last, mitcad#2973).
LocalResult local_boolean(const Shape& body, const TopoDS_Shape& tool, LocalOperation operation,
                          const std::string& tool_name, bool edge_names = true);

// A tool with the name its faces get.
struct NamedTool {
  TopoDS_Shape shape;
  std::string name;
  // Where given, each piece of a face of `shape` gets that face's names
  // here instead of `name` (a Shape holding `shape`'s faces: a boolean's
  // tool, local_boolean_named).
  const Shape* names = nullptr;
};

// `body` with each of `tools` cut out of it or fused to it, as
// local_boolean with each in turn would make it, in one local boolean
// where that can be done (mitcad#843: the threads of several faces far
// apart on a large body): each tool one solid, their boxes apart from each
// other's (no two touch or overlap, so the classification by the faces
// around each piece holds), and the local boolean possible with them all.
// Otherwise local_boolean with each in turn, in their order. `merged`,
// when given, tells whether they went in one. Without `edge_names` the
// result has its faces' names only, as local_boolean's.
ShapePtr local_boolean_all(const Shape& body, const std::vector<NamedTool>& tools, LocalOperation operation,
                           bool* merged = nullptr, bool edge_names = true);

// `body` (one solid) with the solids of `tool` cut out of it or fused to it
// on the body's faces near them only, for boolean() on a body of many faces
// (mitcad#3167: a hole cut into a rod threaded over a metre, about 16 000
// faces, went through the whole body and its face merge, far past the time
// the thread itself took). Each piece of a face keeps the face's names (the
// body's or the tool's own), split names are numbered (FaceNamer::finish)
// and the faces that changed are checked (require_valid_near). Null where
// it cannot be done so (local_boolean's conditions, the tool's solids'
// boxes meeting each other, a tool with faces outside its solids, a result
// the check does not take) or where no piece of the tool's faces is kept
// (the tool changes nothing of the body here): the caller then runs the
// ordinary boolean.
ShapePtr local_boolean_named(const Shape& body, const Shape& tool, LocalOperation operation, const char* what);

// The fewest faces of a body that boolean() cuts by a tool locally
// (local_boolean_named); below them the ordinary boolean, with its face
// merge and its retries, takes a few seconds at most. Tests lower it to try
// a smaller body; set_local_cut_faces gives the value it replaced.
int local_cut_faces();
int set_local_cut_faces(int faces);

// Counts over the process so far (tests and traces, mitcad#3081): the
// local booleans that took only the near faces, and the groups of a tool's
// pieces among them whose state a point in the whole body gave (a ray
// through all its faces, a time that grows with the body) because no
// section edge of any of their pieces told it by the angles.
struct LocalCounts {
  std::size_t local = 0;
  std::size_t tool_groups_by_point = 0;
  // Those of them made by local_boolean_named (boolean()'s, mitcad#3167).
  std::size_t named = 0;
  // The tools' faces left out of the intersection because they can meet no
  // near face of the body (leave_out_clear_faces, mitcad#3167).
  std::size_t tool_faces_left_out = 0;
  // Why the others went in: a near face not on a cylinder within the
  // face's box; at a near face on a cylinder, the face's points on both
  // sides of it, the bounds not showing the side its points lie on, or a
  // surface whose points are not bounded.
  std::size_t kept_near_other = 0;
  std::size_t kept_crossing = 0;
  std::size_t kept_unproven = 0;
  std::size_t kept_unbounded = 0;
};
LocalCounts local_counts();

// Whether the local boolean leaves out of its intersection the tools'
// faces that can meet none of the body's near faces (mitcad#3167): their
// boxes apart from every near face's, or, at a near face on a cylinder,
// the face wholly inside or wholly outside the cylinder by its surface's
// poles (a modelled thread's groove roots and tops at the rod's side). The
// result is the same either way; on by default. Tests turn it off to
// compare; set_leave_out_clear_faces gives the value it replaced.
bool leave_out_clear_faces();
bool set_leave_out_clear_faces(bool on);

// Whether the faces are valid (OCCT's checker on these faces only) and the
// shell around them closed and consistently oriented: every edge of the
// changed faces is shared by two faces of the result that run along it in
// opposite directions. Throws like require_valid otherwise.
void require_valid_near(const TopoDS_Shape& result, const TopoDS_Shape& changed, const char* operation);

// require_valid_near without OCCT's checker on the changed faces: the shell
// around them closed and consistently oriented only, for faces checked
// already (a thread's whole faces, which detail::join_surface_pieces
// checks as it joins them).
void require_closed_near(const TopoDS_Shape& result, const TopoDS_Shape& changed, const char* operation);

// One tool's cut placed at the tool's copies (mitcad#6079, local_placed.cpp).

// The box a local boolean finds the body's faces near a tool with.
Bnd_Box local_tool_box(const TopoDS_Shape& tool);

// A face a local boolean made, with the body's face it is a piece of (its
// index), or -1 for a piece of the tool's.
struct LocalPiece {
  TopoDS_Face face;
  int origin = -1;
};

// A tool's local boolean and what it did to the body.
struct LocalPieces {
  // The result with its faces' names only, as local_boolean's without
  // `edge_names`.
  ShapePtr shape;
  // The result's faces that are not the body's as they were.
  std::vector<LocalPiece> made;
  // The body's faces near the tool (their indices): those the result no
  // longer holds as they were, and those it does.
  std::vector<int> taken;
  std::vector<int> near_kept;
};

// local_boolean with one tool, of a body of any size, telling what it did.
// Nothing where it cannot be done locally, or where local_boolean would run
// the ordinary boolean and a face of the result is both the body's and the
// tool's: the ordinary one gives it the names of both.
std::optional<LocalPieces> local_boolean_pieces(const Shape& body, const NamedTool& tool, LocalOperation operation);

// A copy of a tool: the rigid move that takes the tool onto it, the moved
// tool (its box is read, so the tool only located there does), the name its
// faces get and a box round all the tool can change (tighter than its
// surfaces' poles tell).
struct PlacedCopy {
  gp_Trsf move;
  TopoDS_Shape tool;
  std::string name;
  Bnd_Box reach;
};

struct PlacedResult {
  // The body with the tool and the placed copies applied, its faces' names
  // only.
  ShapePtr shape;
  // Which copies are applied; the caller applies the others.
  std::vector<bool> placed;
  // Why the first of the others was not, in a word for the trace.
  std::string refused;
};

// Runs work(0) to work(count - 1), side by side or in turn. A work that
// throws is left out; a cancel request is thrown on.
using SideBySide = std::function<void(std::size_t count, const std::function<void(std::size_t)>& work)>;

// `body` with `tool` and its copies cut out of it or fused to it, the
// boolean run for the tool only: where the body round a copy is the body
// round the tool, moved, the faces the boolean made there are moved to the
// copy and take the place of the body's faces they were made from. (The
// grooves of a hundred alike holes were intersected with each hole's wall
// anew.) A face the boolean changed only within its outline (the block's
// top the holes share, its edge at the hole cut by grooves that run out
// through it, mitcad#6091) keeps its other wires and gets the changed ones,
// moved, in place of its own at each copy. That is checked, not assumed:
// every face the boolean took has its counterpart at the copy, on the same
// surface with the same edges (a face changed within its outline: the same
// wires where it changed and the same edges near the copy), any other face
// near the copy is the counterpart of one the tool left alone, and the
// result is closed. A copy where it does not hold is left to the caller.
// The reaches of the tool (`reach`) and of its copies must be apart from
// each other. Nothing where local_boolean_pieces gives nothing.
std::optional<PlacedResult> local_boolean_placed(const Shape& body, const NamedTool& tool, const Bnd_Box& reach,
                                                 const std::vector<PlacedCopy>& copies, LocalOperation operation,
                                                 const SideBySide& side_by_side);

// Writes why the kernel's boolean failed (the errors and warnings of its
// report, with the box of the shapes they name) to standard error, where the
// import's or the booleans' trace is on (MITCAD_IMPORT_TRACE,
// MITCAD_BOOLEAN_TRACE; mitcad#6282: a cut's own message is only that it
// failed). Defined in boolean.cpp.
void trace_failed_boolean(BRepAlgoAPI_BooleanOperation& operation);

} // namespace mitcad::geometry::detail
