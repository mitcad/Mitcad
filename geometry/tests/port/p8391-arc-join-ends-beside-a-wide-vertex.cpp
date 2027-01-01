// SPDX-License-Identifier: MIT
// Port patch 8391 (W-391): the arc join thickening a sheet whose free edges end
// beside the vertex they have in common at a sharp crease.
//
// At a crease that opens outward the arc join closes the wall's end by a flat face
// between the vertex, the offsets of the two free edges that meet in it and the arc
// round it. Where the free edges end beside the vertex, within its tolerance only,
// the arc lies beside the vertex too and the four edges are in no plane:
// BRepLib_MakeFace made no face, and the kernel read the null face it was given
// (a segmentation fault in BRepTools::Update). Expected: not done, with an error.
//
// The reported sheet: four sides of a box 30 x 20 x 10, each up to a cubic projected
// at a slant, offset by -0.5 with the intersection join. Each free edge crosses the
// creases at an angle, so the offsets of two of them get to a crease at different
// points, up to 0.37 apart, and the kernel ends them in one vertex halfway.
//
// The second: two flat faces folded by 60 degrees whose vertex at one end of the fold
// is moved along it by a known way, the free edges left where they are. The sheets with their vertices in place are one
// valid solid each, with the calculated volume: the faces' areas times the wall, and
// along each crease a sector of the angle between the normals.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <OSD.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

const double kPi = std::acos(-1.0);

gp_Pnt middle_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

// The sides of the box round the x axis, of each the part below the cubic.
TopoDS_Shape band() {
  const double       poles[4][2] = {{-14, -4}, {-5, 9}, {5, -9}, {14, 4}}; // across the axis, along it
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-15, -10, -5), gp_Pnt(15, 10, 5)).Shape();
  const gp_Dir       slant(1.0 / 30, 1.0 / 20, 1.0 / 10);
  const gp_Dir       up(gp_Vec(1, 0, 0) - gp_Vec(slant) * slant.X());
  const gp_Dir       across = slant.Crossed(up);
  NCollection_Array1<gp_Pnt> points(1, 4);
  for (int i = 0; i < 4; ++i) {
    points(i + 1) =
        gp_Pnt(0, 0, 0).Translated(gp_Vec(across) * poles[i][0] + gp_Vec(up) * poles[i][1] - gp_Vec(slant) * 60.0);
  }
  const occ::handle<Geom_BezierCurve> cubic = new Geom_BezierCurve(points);
  NCollection_List<TopoDS_Shape> arguments;
  NCollection_List<TopoDS_Shape> tools;
  arguments.Append(box);
  tools.Append(BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeEdge(cubic).Edge(), gp_Vec(slant) * 120.0).Shape());
  BRepAlgoAPI_Splitter splitter;
  splitter.SetArguments(arguments);
  splitter.SetTools(tools);
  splitter.Build();
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  for (TopExp_Explorer side(box, TopAbs_FACE); side.More(); side.Next()) {
    if (std::abs(middle_of(side.Current()).X()) > 1.0) {
      continue;
    }
    TopoDS_Shape lowest;
    for (NCollection_List<TopoDS_Shape>::Iterator it(splitter.Modified(side.Current())); it.More(); it.Next()) {
      if (lowest.IsNull() || middle_of(it.Value()).X() < middle_of(lowest).X()) {
        lowest = it.Value();
      }
    }
    if (!lowest.IsNull()) {
      builder.Add(shell, lowest);
    }
  }
  CHECK(port::count_of(shell, TopAbs_FACE) == 4 && port::count_of(shell, TopAbs_EDGE) == 12);
  return shell;
}

// Two faces that meet along the x axis from 0 to 20, folded down by 60 degrees, their
// other edges aslant. The vertex at 20 lies `aside` further along the axis than the
// edges' ends and is that wide.
TopoDS_Shape fold(double aside) {
  const double        down = kPi / 3;
  const gp_Pnt        at[6] = {gp_Pnt(0, 0, 0),
                               gp_Pnt(20, 0, 0),
                               gp_Pnt(24, -10, 0),
                               gp_Pnt(-3, -10, 0),
                               gp_Pnt(17, 10 * std::cos(down), -10 * std::sin(down)),
                               gp_Pnt(2, 10 * std::cos(down), -10 * std::sin(down))};
  TopoDS_Vertex       v[6];
  for (int i = 0; i < 6; ++i) {
    v[i] = BRepBuilderAPI_MakeVertex(at[i]).Vertex();
  }
  const auto edge = [&](int from, int to) { return BRepBuilderAPI_MakeEdge(v[from], v[to]).Edge(); };
  const TopoDS_Edge crease = edge(0, 1);
  // (each loop to the left, seen against the face's normal)
  BRepBuilderAPI_MakeWire flat(TopoDS::Edge(crease.Reversed()), edge(0, 3), edge(3, 2), edge(2, 1));
  BRepBuilderAPI_MakeWire folded(crease, edge(1, 4), edge(4, 5), edge(5, 0));
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  builder.Add(shell, BRepBuilderAPI_MakeFace(gp_Pln(at[0], gp_Dir(0, 0, 1)), flat.Wire(), true).Face());
  builder.Add(shell, BRepBuilderAPI_MakeFace(gp_Pln(at[0], gp_Dir(0, std::sin(down), std::cos(down))), folded.Wire(),
                                             true).Face());
  CHECK(port::count_of(shell, TopAbs_EDGE) == 7 && port::valid(shell));
  if (aside > 0.0) {
    builder.UpdateVertex(v[1], at[1].Translated(gp_Vec(aside, 0, 0)), 1.0e-7 + aside);
  }
  return shell;
}

