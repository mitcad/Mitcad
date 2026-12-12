// SPDX-License-Identifier: MIT
// Port patch 4173: a rounding whose contact circle touches its face's outer
// edges within their tolerance gives one blend face and splits the face
// there (mitcad#4173).
//
// A block 50 x 50 x 10 with a pin of radius 2.5 and height 5 on its top,
// the pin's axis d from the sides x = 0 and y = 0, all of it at tolerance
// 1e-4 (as a body read from a file) or as built (edges of 1e-7, as the
// import's replay builds the body: the rounding's own tolerance of 1e-4
// holds there). The pin's foot is rounded with 2: the
// rounding's contact circle on the top has radius 4.5, so at d = 4.5 it
// touches both sides' top edges, at d = 4.5 - 1.8e-6 it runs past them by
// that much and at d = 4.5 + 1.8e-6 it stays that far inside. Within the
// edges' tolerance all three are the touching case: one torus, the top
// split into the main face and the corner piece between the corner, the
// two edges and the circle (4.5^2 - pi 4.5^2 / 4), which meet at the two
// touching points; the body two faces more than before and the same volume
// as the rounding clear of the edges (d = 6), which adds one face.
//
// Before the patch the circle 1.8e-6 past the edges was hatched as two arcs
// with slivers at the edges: two torus pieces and slivers of the top, an
// invalid result, or the rounding failed; at d = 4.5 the top was not split.

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

const double k_corner_piece = 4.5 * 4.5 - std::acos(-1.0) * 4.5 * 4.5 / 4.0;

// The block with the pin d from two of its sides, at tolerance 1e-4 or as
// built.
TopoDS_Shape block_with_pin(double d, bool as_read) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(50.0, 50.0, 10.0)).Shape();
  const TopoDS_Shape pin =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(d, d, 10.0), gp_Dir(0.0, 0.0, 1.0)), 2.5, 5.0).Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Fuse(block, pin).Shape();
  if (as_read) {
    ShapeFix_ShapeTolerance().SetTolerance(body, 1e-4);
  }
  return body;
}

struct Faces {
  int    tori      = 0;
  int    top       = 0;
  double small_top = 1e9;
};

Faces faces_of(const TopoDS_Shape& shape) {
  Faces out;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face&  face = TopoDS::Face(f.Current());
    BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() == GeomAbs_Torus) {
      ++out.tori;
    }
    if (surface.GetType() != GeomAbs_Plane || std::abs(surface.Plane().Location().Z() - 10.0) > 1e-6 ||
        std::abs(std::abs(surface.Plane().Axis().Direction().Z()) - 1.0) > 1e-9) {
      continue;
    }
    ++out.top;
    out.small_top = std::fmin(out.small_top, port::area_of(face));
  }
  return out;
}

TopoDS_Shape rounded_foot(double d, bool as_read) {
  const TopoDS_Shape body = block_with_pin(d, as_read);
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> foot = port::edges_where(body, [d](const gp_Pnt& p) {
    return std::abs(p.Z() - 10.0) < 1e-6 && std::abs(std::hypot(p.X() - d, p.Y() - d) - 2.5) < 1e-6;
  });
  CHECK(!foot.empty());
  const TopoDS_Shape result = port::rounded(body, foot, 2.0);
  CHECK(!result.IsNull());
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  const int before = port::count_of(body, TopAbs_FACE);
  const int after  = port::count_of(result, TopAbs_FACE);
  std::printf("pin %.7f from the sides (%s): %d faces before, %d after\n", d, as_read ? "as read" : "as built",
              before, after);
  CHECK(after == before + (d < 5.0 ? 2 : 1));
  return result;
}

void check_touching(bool as_read) {
  const TopoDS_Shape clear        = rounded_foot(6.0, as_read);
  const double       clear_volume = port::volume_of(clear);
  CHECK(faces_of(clear).tori == 1);
  CHECK(faces_of(clear).top == 1);
  for (const double d : {4.4999982, 4.5, 4.5000018}) {
    const TopoDS_Shape result = rounded_foot(d, as_read);
    const Faces        faces  = faces_of(result);
    const double       volume = port::volume_of(result);
    std::printf("pin %.7f: %d tori, %d top faces, corner piece %.6f (%.6f), volume %.6f (%.6f clear)\n", d,
                faces.tori, faces.top, faces.small_top, k_corner_piece, volume, clear_volume);
    CHECK(faces.tori == 1);
    CHECK(faces.top == 2);
    CHECK(std::abs(faces.small_top - k_corner_piece) <= 1e-4);
    CHECK(std::abs(volume - clear_volume) <= 1e-6 * clear_volume);
  }
}

void test_contact_circle_touching_outer_edges() {
  check_touching(true);
}

void test_contact_circle_touching_outer_edges_as_built() {
  check_touching(false);
}

// A disk of radius 30, 10 thick, with eight holes of radius 6 whose centres
// are 23 from its axis (reaching 29 from it), its top's outer edge rounded
// with 1: the contact circle on the top (radius 29) touches all eight holes'
// edges, edges of the face's inner wires. A touch on the edge of a hole cuts
// no piece off the face: the rounding is built as without the patch, its
// volume the disk's less the rounding's ring. (The patch's first versions
// split the circle at the eight touches: the rounding failed, and the same
// tangency in a reported flange's chamfer gave an open body.) The result is
// not checked for validity: without the patch the checker finds fault with
// the top's wires touching the holes too.
void test_contact_circle_touching_holes() {
  const double pi   = std::acos(-1.0);
  TopoDS_Shape disk = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), 30.0, 10.0).Shape();
  for (int k = 0; k < 8; ++k) {
    const double       t = k * pi / 4.0;
    const TopoDS_Shape hole =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(23.0 * std::cos(t), 23.0 * std::sin(t), 0.0), gp_Dir(0.0, 0.0, 1.0)),
                                 6.0, 10.0)
            .Shape();
    disk = BRepAlgoAPI_Cut(disk, hole).Shape();
  }
  const std::vector<TopoDS_Edge> rim = port::edges_where(disk, [](const gp_Pnt& p) {
    return std::abs(p.Z() - 10.0) < 1e-6 && std::abs(std::hypot(p.X(), p.Y()) - 30.0) < 1e-6;
  });
  CHECK(rim.size() == 1);
  const TopoDS_Shape result = port::rounded(disk, rim, 1.0);
  CHECK(!result.IsNull());
  // The disk less the holes, less the ring the rounding takes off: its
  // section 1 - pi / 4, its centroid 1 (10 - 3 pi) / (3 (4 - pi)) in from the rim.
  const double section  = 1.0 - pi / 4.0;
  const double centroid = 30.0 - (10.0 - 3.0 * pi) / (3.0 * (4.0 - pi));
  const double expected = pi * 30.0 * 30.0 * 10.0 - 8.0 * pi * 36.0 * 10.0 - 2.0 * pi * centroid * section;
  const double volume   = port::volume_of(result);
  std::printf("disk with holes touched by the rounding's contact: volume %.4f (%.4f)\n", volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-5 * expected);
}

} // namespace

MITCAD_PORT_TEST("4173", test_contact_circle_touching_outer_edges);
MITCAD_PORT_TEST("4173", test_contact_circle_touching_outer_edges_as_built);
MITCAD_PORT_TEST("4173", test_contact_circle_touching_holes);
