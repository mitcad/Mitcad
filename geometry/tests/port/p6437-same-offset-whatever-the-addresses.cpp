// SPDX-License-Identifier: MIT
// Port patch 6437 (mitcad#6437): the same body gives the same offset, whatever
// the addresses of its faces and edges in memory.
//
// Maps of shapes give their keys in the order of the keys' addresses, which
// differ from run to run, and the offset (BRepOffset_MakeOffset) let that order
// decide. Copies of one body, all kept, have other addresses each, so offsets of
// them in one process differ as those of several runs do:
// - a block with a rounded edge, 0.5 out with the top given 1 and the rounding,
//   which goes on from it smoothly, 2: both take one of the two, the first
//   one's in the body's order (the rounding's here). Without the patch, of 12
//   copies 5 to 7 came out with the one and the others with the other, 27420
//   or 29318 mm3 with sharp joins;
// - a box 1 out with arc joins: the 26 faces of the offset in one order.
//   Without the patch 12 copies gave 12 orders.
// - a box with two grooves in one side, 2 in with sharp joins: the grooves split
//   the edge of that side and the bottom in three, which share the section of the
//   two offsets, and two of them get copies of it. The section and the copies
//   come in one order in the list of the side's offset, which the 2D
//   intersections take its edges from. Without the patch the copies came in
//   either order (the reported offset, whose edges run along each other there,
//   had one of two shapes for it).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgo_AsDes.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepOffset_Analyse.hxx>
#include <BRepOffset_Inter3d.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepOffset_Offset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GeomAbs_JoinType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Message_ProgressRange.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr int kCopies = 12;

// Copies of the body, none given back before the last is made: each has its
// faces and edges at addresses of their own.
std::vector<TopoDS_Shape> copies_of(const TopoDS_Shape& body) {
  std::vector<TopoDS_Shape> copies;
  for (int i = 0; i < kCopies; ++i) {
    copies.push_back(BRepBuilderAPI_Copy(body).Shape());
  }
  return copies;
}

// The middles of the shape's edges, face by face, in the shape's order.
std::vector<double> order_of(const TopoDS_Shape& shape) {
  std::vector<double> order;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
      order.insert(order.end(), {middle.X(), middle.Y(), middle.Z()});
    }
  }
  return order;
}

bool same(const std::vector<double>& a, const std::vector<double>& b) {
  return a.size() == b.size() &&
         std::equal(a.begin(), a.end(), b.begin(), [](double x, double y) { return std::abs(x - y) < 1e-6; });
}

// A block 40 x 30 x 20 with its top edge at x = 0 rounded 5.
TopoDS_Shape block_with_a_rounded_edge() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(40.0, 30.0, 20.0).Shape();
  return port::rounded(block, port::edges_where(block, [](const gp_Pnt& p) {
                         return std::abs(p.X()) < 1e-6 && std::abs(p.Z() - 20.0) < 1e-6;
                       }),
                       5.0);
}

// The block 0.5 out, its top given `top` and its rounding `rounding`; null when
// the offset is not done.
TopoDS_Shape block_offset(const TopoDS_Shape& block, double top, double rounding, GeomAbs_JoinType join) {
  BRepOffset_MakeOffset maker;
  maker.Initialize(block, 0.5, 1e-7, BRepOffset_Skin, false, false, join);
  int given = 0;
  for (TopExp_Explorer f(block, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Cylinder) {
      maker.SetOffsetOnFace(face, rounding);
      ++given;
    } else if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 0.5 &&
               std::abs(surface.Plane().Location().Z() - 20.0) < 1e-6) {
      maker.SetOffsetOnFace(face, top);
      ++given;
    }
  }
  CHECK(given == 2);
  maker.MakeOffsetShape();
  return maker.IsDone() ? maker.Shape() : TopoDS_Shape();
}

void test_smooth_faces_given_two_offsets_take_the_first_ones() {
  const TopoDS_Shape block = block_with_a_rounded_edge();
  CHECK(!block.IsNull() && port::valid(block));
  if (block.IsNull()) {
    return;
  }
  // The first of the two in the block's order.
  double first = 0.0;
  for (TopExp_Explorer f(block, TopAbs_FACE); f.More() && first == 0.0; f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Cylinder) {
      first = 2.0;
    } else if (std::abs(surface.Plane().Axis().Direction().Z()) > 0.5 &&
               std::abs(surface.Plane().Location().Z() - 20.0) < 1e-6) {
      first = 1.0;
    }
  }
  const std::vector<TopoDS_Shape> copies = copies_of(block);
  for (const GeomAbs_JoinType join : {GeomAbs_Intersection, GeomAbs_Arc}) {
    const TopoDS_Shape expected = block_offset(block, first, first, join);
    CHECK(port::valid(expected));
    const double volume = expected.IsNull() ? 0.0 : port::volume_of(expected);
    int others = 0;
    for (const TopoDS_Shape& copy : copies) {
      const TopoDS_Shape made = block_offset(copy, 1.0, 2.0, join);
      if (made.IsNull() || !port::valid(made) || std::abs(port::volume_of(made) - volume) > 1e-3) {
        ++others;
      }
    }
    if (others > 0) {
      std::fprintf(stderr, "%s joins: %d of %d copies not offset to %.3f mm3\n",
                   join == GeomAbs_Arc ? "arc" : "sharp", others, kCopies, volume);
    }
    CHECK(others == 0);
  }
}

