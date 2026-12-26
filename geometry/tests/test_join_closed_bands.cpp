// SPDX-License-Identifier: MIT
// The join of faces on one surface (join_same_surfaces, mitcad#1261) joins
// two faces closed round one cylinder, stacked along the whole circle
// between them, into one face closed round it (mitcad#5098). The case an
// extrusion joined to a body imported as a whole makes: the body's face
// closed round a hole's cylinder, its parameters from a half turn to one
// and a half (u from pi to 3 pi on its surface), and the extrusion's side
// above it on a cylinder of its own, the same points, its frame turned a
// half turn about the axis (u from 0 to 2 pi on it). The seams of the two
// surfaces' parameters lie half a turn apart; each face's seam runs along
// the same line, through the circle's one vertex. The merge made a face of
// the two that did not check valid, or left them apart, where the bodies
// the files store have one face.
//
// A second case has the upper surface's axis the other way (its v running
// down the cylinder). The joined face is closed round the cylinder, holds
// both pieces' names; the body is valid and its volume stays.
//
// A third case (mitcad#6194) has the cylinder's side split into two sectors
// along a line of it and along its own seam, as an extruded disc's side
// joined to a body beside it is: one face again.
//
// A fourth (mitcad#6506) has a dozen such cylinders in one body: each side
// one face again, all of them made in at most one pass over the body.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <sstream>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

using namespace mitcad::geometry;

namespace {

constexpr double kRadius = 2.25;
constexpr double kLower = 12.0; // the lower band's height
constexpr double kUpper = 16.8; // the upper band's height

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

std::vector<TopoDS_Face> cylinder_faces(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer x(shape, TopAbs_FACE); x.More(); x.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(x.Current()), false).GetType() == GeomAbs_Cylinder) {
      faces.push_back(TopoDS::Face(x.Current()));
    }
  }
  return faces;
}

bool has_seam(const TopoDS_Face& face) {
  for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
    if (BRep_Tool::IsClosed(TopoDS::Edge(x.Current()), face)) {
      return true;
    }
  }
  return false;
}

