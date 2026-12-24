// SPDX-License-Identifier: MIT
#pragma once

// Whether two bodies share room, told from points and not from the result of
// their boolean (mitcad#6097).

#include <cstddef>
#include <functional>
#include <memory>
#include <optional>
#include <vector>

#include <Bnd_Box.hxx>
#include <IntTools_Context.hxx>
#include <Standard_Handle.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

class BOPAlgo_Builder;

namespace mitcad::analysis::detail {

// A body's solids with what tells whether a point lies inside them, made
// when a point is first asked for and kept for the body's other pairs.
class PointsInside {
public:
  explicit PointsInside(const TopoDS_Shape& solids);
  PointsInside(PointsInside&& other) noexcept;
  ~PointsInside();

  // The solid a line through the point says it lies inside, farther than
  // `depth` along the line from its boundary. Quick, but not proof alone:
  // the intersection of a line with a free-form face can miss a crossing,
  // and then an outside point may count as inside (a worm and its throated
  // wheel, clear of each other, had such points).
  std::optional<std::size_t> solid_at(const gp_Pnt& point, double depth);

  // Whether the point lies farther than `depth` from the solid's boundary
  // and on the inner side of the boundary where it is nearest: told without
  // a line. No where the nearest place does not tell the side (a vertex, a
  // sharp edge). Slow on free-form faces (it searches the whole of each near
  // one): for a point a line says is inside.
  bool well_inside(std::size_t solid, const gp_Pnt& point, double depth);

  // Both: the point is inside a solid, farther than `depth` from its
  // boundary.
  bool holds(const gp_Pnt& point, double depth);

  // The boxes of the body's faces, in TopExp_Explorer's order.
  const std::vector<Bnd_Box>& face_boxes();
  // What finds inner points of the body's faces, for all its pairs.
  const occ::handle<IntTools_Context>& context() const { return m_context; }

  // How many points were given to a solid classifier, no line telling, and
  // how many nearest places were looked for (for the tests): the two slow
  // questions.
  int classified() const;
  int measured() const;

private:
  class Solid;
  void make();

  TopoDS_Shape m_shape;
  bool m_made = false;
  std::vector<std::unique_ptr<Solid>> m_solids;
  bool m_boxed = false;
  std::vector<Bnd_Box> m_boxes;
  occ::handle<IntTools_Context> m_context;
};

// One body of a pair.
struct RoomBody {
  const TopoDS_Shape& solids; // each of positive volume (oriented_solids)
  const Bnd_Box& box;
  PointsInside& inside;
};

// Whether some point lies inside both bodies, farther than `depth` from the
// boundary of each: bodies that only touch have none. `boolean` is the
// pair's operation, whose section edges and split faces say where to look:
// - beside each section edge, on the inner side of both faces that cross
//   there;
// - under an inner point of each piece the boolean split a face into;
// - under up to ten points of each face it left whole and three along each
//   of its seams, so that a crossing it did not find at all is met too (one
//   point where no face of the other body comes near the face, which then
//   lies all inside it or all outside).
// Every point found that way is asked of both bodies' own solids, so a
// wrong section or a piece on the wrong side cannot make up an overlap.
// `stop` is asked between faces; the answer after a stop is no.
bool share_room(const RoomBody& a, const RoomBody& b, BOPAlgo_Builder& boolean, double depth,
                const std::function<bool()>& stop);

} // namespace mitcad::analysis::detail
