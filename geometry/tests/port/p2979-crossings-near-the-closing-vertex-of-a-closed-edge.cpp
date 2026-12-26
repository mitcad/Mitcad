// SPDX-License-Identifier: MIT
// Port patch 2979: booleans near the vertex where a closed edge closes
// (mitcad#2979, mitcad#2980). Each outline is the clamped cubic B-spline
// MitCad's sketch solver makes of a closed fitted spline (its poles and
// knots as the solver gave them: chord length parameters over [0, 1], the
// first and last pole the closing point), a planar face of it extruded
// along +Z with OCCT alone, so the prism's side is one face with a seam at
// the closing point and each cap is bounded by one closed edge.
//
// - A plate 1 mm thick of an outline about 2100 mm long closing at
//   (500, 0), a notch 0.48 across and 0.5 deep at the closing point, its
//   side 0.00002 clear of it: the side x notch section was empty (the root
//   search on the side face's boundary arcs looked for two roots between
//   samples only at an inner sample), the cut gave no solid and the common
//   part was the whole notch.
// - A boss 0.48 across standing on the plate, its side 0.000001 inside the
//   outline at the closing point: its foot crosses the outline 0.00001 from
//   the closing vertex, which the edge/edge step took as the vertex (it
//   compared the outline's parameter with a length); the fuse gave no
//   solid.
// - A prism 25 mm tall of an outline about 140 mm long closing at (30, 0),
//   a 3.8 mm square pad turned 45 degrees on its top, its corner 0.000001
//   inside the outline at the closing point: the face classifier called the
//   corner on the boundary (fixed 1e-5 end tolerances of the closed edge's
//   domain), and the fuse kept two solids.
// - A prism 1000 mm tall of an outline about 2400 mm long closing at
//   (1200, 0), a boss 150 across on its top, its side 0.000001 inside the
//   outline there: the fuse kept two solids.
// Without the patch each test fails; with it each result is one valid
// solid (the lab's case 2979-rebuilt-outlines builds the same shapes in
// DRAW).

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <IntTools_FaceFace.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

struct Outline {
  std::vector<double> knots;   // end multiplicities 4, inner ones 1
  std::vector<gp_Pnt> poles;   // in the XY plane, the first and last the closing point
};

// The plate's outline: through (500, 0), (379, 75.7), (0, 90), (-379, 75.7),
// (-500, 0), (-329, -65.7), (0, -110), (329, -65.7).
Outline plate_outline() {
  return {{0, 0.06880783975396905, 0.2516492871986325, 0.43449073464329596, 0.503298574397265,
           0.59161088756643943, 0.75164928719863255, 0.91168768683082557, 1},
          {gp_Pnt(500, 2.6175130485686526e-17, 0), gp_Pnt(497.57717286550189, 24.408742026855318, 0),
           gp_Pnt(271.28641300038203, 141.15679919328019, 0), gp_Pnt(-2.0187205634984714e-14, 52.830877387892812, 0),
           gp_Pnt(-271.28641300038191, 141.15679919328022, 0), gp_Pnt(-576.99031436478583, -16.562130973217403, 0),
           gp_Pnt(-236.44921176585279, -84.621695498091256, 0), gp_Pnt(-1.7661388911768267e-13, -126.35390207682782, 0),
           gp_Pnt(236.44921176585305, -84.621695498091242, 0), gp_Pnt(503.1096088675597, -31.327716109804115, 0),
           gp_Pnt(500, 2.6175130485686526e-17, 0)}};
}

// The small prism's outline: through (30, 0), (22.7, 15.1), (0, 18),
// (-22.7, 15.1), (-30, 0), (-19.7, -13.1), (0, -22), (19.7, -13.1).
Outline small_outline() {
  return {{0, 0.10759842079629647, 0.25441067877334728, 0.40122293675039805, 0.50882135754669455,
           0.61572905380948162, 0.75441067877334722, 0.89309230373721282, 1},
          {gp_Pnt(30, 1.7669237242083358e-19, 0), gp_Pnt(30.673825483413072, 5.3206435312324061, 0),
           gp_Pnt(22.55421402197965, 20.709000754443082, 0), gp_Pnt(2.2348839423902673e-15, 16.436722390982478, 0),
           gp_Pnt(-22.554214021979657, 20.709000754443085, 0), gp_Pnt(-34.085824382500597, -1.1458060216494108, 0),
           gp_Pnt(-18.476652543115176, -14.737437284647543, 0), gp_Pnt(-1.0818982112001829e-15, -26.101090363931341, 0),
           gp_Pnt(18.476652543115183, -14.73743728464753, 0), gp_Pnt(29.33050011717895, -5.2864878345792246, 0),
           gp_Pnt(30, 1.7669237242083358e-19, 0)}};
}