void test_box_offset_with_arcs_has_its_faces_in_one_order() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(10.0, 20.0, 30.0).Shape();
  std::vector<double> first;
  int others = 0;
  for (const TopoDS_Shape& copy : copies_of(box)) {
    BRepOffset_MakeOffset maker;
    maker.Initialize(copy, 1.0, 1e-7, BRepOffset_Skin, false, false, GeomAbs_Arc);
    maker.MakeOffsetShape();
    CHECK(maker.IsDone());
    if (!maker.IsDone()) {
      return;
    }
    // The box's six faces, twelve quarter tubes and eight corners.
    CHECK(port::count_of(maker.Shape(), TopAbs_FACE) == 26);
    const std::vector<double> order = order_of(maker.Shape());
    if (first.empty()) {
      first = order;
    }
    others += same(first, order) ? 0 : 1;
  }
  if (others > 0) {
    std::fprintf(stderr, "%d of %d copies with their faces in another order than the first\n", others, kCopies);
  }
  CHECK(others == 0);
}

// A box 120 x 96 x 60 with two grooves of radius 5 cut into its side at y = -48,
// from below the bottom up to z = 32, the seams outside the box.
TopoDS_Shape box_with_two_grooves() {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-60, -48, 0), 120.0, 96.0, 60.0).Shape();
  for (const double x : {-20.0, 20.0}) {
    const gp_Ax2 axis(gp_Pnt(x, -48, -10), gp_Dir(0, 0, 1), gp_Dir(0, -1, 0));
    body = BRepAlgoAPI_Cut(body, BRepPrimAPI_MakeCylinder(axis, 5.0, 42.0).Shape()).Shape();
  }
  return body;
}

// The edges the offset of the grooved side gets from the sections with the other
// faces' offsets (BRepOffset_MakeOffset's step, sharp joins, 2 in), in the order
// of its list, each as the numbers of the body's edges it is an image of (the
// copies lie on one curve and are told apart by those alone).
std::vector<int> sections_of_the_side(const TopoDS_Shape& body) {
  constexpr double kOffset = -2.0;
  constexpr double kTol = 1e-7;
  BRepOffset_Analyse analyse(body, 1e-6);
  NCollection_DataMap<TopoDS_Shape, TopoDS_Shape, TopTools_ShapeMapHasher> targets;
  NCollection_DataMap<TopoDS_Shape, BRepOffset_Offset, TopTools_ShapeMapHasher> offsets;
  TopoDS_Shape side;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    offsets.Bind(face, BRepOffset_Offset(face, kOffset, targets, false, GeomAbs_Intersection));
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Y()) > 0.5 &&
        std::abs(surface.Plane().Location().Y() + 48.0) < 1e-6) {
      side = face;
    }
  }
  CHECK(!side.IsNull());
  if (side.IsNull()) {
    return {};
  }
  const occ::handle<BRepAlgo_AsDes> found = new BRepAlgo_AsDes();
  NCollection_DataMap<TopoDS_Shape, TopoDS_Shape, TopTools_ShapeMapHasher> extended;
  NCollection_DataMap<TopoDS_Shape, TopoDS_Shape, TopTools_ShapeMapHasher> images;
  NCollection_List<TopoDS_Shape> failed;
  BRepOffset_Inter3d sections(found, TopAbs_IN, kTol);
  sections.ConnexIntByInt(body, offsets, analyse, extended, images, failed, Message_ProgressRange());
  CHECK(failed.IsEmpty());
  TopoDS_Shape offset = offsets(side).Face();
  if (extended.IsBound(offset)) {
    offset = extended(offset);
  }
  CHECK(found->HasDescendant(offset));
  std::vector<int> order;
  if (!found->HasDescendant(offset)) {
    return order;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(body, TopAbs_EDGE, edges);
  for (NCollection_List<TopoDS_Shape>::Iterator section(found->Descendant(offset)); section.More(); section.Next()) {
    for (int i = 1; i <= edges.Extent(); ++i) {
      if (!images.IsBound(edges(i))) {
        continue;
      }
      for (TopExp_Explorer piece(images(edges(i)), TopAbs_EDGE); piece.More(); piece.Next()) {
        if (piece.Current().IsSame(section.Value())) {
          order.push_back(i);
          break;
        }
      }
    }
    order.push_back(0);
  }
  return order;
}

void test_copies_of_a_shared_section_come_in_one_order() {
  const TopoDS_Shape box = box_with_two_grooves();
  CHECK(!box.IsNull() && port::valid(box));
  std::vector<int> first;
  int others = 0;
  for (const TopoDS_Shape& copy : copies_of(box)) {
    const std::vector<int> order = sections_of_the_side(copy);
    // The top, the two ends and three times the bottom, and the grooves' walls
    // and flat ends.
    CHECK(std::count(order.begin(), order.end(), 0) >= 6);
    if (first.empty()) {
      first = order;
    }
    others += order == first ? 0 : 1;
  }
  if (others > 0) {
    std::fprintf(stderr, "%d of %d copies with the side's sections in another order than the first\n", others, kCopies);
  }
  CHECK(others == 0);
}

} // namespace

MITCAD_PORT_TEST("6437", test_smooth_faces_given_two_offsets_take_the_first_ones);
MITCAD_PORT_TEST("6437", test_box_offset_with_arcs_has_its_faces_in_one_order);
MITCAD_PORT_TEST("6437", test_copies_of_a_shared_section_come_in_one_order);
