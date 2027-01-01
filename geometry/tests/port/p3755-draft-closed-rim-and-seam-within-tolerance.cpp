// SPDX-License-Identifier: MIT
// Port patch 3755: the draft of a free-form side keeps a closed rim's whole
// turn where the rim's vertex lies just off the side's closing point, and a
// seam line that lies on the seam within its edge's tolerance stays the
// drafted side's seam (mitcad#3755).
//
// With OCCT alone, the body MitCad's Draft drafts on the stress item it was
// found with: a closed spline through eight points (closing at (1200, 0),
// clamped, its knots the chord-length parameters, the same first and second
// derivatives at both ends, as a sketch keeps a closed fitted spline)
// extruded 1000 high; its top rim rounded with 64; a hole of radius 75, 500
// deep from the top, centred 1124.99999 out on x (its wall 1e-5 inside the
// closing point), cut with the fuzzy value 1e-3 and the result's faces
// merged. The rounding taken away and then the hole (Defeaturing), the
// rims' pieces joined (the face merge on edges, the seam's two vertices
// kept): the plain prism, its rims' vertex 2e-4 off the closing point and
// its seam a line leaning 4.8e-8 rad (4.75e-5 off the closing point at
// z = 0, within its edge's tolerance of 4.79e-5). Its side drafted 3
// degrees about z = 0 (pull +z):
// - joined: valid, the drafted prism's volume (made without the hole and
//   the rounding). Before the patch valid with no volume: the rims ran
//   5e-5 from the closing point instead of a whole turn.
// - the pieces not joined: valid, that volume within 1e-4 (before: not
//   valid, the seam projected onto the drafted side, one p-curve for both
//   of its sides).
// - the joined body with its seam edge's tolerance set to 3e-5 (the line
//   4.75e-5 off, more than 3e-5 + 1e-5): the seam projected (the patch's
//   bound, just outside); with patch 4499 (the projection moved by the
//   side's period) valid with the drafted prism's volume, before 4499 not
//   valid (without the patch: valid with no volume).
// - the hole centred 1125.00001 out instead (its wall 1e-5 outside the
//   closing point), joined: valid, the drafted prism's volume.
// (The OCCT lab's case 3755-draft-closed-edge-and-leaning-seam: the same.)

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The volume as OCCT integrates it by default (the drafted bodies are
// compared with the drafted prism measured the same way).
double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The sketch's closed fitted spline, extruded 1000 up.
TopoDS_Shape prism() {
  const double poles[][2] = {{1200.0, 0.0},
                             {1227.0158415171231, 213.88474021993488},
                             {904.4365765387262, 831.3554210933431},
                             {0.0, 655.7737151078854},
                             {-904.4365765387261, 831.3554210933431},
                             {-1362.58358058421, -45.6145929186342},
                             {-741.4372111166309, -592.5140758570544},
                             {0.0, -1042.2461859354669},
                             {741.4372111166298, -592.5140758570546},
                             {1173.1737301009773, -212.38389945344719},
                             {1200.0, 0.0}};
  const double knots[] = {0.0,
                          0.10770871942787719,
                          0.254491186855305,
                          0.40127365428273276,
                          0.50898237371061,
                          0.6159352952407158,
                          0.7544911868553049,
                          0.8930470784698942,
                          1.0};
  NCollection_Array1<gp_Pnt> p(1, 11);
  for (int i = 0; i < 11; ++i) {
    p(i + 1) = gp_Pnt(poles[i][0], poles[i][1], 0.0);
  }
  NCollection_Array1<double> k(1, 9);
  NCollection_Array1<int>    m(1, 9);
  for (int i = 0; i < 9; ++i) {
    k(i + 1) = knots[i];
    m(i + 1) = i == 0 || i == 8 ? 4 : 1;
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(p, k, m, 3);
  const TopoDS_Wire                    wire  = BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(curve).Edge()).Wire();
  const TopoDS_Face                    face  = BRepBuilderAPI_MakeFace(wire, true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1000.0)).Shape();
}

// The faces of the shape whose surface is of the type.
std::vector<TopoDS_Face> faces_of(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == type) {
      faces.push_back(TopoDS::Face(f.Current()));
    }
  }
  return faces;
}