// The tall prism's outline: through (1200, 0), (909, 606), (0, 720),
// (-909, 606), (-1200, 0), (-789, -526), (0, -880), (789, -526).
Outline tall_outline() {
  return {{0, 0.10770871942787719, 0.25449118685530497, 0.40127365428273276, 0.50898237371060995,
           0.61593529524071577, 0.75449118685530492, 0.89304707846989417, 1},
          {gp_Pnt(1200, 5.0763791286351271e-18, 0), gp_Pnt(1227.015841517122, 213.88474021993503, 0),
           gp_Pnt(904.43657653872594, 831.35542109334335, 0), gp_Pnt(8.0637976984596414e-14, 655.77371510788544, 0),
           gp_Pnt(-904.43657653872606, 831.35542109334335, 0), gp_Pnt(-1362.5835805842103, -45.614592918634195, 0),
           gp_Pnt(-741.43721111663069, -592.51407585705465, 0), gp_Pnt(4.2885235808347959e-13, -1042.2461859354669, 0),
           gp_Pnt(741.43721111663035, -592.51407585705488, 0), gp_Pnt(1173.1737301009753, -212.38389945344679, 0),
           gp_Pnt(1200, 5.0763791286351271e-18, 0)}};
}

// The outline's planar face extruded `height` along +Z.
TopoDS_Shape prism_of(const Outline& outline, double height) {
  const int                  nk = static_cast<int>(outline.knots.size());
  const int                  np = static_cast<int>(outline.poles.size());
  NCollection_Array1<double> knots(1, nk);
  NCollection_Array1<int>    mults(1, nk);
  for (int i = 1; i <= nk; ++i) {
    knots(i) = outline.knots[static_cast<std::size_t>(i - 1)];
    mults(i) = (i == 1 || i == nk) ? 4 : 1;
  }
  NCollection_Array1<gp_Pnt> poles(1, np);
  for (int i = 1; i <= np; ++i) {
    poles(i) = outline.poles[static_cast<std::size_t>(i - 1)];
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, knots, mults, 3);
  const TopoDS_Edge                    edge  = BRepBuilderAPI_MakeEdge(curve).Edge();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, height)).Shape();
}

// A cylinder of radius r and height h standing on (x, y, z).
TopoDS_Shape cylinder_at(double x, double y, double z, double r, double h) {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, z), gp::DZ()), r, h).Shape();
}

// The boolean as MitCad runs it (geometry/src/boolean.cpp): non-destructive,
// in parallel, the inputs not checked for inversion, the result's faces and
// edges merged.
TopoDS_Shape operation(BRepAlgoAPI_BooleanOperation& op, const TopoDS_Shape& object, const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects;
  objects.Append(object);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(tool);
  op.SetArguments(objects);
  op.SetTools(tools);
  op.SetNonDestructive(true);
  op.SetRunParallel(true);
  op.SetCheckInverted(false);
  op.Build();
  if (!op.IsDone() || op.HasErrors()) {
    return TopoDS_Shape();
  }
  op.SimplifyResult();
  return op.Shape();
}

// One valid solid of `faces` faces.
void check_solid(const char* what, const TopoDS_Shape& result, int faces) {
  const int solids = result.IsNull() ? 0 : port::count_of(result, TopAbs_SOLID);
  const int found  = result.IsNull() ? 0 : port::count_of(result, TopAbs_FACE);
  std::printf("%s: valid %d, %d solids, %d faces\n", what, port::valid(result) ? 1 : 0, solids, found);
  CHECK(port::valid(result));
  CHECK(solids == 1);
  CHECK(found == faces);
}

// The face of a shape on a surface of the given type.
TopoDS_Face face_of(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(f.Current()), false).GetType() == type) {
      return TopoDS::Face(f.Current());
    }
  }
  return TopoDS_Face();
}

// The notch's centre: on the outline, 0.24002 along it from the closing point.
constexpr double kNotchX = 499.97444631152314;
constexpr double kNotchY = 0.2386534453952397;

// The plate's side x the notch's side: two lines.
void test_notch_section_at_the_closing_point() {
  const TopoDS_Face side  = face_of(prism_of(plate_outline(), 1.0), GeomAbs_SurfaceOfExtrusion);
  const TopoDS_Face notch = face_of(cylinder_at(kNotchX, kNotchY, 0.5, 0.24, 0.5), GeomAbs_Cylinder);
  CHECK(!side.IsNull() && !notch.IsNull());
  if (side.IsNull() || notch.IsNull()) {
    return;
  }
  IntTools_FaceFace intersection;
  intersection.SetParameters(true, true, true, 1e-7);
  intersection.Perform(side, notch);
  CHECK(intersection.IsDone());
  if (!intersection.IsDone()) {
    return;
  }
  intersection.PrepareLines3D(false);
  std::printf("section of the side and the notch: %d lines\n", intersection.Lines().Length());
  CHECK(intersection.Lines().Length() == 2);
}