ShapePtr named(const TopoDS_Shape& shape) {
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer x(shape, TopAbs_FACE); x.More(); x.Next()) {
    names.push_back({x.Current(), {"B:f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(shape, names);
}

// What OCCT's check refuses in `shape`, each refused sub-shape with its
// status (printed when the built case or the join's result does not check
// valid, to see why).
void print_refused(const TopoDS_Shape& shape, const char* what) {
  const BRepCheck_Analyzer analyzer(shape);
  if (analyzer.IsValid()) {
    return;
  }
  std::fprintf(stderr, "    %s: not valid\n", what);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> subs;
  TopExp::MapShapes(shape, subs);
  for (int i = 1; i <= subs.Extent(); ++i) {
    const occ::handle<BRepCheck_Result>& result = analyzer.Result(subs(i));
    if (result.IsNull()) {
      continue;
    }
    for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
      std::ostringstream said;
      for (const BRepCheck_Status status : result->StatusOnShape()) {
        if (status != BRepCheck_NoError) {
          BRepCheck::Print(status, said);
        }
      }
      std::string text = said.str();
      std::replace(text.begin(), text.end(), '\n', ' ');
      if (text.empty()) {
        continue;
      }
      const TopoDS_Shape& context = result->ContextualShape();
      std::fprintf(stderr, "      sub-shape %d (type %d) in a shape of type %d: %s\n", i,
                   static_cast<int>(subs(i).ShapeType()), static_cast<int>(context.ShapeType()), text.c_str());
      if (subs(i).ShapeType() == TopAbs_EDGE) {
        const TopoDS_Edge& edge = TopoDS::Edge(subs(i));
        double first = 0.0;
        double last = 0.0;
        const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
        std::fprintf(stderr, "        edge: tolerance %.3g, range %.6g..%.6g, curve %d, degenerated %d\n",
                     BRep_Tool::Tolerance(edge), first, last, curve.IsNull() ? 0 : 1,
                     BRep_Tool::Degenerated(edge) ? 1 : 0);
        if (!curve.IsNull()) {
          const gp_Pnt a = curve->Value(first);
          const gp_Pnt b = curve->Value(last);
          std::fprintf(stderr, "        from (%.4g %.4g %.4g) to (%.4g %.4g %.4g)\n", a.X(), a.Y(), a.Z(), b.X(),
                       b.Y(), b.Z());
        }
        if (context.ShapeType() == TopAbs_FACE) {
          const TopoDS_Face& face = TopoDS::Face(context);
          double f2 = 0.0;
          double l2 = 0.0;
          const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, f2, l2);
          std::fprintf(stderr, "        on the face: curve %d, closed %d, range %.6g..%.6g\n",
                       pcurve.IsNull() ? 0 : 1, BRep_Tool::IsClosed(edge, face) ? 1 : 0, f2, l2);
          if (!pcurve.IsNull()) {
            const gp_Pnt2d a = pcurve->Value(f2);
            const gp_Pnt2d b = pcurve->Value(l2);
            std::fprintf(stderr, "        uv from (%.6g %.6g) to (%.6g %.6g)\n", a.X(), a.Y(), b.X(), b.Y());
          }
        }
      }
    }
  }
}

// The cylinder of radius kRadius round the z axis from z = 0 to kLower +
// kUpper as a solid of four faces: the lower band (z from 0 to kLower) on a
// cylinder whose frame's x axis is +x, over u from pi to 3 pi (its seam
// along x = -kRadius), the upper band on a cylinder of its own, its frame's
// x axis -x (its seam at u = 0 along the same line), its axis up or (with
// `down`) down, and the two end discs; sewn, so that the bands share the
// circle between them.
TopoDS_Shape stacked_bands(bool down) {
  const double top = kLower + kUpper;
  const occ::handle<Geom_Surface> lower_surface =
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), kRadius);
  const TopoDS_Face lower =
      BRepBuilderAPI_MakeFace(lower_surface, test::kPi, 3.0 * test::kPi, 0.0, kLower, Precision::Confusion()).Face();
  // (Up: from its frame at the top, v from -kUpper to 0; down: from its
  // frame at the circle between the bands, v from -kUpper to 0 too.)
  const occ::handle<Geom_Surface> upper_surface =
      down ? new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, kLower), gp_Dir(0, 0, -1), gp_Dir(-1, 0, 0)), kRadius)
           : new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, top), gp_Dir(0, 0, 1), gp_Dir(-1, 0, 0)), kRadius);
  const TopoDS_Face upper =
      BRepBuilderAPI_MakeFace(upper_surface, 0.0, 2.0 * test::kPi, -kUpper, 0.0, Precision::Confusion()).Face();
  // The end discs on circles of their own over one turn from 0, starting
  // at the bands' seam line (x = -kRadius), so that the sewing makes them
  // share the bands' circles. A disc made on the lower band's own circle,
  // whose range runs from a half turn to one and a half, did not check
  // closed on its plane.
  const TopoDS_Edge bottom_circle =
      BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(-1, 0, 0)), kRadius)).Edge();
  const TopoDS_Edge top_circle =
      BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(0, 0, top), gp_Dir(0, 0, 1), gp_Dir(-1, 0, 0)), kRadius)).Edge();
  const TopoDS_Face bottom =
      BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, -1)), BRepBuilderAPI_MakeWire(bottom_circle).Wire())
          .Face();
  const TopoDS_Face cap =
      BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0, 0, top), gp_Dir(0, 0, 1)), BRepBuilderAPI_MakeWire(top_circle).Wire())
          .Face();
  CHECK(BRepCheck_Analyzer(lower).IsValid() && BRepCheck_Analyzer(upper).IsValid());
  CHECK(BRepCheck_Analyzer(bottom).IsValid() && BRepCheck_Analyzer(cap).IsValid());
  print_refused(bottom, "the bottom disc alone");
  print_refused(cap, "the top disc alone");
  BRepBuilderAPI_Sewing sewing;
  sewing.Add(lower);
  sewing.Add(upper);
  sewing.Add(bottom);
  sewing.Add(cap);
  sewing.Perform();
  const TopoDS_Shape sewn = sewing.SewedShape();
  CHECK(sewing.NbFreeEdges() == 0 && sewing.NbMultipleEdges() == 0);
  CHECK(!sewn.IsNull() && sewn.ShapeType() == TopAbs_SHELL);
  if (sewn.IsNull() || sewn.ShapeType() != TopAbs_SHELL) {
    return TopoDS_Shape();
  }
  TopoDS_Solid solid = BRepBuilderAPI_MakeSolid(TopoDS::Shell(sewn)).Solid();
  BRepLib::OrientClosedSolid(solid);
  return solid;
}