// The faces taken away; a null shape where Defeaturing fails.
TopoDS_Shape without(const TopoDS_Shape& body, const std::vector<TopoDS_Face>& faces) {
  BRepAlgoAPI_Defeaturing remover;
  remover.SetShape(body);
  for (const TopoDS_Face& face : faces) {
    remover.AddFaceToRemove(face);
  }
  remover.SetRunParallel(false);
  remover.Build();
  if (!remover.IsDone() || remover.HasErrors()) {
    return TopoDS_Shape();
  }
  return remover.Shape();
}

// The side (the extruded face) drafted 3 degrees about z = 0, the pull +z;
// a null shape where the draft fails.
TopoDS_Shape drafted(const TopoDS_Shape& body) {
  const std::vector<TopoDS_Face> sides = faces_of(body, GeomAbs_SurfaceOfExtrusion);
  CHECK(sides.size() == 1);
  if (sides.size() != 1) {
    return TopoDS_Shape();
  }
  try {
    OCC_CATCH_SIGNALS
    BRepOffsetAPI_DraftAngle draft(body);
    draft.Add(sides.front(), gp::DZ(), 3.0 * test::kPi / 180.0, gp_Pln(gp::Origin(), gp::DZ()), true);
    if (!draft.AddDone()) {
      return TopoDS_Shape();
    }
    draft.Build();
    return draft.IsDone() ? draft.Shape() : TopoDS_Shape();
  } catch (const Standard_Failure& failure) {
    std::printf("draft: %s\n", failure.what());
    return TopoDS_Shape();
  }
}

struct Plain {
  TopoDS_Shape pieces; // as Defeaturing leaves it
  TopoDS_Shape joined; // the rims' pieces joined
};

// The plain prism the draft gets from the body with its hole centred `x`
// out: the rounding and then the hole taken away.
Plain plain_of(double x) {
  const TopoDS_Shape             start = prism();
  const std::vector<TopoDS_Edge> top   = port::edges_where(start, [](const gp_Pnt& p) {
    return std::abs(p.Z() - 1000.0) < 1e-6;
  });
  CHECK(top.size() == 1);
  const TopoDS_Shape rounded = port::rounded(start, top, 64.0);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return {};
  }
  const TopoDS_Shape hole =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, 0.0, 500.0), gp::DZ(), gp::DX()), 75.0, 500.0).Shape();
  BRepAlgoAPI_Cut                cut;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(rounded);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(hole);
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  cut.SetFuzzyValue(1e-3);
  cut.SetNonDestructive(true);
  cut.Build();
  CHECK(cut.IsDone() && !cut.HasErrors());
  if (!cut.IsDone() || cut.HasErrors()) {
    return {};
  }
  if (x > 1125.0) {
    // Port patch 7168: the vertex at the seam's end had been found 500 mm off
    // the hole's seam and stayed 5.1e-4 wide; it needs 8.9e-5.
    double width = -1.0;
    for (TopExp_Explorer v(cut.Shape(), TopAbs_VERTEX); v.More(); v.Next()) {
      if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(gp_Pnt(1200.0, 0.0, 936.0)) < 0.01) {
        width = std::max(width, BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
      }
    }
    CHECK(width > 0.0 && width < 1.5e-4);
  }
  cut.SimplifyResult();
  const TopoDS_Shape holed = cut.Shape();
  // The hole's wall and floor, the rounding and the extruded side, the top
  // and the bottom.
  CHECK(port::valid(holed) && port::count_of(holed, TopAbs_FACE) == 6);
  const TopoDS_Shape sharp = without(holed, faces_of(holed, GeomAbs_BSplineSurface));
  CHECK(port::valid(sharp));
  std::vector<TopoDS_Face> hole_faces;
  for (TopExp_Explorer f(sharp, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z0 > 400.0 && x0 > 1000.0) {
      hole_faces.push_back(TopoDS::Face(f.Current()));
    }
  }
  CHECK(hole_faces.size() == 2);
  Plain plain;
  plain.pieces = without(sharp, hole_faces);
  CHECK(port::valid(plain.pieces) && port::count_of(plain.pieces, TopAbs_FACE) == 3);
  if (plain.pieces.IsNull()) {
    return {};
  }
  // The rims' pieces joined; the seam's two vertices (by y = 0) kept.
  ShapeUpgrade_UnifySameDomain                           unify(plain.pieces, true, false, true);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> keep;
  for (TopExp_Explorer v(plain.pieces, TopAbs_VERTEX); v.More(); v.Next()) {
    if (std::abs(BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Y()) < 1.0) {
      keep.Add(v.Current());
    }
  }
  unify.KeepShapes(keep);
  unify.Build();
  plain.joined = unify.Shape();
  CHECK(port::valid(plain.joined) && port::count_of(plain.joined, TopAbs_EDGE) == 3);
  return plain;
}