struct Made {
  bool             came_back = false;
  bool             done      = false;
  BRepOffset_Error error     = BRepOffset_NoError;
  TopoDS_Shape     shape;
};

Made offset_of(const char* what, const TopoDS_Shape& sheet, double distance, GeomAbs_JoinType join, bool thickening) {
  const TopoDS_Shape    copy = BRepBuilderAPI_Copy(sheet).Shape(); // (the offset writes into its input)
  BRepOffset_MakeOffset maker;
  Made                  made;
  try {
    OCC_CATCH_SIGNALS
    maker.Initialize(copy, distance, 1.0e-6, BRepOffset_Skin, false, false, join, thickening);
    maker.MakeOffsetShape();
    made.came_back = true;
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: raised '%s'\n", what, failure.what());
    return made;
  }
  made.done  = maker.IsDone();
  made.error = maker.Error();
  if (made.done) {
    made.shape = maker.Shape();
  }
  std::printf("%s: done %d, error %d\n", what, made.done ? 1 : 0, static_cast<int>(made.error));
  return made;
}

void check_solid(const char* what, const TopoDS_Shape& sheet, double volume) {
  const Made made = offset_of(what, sheet, 1.0, GeomAbs_Arc, true);
  CHECK(made.done && made.error == BRepOffset_NoError);
  if (!made.done) {
    return;
  }
  const double is = port::volume_of(made.shape);
  std::printf("%s: valid %d, %d solids, %d faces, volume %.6f (%.6f), widest %.3g\n", what, port::valid(made.shape) ? 1 : 0,
              port::count_of(made.shape, TopAbs_SOLID), port::count_of(made.shape, TopAbs_FACE), is, volume,
              port::max_tolerance(made.shape));
  CHECK(port::valid(made.shape) && port::count_of(made.shape, TopAbs_SOLID) == 1);
  CHECK(std::abs(is - volume) <= 1.0e-4);
}

void check_not_done(const char* what, const TopoDS_Shape& sheet) {
  const Made made = offset_of(what, sheet, 1.0, GeomAbs_Arc, true);
  CHECK(made.came_back);
  CHECK(!made.done && made.error != BRepOffset_NoError);
}

void test_band_and_its_half_way_sheet() {
  // OCCT's handlers, so that a read through a null pointer is this test's failure,
  // not the end of the executable.
  OSD::SetSignal(false);
  const TopoDS_Shape sheet = band();
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(sheet, TopAbs_EDGE, TopAbs_FACE, faces_of);
  double creases = 0.0;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    if (faces_of(i).Extent() == 2) {
      GProp_GProps props;
      BRepGProp::LinearProperties(faces_of.FindKey(i), props);
      creases += props.Mass();
    }
  }
  check_solid("the band", sheet, port::area_of(sheet) + kPi / 4 * creases);
  const Made half_way = offset_of("the band's half-way sheet", sheet, -0.5, GeomAbs_Intersection, false);
  CHECK(half_way.done);
  if (half_way.done) {
    CHECK(port::max_tolerance(half_way.shape) > 0.1);
    check_not_done("from the half-way sheet", half_way.shape);
  }
}

void test_fold_with_a_vertex_aside() {
  OSD::SetSignal(false);
  check_solid("the fold", fold(0.0), 235.0 + 175.0 + kPi / 6 * 20.0);
  // Between the two the kernel takes the four edges for flat up to some multiple of
  // their tolerance (BRepLib_FindSurface): made or refused, and always one of them.
  for (const double aside : {1.0e-7, 1.0e-6, 1.0e-5, 1.0e-3}) {
    char what[64];
    std::snprintf(what, sizeof what, "the fold, its vertex %g aside", aside);
    const Made made = offset_of(what, fold(aside), 1.0, GeomAbs_Arc, true);
    CHECK(made.came_back);
    CHECK(made.done == (made.error == BRepOffset_NoError));
  }
  check_not_done("the fold, its vertex 0.1 aside", fold(0.1));
}

} // namespace

MITCAD_PORT_TEST("8391", test_band_and_its_half_way_sheet);
MITCAD_PORT_TEST("8391", test_fold_with_a_vertex_aside);