void joined_into_one(bool down) {
  const char* what = down ? "the upper band's axis down" : "the upper band's axis up";
  const TopoDS_Shape solid = stacked_bands(down);
  CHECK(!solid.IsNull());
  if (solid.IsNull()) {
    return;
  }
  const double volume = volume_of(solid);
  const double expected = test::kPi * kRadius * kRadius * (kLower + kUpper);
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  print_refused(solid, what);
  std::printf("join closed bands: %s: volume %.9g, expected %.9g\n", what, volume, expected);
  CHECK(std::abs(volume - expected) < 1.0e-6 * expected);
  // The case: two faces on cylinders of their own, each closed round it.
  const std::vector<TopoDS_Face> before = cylinder_faces(solid);
  CHECK(before.size() == 2);
  if (before.size() != 2) {
    return;
  }
  TopLoc_Location l0;
  TopLoc_Location l1;
  CHECK(BRep_Tool::Surface(before[0], l0) != BRep_Tool::Surface(before[1], l1));
  CHECK(has_seam(before[0]) && has_seam(before[1]));
  const ShapePtr body = named(solid);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  const std::vector<TopoDS_Face> after = cylinder_faces(joined->occt());
  std::printf("join closed bands: %s: %zu faces on the cylinder before, %zu joined\n", what, before.size(),
              after.size());
  CHECK(after.size() == 1);
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  print_refused(joined->occt(), "the joined body");
  CHECK(std::abs(volume_of(joined->occt()) - volume) < 1.0e-7 * volume);
  if (after.size() != 1) {
    return;
  }
  // One face closed round the cylinder, one turn of it.
  CHECK(has_seam(after.front()));
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(after.front(), u0, u1, v0, v1);
  CHECK(std::abs((u1 - u0) - 2.0 * test::kPi) < 1.0e-6);
  CHECK(std::abs((v1 - v0) - (kLower + kUpper)) < 1.0e-6);
  // It holds both pieces' names.
  for (int i = 0; i < joined->face_count(); ++i) {
    if (BRepAdaptor_Surface(joined->face(i), false).GetType() == GeomAbs_Cylinder) {
      CHECK(joined->face_names(i).size() == 2);
    }
  }
}

void test_upper_axis_up() { joined_into_one(false); }

void test_upper_axis_down() { joined_into_one(true); }

// The cylinder of radius kRadius from z = 0 to kLower, its side split along
// the line at three quarters of a turn from its seam: two sectors that meet
// along that line and along the seam, each rim in two arcs, and the two end
// discs on those arcs.
TopoDS_Shape side_in_two_sectors() {
  const occ::handle<Geom_Surface> surface =
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), kRadius);
  const TopoDS_Face side =
      BRepBuilderAPI_MakeFace(surface, 0.0, 2.0 * test::kPi, 0.0, kLower, Precision::Confusion()).Face();
  const TopoDS_Edge line =
      BRepBuilderAPI_MakeEdge(gp_Pnt(0, -kRadius, 0), gp_Pnt(0, -kRadius, kLower)).Edge();
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(side);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(line);
  BRepAlgoAPI_Splitter splitter;
  splitter.SetArguments(arguments);
  splitter.SetTools(tools);
  splitter.Build();
  CHECK(splitter.IsDone());
  if (!splitter.IsDone()) {
    return TopoDS_Shape();
  }
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  BRepBuilderAPI_MakeWire bottom;
  BRepBuilderAPI_MakeWire top;
  for (TopExp_Explorer f(splitter.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    builder.Add(shell, f.Current());
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      const BRepAdaptor_Curve curve(edge);
      if (curve.GetType() == GeomAbs_Circle) {
        (curve.Circle().Location().Z() < 0.5 * kLower ? bottom : top).Add(edge);
      }
    }
  }
  CHECK(bottom.IsDone() && top.IsDone());
  if (!bottom.IsDone() || !top.IsDone()) {
    return TopoDS_Shape();
  }
  builder.Add(shell, BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, -1)), bottom.Wire()).Face());
  builder.Add(shell, BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0, 0, kLower), gp_Dir(0, 0, 1)), top.Wire()).Face());
  shell.Closed(BRep_Tool::IsClosed(shell));
  TopoDS_Solid solid = BRepBuilderAPI_MakeSolid(shell).Solid();
  BRepLib::OrientClosedSolid(solid);
  return solid;
}