void test_closed_rims_and_leaning_seam() {
  const double prism_drafted = volume(drafted(prism()));
  const Plain  plain         = plain_of(1124.99999);
  if (plain.joined.IsNull()) {
    return;
  }
  const TopoDS_Shape joined = drafted(plain.joined);
  const TopoDS_Shape pieces = drafted(plain.pieces);
  std::printf("the plain prism drafted: valid %d, volume %.6g (the prism's %.6g); its pieces: valid %d, volume "
              "%.6g\n",
              port::valid(joined) ? 1 : 0, joined.IsNull() ? 0.0 : volume(joined), prism_drafted,
              port::valid(pieces) ? 1 : 0, pieces.IsNull() ? 0.0 : volume(pieces));
  CHECK(port::valid(joined));
  CHECK(port::count_of(joined, TopAbs_SOLID) == 1);
  CHECK(test::near(volume(joined), prism_drafted, 1e-5));
  CHECK(port::valid(pieces));
  CHECK(test::near(volume(pieces), prism_drafted, 1e-4));

  // The boundary: the seam line farther off the closing point than its
  // edge's tolerance (and 1e-5) is projected onto the drafted side. Since
  // patch 4499 that projection is moved by the side's period to lie by the
  // seam's old curve, and the draft is valid with the drafted prism's
  // volume (before 4499 not valid).
  // The explorer meets the seam once per side of it (both orientations in
  // the side's wire); it is counted once.
  ShapeFix_ShapeTolerance                                tolerance;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> seams;
  for (TopExp_Explorer e(plain.joined, TopAbs_EDGE); e.More(); e.Next()) {
    if (BRepAdaptor_Curve(TopoDS::Edge(e.Current())).GetType() == GeomAbs_Line && seams.Add(e.Current())) {
      tolerance.SetTolerance(e.Current(), 3e-5, TopAbs_EDGE);
    }
  }
  CHECK(seams.Extent() == 1);
  const TopoDS_Shape beyond = drafted(plain.joined);
  std::printf("the seam's tolerance 3e-5: drafted valid %d, volume %.6g\n", port::valid(beyond) ? 1 : 0,
              beyond.IsNull() ? 0.0 : volume(beyond));
  CHECK(port::valid(beyond));
  CHECK(!beyond.IsNull() && test::near(volume(beyond), prism_drafted, 1e-3));
}

void test_hole_wall_outside_the_closing_point() {
  const double prism_drafted = volume(drafted(prism()));
  const Plain  plain         = plain_of(1125.00001);
  if (plain.joined.IsNull()) {
    return;
  }
  const TopoDS_Shape joined = drafted(plain.joined);
  std::printf("the hole's wall 1e-5 outside: the plain prism drafted valid %d, volume %.6g (the prism's %.6g)\n",
              port::valid(joined) ? 1 : 0, joined.IsNull() ? 0.0 : volume(joined), prism_drafted);
  CHECK(port::valid(joined));
  CHECK(port::count_of(joined, TopAbs_SOLID) == 1);
  CHECK(test::near(volume(joined), prism_drafted, 1e-5));
}

MITCAD_PORT_TEST("3755", test_closed_rims_and_leaning_seam);
MITCAD_PORT_TEST("3755", test_hole_wall_outside_the_closing_point);

} // namespace
