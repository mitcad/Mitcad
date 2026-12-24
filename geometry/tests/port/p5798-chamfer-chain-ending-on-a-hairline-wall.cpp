// SPDX-License-Identifier: MIT
// Port patch 5798: a chamfer chain ending on a hairline wall face, the face
// at the end cutting the bevel back on the wall before it (mitcad#5798).
//
// A block 60 x 60 x 20 with a pocket 10 deep. The pocket's wall x = 50 goes
// on in a face only 0.0002 wide, turned 1e-4 or 6.7e-4 rad from it (a
// hairline sliver, as a cut that all but meets an earlier wall leaves), and
// the next wall turns off beyond it at 90 or 45 degrees. Only the wall's
// rim and the sliver's, one tangent chain, are chamfered with 1.1 or 2.5 as
// MitCad chamfers. The chain ends at the sliver's far end, where the next
// wall, grown past its edge, cuts the bevel: as the sliver turns, the
// sliver's piece of the chamfer starts a little further on along the top
// (the size times the angle), and the cut crosses the top contact before
// it, in the wall's piece or past its end (up to the chamfer's size back
// where the next wall turns off at 45 degrees). Without the patch the end
// is refused ("OneCorner : bouchon non ecrit") in every variant but the
// 90-degree corner with the sliver turned 1e-4 rad and the chamfer 1.1,
// whose cut still crosses the sliver's piece; with it the sliver's piece
// is taken onto the wall's piece's surface and runs along the cut.
//
// Each result is valid and is the exact one: the block less the chamfer's
// wedge (the triangle size x size at the rim along the wall from y = 10)
// on the pocket's side of the next wall's plane, the two holding the same
// material within 0.001 mm^3.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_Map.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kSliver = 0.0002; // the hairline wall's width

struct Variant {
  const char* name;
  double      tilt;        // the sliver's turn from the wall it continues, rad
  bool        right_angle; // the next wall at 90 degrees, else at 45
  double      size;        // the chamfer's
};

// The sliver's far end, where the next wall starts.
gp_Pnt2d sliver_end(const Variant& v) {
  return gp_Pnt2d(50.0 - kSliver * std::sin(v.tilt), 30.0 + kSliver * std::cos(v.tilt));
}

// The next wall's other end.
gp_Pnt2d next_corner(const Variant& v) {
  return v.right_angle ? gp_Pnt2d(10.0, 30.0002) : gp_Pnt2d(30.0, 50.0002);
}

TopoDS_Shape cut(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  if (a.IsNull() || b.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut op(a, b);
  return op.IsDone() ? op.Shape() : TopoDS_Shape();
}

// The prism of a closed polygon along a vector.
TopoDS_Shape prism_of(const std::vector<gp_Pnt>& outline, const gp_Vec& along) {
  BRepBuilderAPI_MakePolygon polygon;
  for (const gp_Pnt& p : outline) {
    polygon.Add(p);
  }
  polygon.Close();
  if (!polygon.IsDone()) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakeFace face(polygon.Wire(), true);
  if (!face.IsDone()) {
    return TopoDS_Shape();
  }
  BRepPrimAPI_MakePrism prism(face.Face(), along);
  return prism.IsDone() ? prism.Shape() : TopoDS_Shape();
}

// The block with the pocket and the hairline wall.
TopoDS_Shape pocketed_block(const Variant& v) {
  const gp_Pnt2d      end = sliver_end(v);
  std::vector<gp_Pnt> outline = {gp_Pnt(10.0, 10.0, 20.0), gp_Pnt(50.0, 10.0, 20.0), gp_Pnt(50.0, 30.0, 20.0),
                                 gp_Pnt(end.X(), end.Y(), 20.0)};
  if (v.right_angle) {
    outline.emplace_back(10.0, 30.0002, 20.0);
  } else {
    outline.emplace_back(30.0, 50.0002, 20.0);
    outline.emplace_back(10.0, 50.0, 20.0);
  }
  const TopoDS_Shape pocket = prism_of(outline, gp_Vec(0.0, 0.0, -10.0));
  const TopoDS_Shape block  = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 60.0, 60.0, 20.0).Shape();
  return cut(block, pocket);
}

// The wall's rim and the sliver's: the top edges along x = 50 up to the
// sliver's end.
std::vector<TopoDS_Edge> chain_of(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - 20.0) < 1.0e-6 && std::abs(p.X() - 50.0) < 1.0e-3 && p.Y() > 10.5 && p.Y() < 30.5;
  });
}

// The edges chamfered as MitCad chamfers: tangent edges in one chain, the
// chains stopping where their edges turn unless the next edge is chamfered
// too.
TopoDS_Shape chamfered_as_mitcad(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double size) {
  BRepFilletAPI_MakeChamfer                              chamfer(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (const TopoDS_Edge& edge : edges) {
    selected.Add(edge);
  }
  chamfer.StopChainsAtTurns(selected);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(size, edge);
    }
  }
  return port::built(chamfer, "chamfer");
}