// The notch cut from the plate: one solid of five faces (the side, the
// caps, the notch's wall and floor); its common part with the plate half
// the notch's cylinder: four faces.
void test_notch_cut_at_the_closing_point() {
  const TopoDS_Shape plate = prism_of(plate_outline(), 1.0);
  const TopoDS_Shape notch = cylinder_at(kNotchX, kNotchY, 0.5, 0.24, 0.5);
  BRepAlgoAPI_Cut    cut;
  check_solid("notch cut", operation(cut, plate, notch), 5);
  BRepAlgoAPI_Common common;
  check_solid("notch common", operation(common, plate, notch), 4);
}

// The boss on the plate at the closing point: one solid of six faces, as the
// bundle checks' logs have it (the volume would not tell a lost boss: it is
// 0.087 mm3 of 161284).
void test_boss_joined_at_the_closing_point() {
  const TopoDS_Shape plate = prism_of(plate_outline(), 1.0);
  const TopoDS_Shape boss  = cylinder_at(499.759999, 0.0, 1.0, 0.24, 0.48);
  BRepAlgoAPI_Fuse   fuse;
  check_solid("boss join", operation(fuse, plate, boss), 6);
}

// The same boss overhanging the outline's tip by 1e-5 and 1e-6 mm
// (mitcad#3037): its foot crosses the outline just before the closing
// vertex. One valid solid that holds the boss's middle and both volumes
// (by OCCT's plain integration: the adaptive one of port::volume_of gave
// 143960 of the plate's 161284 mm3 in DRAW).
void test_boss_overhanging_the_closing_point() {
  const auto volume_of = [](const TopoDS_Shape& shape) {
    GProp_GProps props;
    BRepGProp::VolumeProperties(shape, props);
    return props.Mass();
  };
  const TopoDS_Shape plate = prism_of(plate_outline(), 1.0);
  for (const double x : {499.76001, 499.760001}) {
    const TopoDS_Shape boss = cylinder_at(x, 0.0, 1.0, 0.24, 0.48);
    BRepAlgoAPI_Fuse   fuse(plate, boss);
    CHECK(fuse.IsDone());
    if (!fuse.IsDone()) {
      continue;
    }
    const TopoDS_Shape result   = fuse.Shape();
    const double       expected = volume_of(plate) + volume_of(boss);
    std::printf("boss at x %.6f: valid %d, %d faces, %.6f mm3 of %.6f\n", x, port::valid(result) ? 1 : 0,
                port::count_of(result, TopAbs_FACE), volume_of(result), expected);
    CHECK(port::valid(result));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK_NEAR(volume_of(result), expected);
    CHECK(BRepClass3d_SolidClassifier(result, gp_Pnt(x, 0.0, 1.24), 1e-7).State() == TopAbs_IN);
  }
}

// The pad turned 45 degrees, its corner 0.000001 inside the outline at the
// closing point: one solid of eight faces (the side, the caps, the pad's
// four sides and top).
void test_pad_joined_at_the_closing_point() {
  const TopoDS_Shape prism  = prism_of(small_outline(), 25.0);
  const double       half   = 3.8 / std::sqrt(2.0);
  const double       centre = 30.0 - 1e-6 - half;
  const TopoDS_Shape box    = BRepPrimAPI_MakeBox(gp_Pnt(centre - 1.9, -1.9, 25.0), 3.8, 3.8, 3.8).Shape();
  gp_Trsf            turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(centre, 0.0, 25.0), gp::DZ()), test::kPi / 4.0);
  const TopoDS_Shape pad = BRepBuilderAPI_Transform(box, turn, true).Shape();
  BRepAlgoAPI_Fuse   fuse;
  check_solid("pad join", operation(fuse, prism, pad), 8);
}

// The boss 150 across tangent to the tall prism's outline at the closing
// point, 0.000001 inside: one solid of six faces.
void test_tangent_boss_joined_at_the_closing_point() {
  const TopoDS_Shape prism = prism_of(tall_outline(), 1000.0);
  const TopoDS_Shape boss  = cylinder_at(1124.999999, 0.0, 1000.0, 75.0, 150.0);
  BRepAlgoAPI_Fuse   fuse;
  check_solid("tangent boss join", operation(fuse, prism, boss), 6);
}

} // namespace

MITCAD_PORT_TEST("2979", test_notch_section_at_the_closing_point);
MITCAD_PORT_TEST("2979", test_notch_cut_at_the_closing_point);
MITCAD_PORT_TEST("2979", test_boss_joined_at_the_closing_point);
MITCAD_PORT_TEST("2979", test_boss_overhanging_the_closing_point);
MITCAD_PORT_TEST("2979", test_pad_joined_at_the_closing_point);
MITCAD_PORT_TEST("2979", test_tangent_boss_joined_at_the_closing_point);
