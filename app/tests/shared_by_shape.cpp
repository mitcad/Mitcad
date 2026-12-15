// SPDX-License-Identifier: MIT
// The view's edge and mesh copies found by their shape's data (mitcad#4664,
// view/SharedByShape.hpp), as OcctViewer::drawBody finds them for another
// place of a body instead of walking every body shown:
// - a shape's own object found as the same, and for the same data at
//   another place as a partner, never as the same;
// - another shape's data finds nothing, also when it is equal in size;
// - an object nobody keeps is not found, and the places of those let go
//   are swept, so that the index does not grow with every body ever drawn;
// - many bodies, each found at once with its own object.
#include <cstdio>
#include <memory>
#include <utility>
#include <vector>

#include <BRepPrimAPI_MakeBox.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "view/SharedByShape.hpp"

namespace {
int failures = 0;
void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "shared_by_shape.cpp:%d: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(expr) check((expr), #expr, __LINE__)

// What the view makes for a shape, as ViewEdges and MeshShading are.
struct Made {
  explicit Made(TopoDS_Shape shape) : m_source(std::move(shape)) {}
  const TopoDS_Shape& source() const { return m_source; }

private:
  TopoDS_Shape m_source;
};

using Index = mitcad::SharedByShape<Made>;

TopoDS_Shape box() { return BRepPrimAPI_MakeBox(10.0, 20.0, 30.0).Shape(); }

TopoDS_Shape movedBy(const TopoDS_Shape& shape, double x) {
  gp_Trsf move;
  move.SetTranslation(gp_Vec(x, 0.0, 0.0));
  return shape.Moved(TopLoc_Location(move));
}

void sameAndPartner() {
  Index index;
  const TopoDS_Shape body = box();
  const auto made = std::make_shared<const Made>(body);
  index.add(made);
  const Index::Found again = index.find(body);
  CHECK(again.same == made);
  CHECK(!again.partner);
  // The same data placed elsewhere (another occurrence of the body).
  const Index::Found placed = index.find(movedBy(body, 50.0));
  CHECK(!placed.same);
  CHECK(placed.partner == made);
  // Once a place of its own is made, each place finds its own.
  const TopoDS_Shape place = movedBy(body, 50.0);
  const auto madePlaced = std::make_shared<const Made>(place);
  index.add(madePlaced);
  CHECK(index.find(place).same == madePlaced);
  CHECK(index.find(body).same == made);
  CHECK(index.stored() == 2);
  // A move made again is a location of its own (OCCT compares locations by
  // their data, not their values): the same data at another place, as for
  // a body placed again; its own object is still to be made.
  const Index::Found again50 = index.find(movedBy(body, 50.0));
  CHECK(!again50.same);
  CHECK(again50.partner == made || again50.partner == madePlaced);
}

void otherDataFindsNothing() {
  Index index;
  const auto made = std::make_shared<const Made>(box());
  index.add(made);
  // An equal box made again has data of its own.
  const Index::Found other = index.find(box());
  CHECK(!other.same);
  CHECK(!other.partner);
  CHECK(!index.find(TopoDS_Shape()).same);
  // Nothing made is not stored.
  index.add(nullptr);
  index.add(std::make_shared<const Made>(TopoDS_Shape()));
  CHECK(index.stored() == 1);
}

void lettingGo() {
  Index index;
  const TopoDS_Shape body = box();
  auto made = std::make_shared<const Made>(body);
  index.add(made);
  made.reset();
  // Not kept: not found, its place let go at the look.
  CHECK(!index.find(body).same);
  CHECK(index.stored() == 0);
  // Many made and let go without a look at their shapes: swept as more
  // are added, never more stored than twice what is kept and a first
  // sweep's worth.
  std::vector<std::shared_ptr<const Made>> kept;
  for (int i = 0; i < 2000; ++i) {
    const auto shape = std::make_shared<const Made>(box());
    index.add(shape);
    if (i % 10 == 0) {
      kept.push_back(shape);
    }
  }
  CHECK(index.stored() <= 2 * kept.size() + 256);
  CHECK(index.stored() >= kept.size());
  for (const std::shared_ptr<const Made>& shape : kept) {
    CHECK(index.find(shape->source()).same == shape);
  }
}

void manyBodies() {
  // A design of many bodies, each in a component's occurrence: each body's
  // own object found, and a body placed a second time gets its partner.
  Index index;
  std::vector<std::shared_ptr<const Made>> bodies;
  constexpr int kBodies = 12600;
  bodies.reserve(kBodies);
  const TopoDS_Shape first = box();
  for (int i = 0; i < kBodies; ++i) {
    bodies.push_back(std::make_shared<const Made>(i == 0 ? first : movedBy(box(), i)));
    index.add(bodies.back());
  }
  int found = 0;
  for (const std::shared_ptr<const Made>& body : bodies) {
    found += index.find(body->source()).same == body ? 1 : 0;
  }
  CHECK(found == kBodies);
  CHECK(index.find(movedBy(first, -100.0)).partner == bodies.front());
  CHECK(index.stored() == static_cast<std::size_t>(kBodies));
}
} // namespace

MITCAD_BUNDLED_TEST(shared_by_shape) {
  sameAndPartner();
  otherDataFindsNothing();
  lettingGo();
  manyBodies();
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("shared by shape: ok\n");
  return 0;
}