// The exact result: the block less the wedge along the rim from y = 10 (run
// 1 into the pocket and 1 above the top, where there is no material), cut
// off by the next wall's plane through the sliver's end.
TopoDS_Shape exact_result(const TopoDS_Shape& body, const Variant& v) {
  const double       d     = v.size;
  const TopoDS_Shape wedge = prism_of({gp_Pnt(49.0, 10.0, 21.0), gp_Pnt(51.0 + d, 10.0, 21.0),
                                       gp_Pnt(50.0, 10.0, 20.0 - d), gp_Pnt(49.0, 10.0, 20.0 - d)},
                                      gp_Vec(0.0, 30.0, 0.0));
  // The material's side of the next wall's plane (to the right of the wall
  // run from the sliver's end, the pocket lying on its left).
  const gp_Pnt2d end    = sliver_end(v);
  const gp_Pnt2d corner = next_corner(v);
  const gp_Vec2d u(end, corner);
  const gp_Vec2d dir    = u.Normalized();
  const gp_Vec2d side   = gp_Vec2d(dir.Y(), -dir.X()) * 60.0;
  const gp_Pnt2d start  = end.Translated(dir * -40.0);
  const TopoDS_Shape beyond =
    prism_of({gp_Pnt(start.X(), start.Y(), -10.0), gp_Pnt(corner.X(), corner.Y(), -10.0),
              gp_Pnt(corner.X() + side.X(), corner.Y() + side.Y(), -10.0),
              gp_Pnt(start.X() + side.X(), start.Y() + side.Y(), -10.0)},
             gp_Vec(0.0, 0.0, 40.0));
  return cut(body, cut(wedge, beyond));
}

void test_chain_ending_on_a_hairline_wall() {
  const Variant variants[] = {
    {"90 degrees, turned 1e-4, 1.1", 1.0e-4, true, 1.1},  {"90 degrees, turned 1e-4, 2.5", 1.0e-4, true, 2.5},
    {"45 degrees, turned 1e-4, 1.1", 1.0e-4, false, 1.1}, {"45 degrees, turned 1e-4, 2.5", 1.0e-4, false, 2.5},
    {"90 degrees, turned 6.7e-4, 1.1", 6.7e-4, true, 1.1}, {"90 degrees, turned 6.7e-4, 2.5", 6.7e-4, true, 2.5},
    {"45 degrees, turned 6.7e-4, 1.1", 6.7e-4, false, 1.1}, {"45 degrees, turned 6.7e-4, 2.5", 6.7e-4, false, 2.5},
  };
  for (const Variant& v : variants) {
    const TopoDS_Shape body = pocketed_block(v);
    CHECK(port::valid(body));
    if (body.IsNull()) {
      continue;
    }
    const double                   before = port::volume_of(body);
    const std::vector<TopoDS_Edge> chain  = chain_of(body);
    std::printf("%s: %zu edges in the chain\n", v.name, chain.size());
    CHECK(chain.size() == 2);
    if (chain.size() != 2) {
      continue;
    }

    const TopoDS_Shape result = chamfered_as_mitcad(body, chain, v.size);
    const TopoDS_Shape exact  = exact_result(body, v);
    std::printf("%s: the chain chamfered: %s\n", v.name,
                result.IsNull() ? "not built" : port::valid(result) ? "valid" : "NOT VALID");
    CHECK(port::valid(result));
    CHECK(port::valid(exact));
    if (result.IsNull() || exact.IsNull()) {
      continue;
    }
    const double got  = port::volume_of(result);
    const double want = port::volume_of(exact);
    std::printf("%s: volume %.4f, the exact one %.4f (the block %.4f)\n", v.name, got, want, before);
    CHECK(want < before - 1.0);
    CHECK(std::abs(got - want) <= 1.0e-3);
    // The same material: neither has any the other lacks.
    const TopoDS_Shape extra   = cut(result, exact);
    const TopoDS_Shape missing = cut(exact, result);
    CHECK(!extra.IsNull() && !missing.IsNull());
    if (!extra.IsNull() && !missing.IsNull()) {
      std::printf("%s: %.6f more, %.6f less than the exact one\n", v.name, port::volume_of(extra),
                  port::volume_of(missing));
      CHECK(port::volume_of(extra) <= 1.0e-3);
      CHECK(port::volume_of(missing) <= 1.0e-3);
    }
    // The input as it was.
    CHECK(port::valid(body));
    CHECK(std::abs(port::volume_of(body) - before) <= 1.0e-9 * before);
  }
}

} // namespace

MITCAD_PORT_TEST("5798", test_chain_ending_on_a_hairline_wall);