void test_two_sectors() {
  const TopoDS_Shape solid = side_in_two_sectors();
  CHECK(!solid.IsNull());
  if (solid.IsNull()) {
    return;
  }
  const double expected = test::kPi * kRadius * kRadius * kLower;
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  print_refused(solid, "the two sectors");
  CHECK(std::abs(volume_of(solid) - expected) < 1.0e-6 * expected);
  const std::vector<TopoDS_Face> before = cylinder_faces(solid);
  CHECK(before.size() == 2);
  if (before.size() != 2) {
    return;
  }
  const ShapePtr joined = detail::join_same_surfaces(named(solid));
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  const std::vector<TopoDS_Face> after = cylinder_faces(joined->occt());
  std::printf("join closed bands: two sectors (seams %d and %d): %zu faces on the cylinder joined\n",
              has_seam(before[0]) ? 1 : 0, has_seam(before[1]) ? 1 : 0, after.size());
  CHECK(after.size() == 1);
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  print_refused(joined->occt(), "the joined sectors");
  CHECK(std::abs(volume_of(joined->occt()) - expected) < 1.0e-6 * expected);
  if (after.size() == 1) {
    CHECK(has_seam(after.front()));
  }
}

void test_many_rings_in_one_pass() {
  const TopoDS_Shape one = side_in_two_sectors();
  CHECK(!one.IsNull());
  if (one.IsNull()) {
    return;
  }
  constexpr std::size_t kCount = 12;
  const BRep_Builder builder;
  TopoDS_Compound all;
  builder.MakeCompound(all);
  for (std::size_t i = 0; i < kCount; ++i) {
    gp_Trsf aside;
    aside.SetTranslation(gp_Vec(3.0 * kRadius * static_cast<double>(i), 0.0, 0.0));
    builder.Add(all, BRepBuilderAPI_Transform(one, aside, true).Shape());
  }
  CHECK(BRepCheck_Analyzer(all).IsValid());
  CHECK(cylinder_faces(all).size() == 2 * kCount);
  const detail::BandJoinCounts before = detail::band_join_counts();
  const ShapePtr joined = detail::join_same_surfaces(named(all));
  const detail::BandJoinCounts now = detail::band_join_counts();
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  const std::vector<TopoDS_Face> after = cylinder_faces(joined->occt());
  std::printf("join closed bands: %zu rings of two sectors: %zu faces joined, %zu rings tried in %zu passes\n", kCount,
              after.size(), now.rings - before.rings, now.passes - before.passes);
  CHECK(after.size() == kCount);
  CHECK(now.passes - before.passes <= 1);
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  print_refused(joined->occt(), "the joined rings");
  const double expected = static_cast<double>(kCount) * test::kPi * kRadius * kRadius * kLower;
  CHECK(std::abs(volume_of(joined->occt()) - expected) < 1.0e-6 * expected);
  // Each joined side holds its own two pieces' names.
  for (int i = 0; i < joined->face_count(); ++i) {
    if (BRepAdaptor_Surface(joined->face(i), false).GetType() == GeomAbs_Cylinder) {
      CHECK(joined->face_names(i).size() == 2);
      CHECK(has_seam(joined->face(i)));
    }
  }
}

} // namespace

MITCAD_BUNDLED_TEST(join_closed_bands) {
  test::guarded("upper_axis_up", test_upper_axis_up);
  test::guarded("upper_axis_down", test_upper_axis_down);
  test::guarded("two_sectors", test_two_sectors);
  test::guarded("many_rings_in_one_pass", test_many_rings_in_one_pass);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("faces closed round one cylinder, stacked, are joined: ok\n");
  return 0;
}
