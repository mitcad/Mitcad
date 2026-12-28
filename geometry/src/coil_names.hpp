// SPDX-License-Identifier: MIT
#pragma once

// The names a coil's faces had before they were built in pieces
// (mitcad#7056). Internal to the geometry library.

#include <map>
#include <string>
#include <vector>

#include <NCollection_DataMap.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>

#include "mitcad/geometry/shape.hpp"

// A coil whose section has a side along the axis is built with every face
// in pieces of a third of a turn, `F2:side0#0`, `F2:side0#1`, …
// (mitcad#4461). Before, each was one face, `F2:side0`, numbered only where
// something split it. Neither the names nor their numbers tell which of the
// two a saved reference means: `F2:side0#1` is the second third, or the
// second piece a slot left.
//
// So a coil of a design saved before it had the choice (`whole_names`, set
// when the design is read, core/model/src/file/coil_names.rs) gives each
// piece a second name with the old meaning, in a role of its own:
// `F2:side0_whole`. The name goes along with the first one through
// every operation, and FaceNamer::finish() numbers it as the whole face was
// numbered: pieces that touch count as one face, and nothing is numbered
// where there is one. A face made on a coil's face or edge
// (`F3:chamfer(E{F2:side0#0|F2:side2#0})`, `inst1(F2:side0#4)`) gets the
// second name likewise (`F3:chamfer(E{F2:side0_whole|F2:side2_whole})`).
// The second names sort after the first ones ('_' comes after '#'), so that
// edges and vertices keep the names they have. References are found by them
// in the model (core/model/src/features/coil_sides.rs).
namespace mitcad::geometry::detail {

// Whether a name is, or holds, a numbered piece of a coil's side
// (`side<number>#`), at any depth.
bool names_coil_side(const std::string& name);

// Whether a name is, or holds, a whole coil side (`side<number>_whole`).
bool names_whole_side(const std::string& name);

// The names with the whole side's beside each `<feature>:side<number>`, for
// a coil's own faces: without the piece's number for a coil built in pieces
// (`in_pieces`), with it (`side0_whole#1`) for one whose faces were always
// numbered so.
NameList with_whole_sides(const std::string& feature, const NameList& names, bool in_pieces);

// The whole names that belong to the names seen beside them.
class WholeNames {
public:
  // Notes which whole name each of a face's other names has beside it.
  void note(const NameList& names);
  bool empty() const { return m_whole.empty(); }
  // The name with each name in it that has a whole one replaced by that;
  // the name itself where there is none.
  std::string of(const std::string& name) const;
  // Adds the whole names of the face's names that have none beside them. A
  // numbered name is left: its number is not the whole face's.
  void add_to(NameList& names) const;

private:
  std::map<std::string, std::string> m_whole;
};

// Which faces of a result were one face before the coil was built in
// pieces.
class WholeFaces {
public:
  // The result's faces and the names of each, the whole ones too, before
  // they are numbered. Both are only read, while this lives.
  WholeFaces(const ShapeMap& faces, const std::vector<NameList>& names);
  // The faces that were one, as positions in `faces`: the positions in the
  // result's faces of those that hold the whole name `name`.
  //
  // Two that share an edge were one where none of their own names of the
  // coil's side are alike: two pieces a cut left of one third have the same.
  //
  // Those made on an edge can have the same own name though the thirds alone
  // part them: a bevel turns the corner between two thirds with a small face
  // of its own, named by the edges of both, and a rounding is cut where each
  // of the two sides goes on in its next third, a little apart. And other
  // names can hide a real division: a bevel along a cylinder has a face for
  // each piece of the cylinder's. So they were one where the thirds alone
  // made the edge between them (made_by_the_thirds).
  std::vector<std::vector<std::size_t>> groups(const std::string& name, const std::vector<int>& faces);

private:
  const NameList& names_of(int face) const { return m_names[static_cast<std::size_t>(face)]; }
  // Whether the faces are one, or hold one whole name: pieces of one old
  // face. `thirds`: two of them are of different thirds.
  bool pieces_of_one(const std::vector<int>& faces, bool& thirds) const;
  // Whether the edge between two faces that hold the whole name `name` was
  // not there before the pieces: at each end of it the faces around are
  // pieces of one old face; with `same_names` (the two have an own name in
  // common), at one end of different thirds.
  bool made_by_the_thirds(const TopoDS_Shape& edge, const std::string& name, bool same_names);

  const ShapeMap& m_faces;
  const std::vector<NameList>& m_names;
  // The faces at each vertex, found when they are first asked for.
  NCollection_DataMap<TopoDS_Shape, std::vector<int>, TopTools_ShapeMapHasher> m_at_vertex;
};

} // namespace mitcad::geometry::detail
