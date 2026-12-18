// SPDX-License-Identifier: MIT
// Faces narrower than a tolerance taken out of a stored body (mitcad#4822).
// The bands are taken out only where the shape check finds their solid
// invalid at them; here a band is spoiled so: its surface moved 0.002 mm off
// its edges, as a sliver an operation of the file left lies off its edges.
// - Two blocks with a slab 0.004 mm thick between them, fused, the slab's
//   bands spoiled: a ring of four bands 0.004 mm wide round the body. With
//   the tolerance 0.01 all four go, the blocks' faces meet in one edge each,
//   the body is one valid closed solid of 10 faces with the blocks' volume,
//   every face keeps its name and the bands' names are gone; the body
//   cleaned is not changed.
// - The same blocks, not spoiled: a valid solid, nothing taken out, the
//   bands listed as kept since the solid is valid.
// - Two cylinders with a disc 0.006 mm thick between them, its band spoiled:
//   the band round the side (a face on the cylinder with a seam) goes, 4
//   faces left.
// - The same blocks with a slab 0.03 mm thick: nothing taken out, the bands
//   listed as wider than the tolerance (with their area); a plain block:
//   nothing to take out.
// - The blocks with the slab 0.004 mm thick, spoiled, the top band's two
//   long sides' 3D curves moved 0.044 mm apart, off it, within their
//   tolerance of 0.03 mm, their curves on the band's surface stored as they
//   were (mitcad#5157): measured on its face (its outline
//   0.004 mm wide) the top band goes with the other three, the blocks' tops
//   sewn into one edge where its outline was; the body cleaned keeps its
//   curves and tolerances.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/sliver_faces.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kTolerance = 0.01;

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

double area(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// The band on top of the blocks (its middle at z = 10): its two long sides'
// 3D curves moved 0.02 mm apart along X, off the band, each of them and
// their vertices given a tolerance of 0.03 mm, so that the curves lie within
// their tolerance of the faces but 0.044 mm apart, while the band's own
// outline (its edges' curves on its surface) stays 0.004 mm wide
// (mitcad#5157). The band's sides measured between their 3D curves are then
// wider than four times the tolerance.
// The band's surface was replaced when it was spoiled, and an edge's curve
// on a face is stored for the face's surface: without one stored, the curve
// on a plane is the 3D curve projected onto it, which would move with the
// 3D curve. So each long side first gets its curve on the band's (moved)
// surface stored, the projection of its 3D curve as it was, the way a file
// stores its faces' outlines; the short sides keep none, so the shape check
// still finds the band's own surface off them.
void loosen_top_band(const TopoDS_Shape& solid) {
  BRep_Builder builder;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    if (props.Mass() >= 1.0 || props.CentreOfMass().Z() < 9.9) {
      continue;
    }
    const TopoDS_Face& band = TopoDS::Face(it.Current());
    const double middle = props.CentreOfMass().X();
    for (TopExp_Explorer e(band, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      GProp_GProps length;
      BRepGProp::LinearProperties(edge, length);
      if (length.Mass() < 1.0) {
        continue;
      }
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom2d_Curve> outline = BRep_Tool::CurveOnSurface(edge, band, first, last);
      CHECK(!outline.IsNull());
      if (outline.IsNull()) {
        continue;
      }
      builder.UpdateEdge(edge, outline, band, BRep_Tool::Tolerance(edge));
      const occ::handle<Geom_Curve> moved =
        occ::down_cast<Geom_Curve>(BRep_Tool::Curve(edge, first, last)->Copy());
      const double side = moved->Value(0.5 * (first + last)).X() < middle ? -1.0 : 1.0;
      moved->Translate(gp_Vec(0.02 * side, 0.0, 0.0));
      builder.UpdateEdge(edge, moved, 0.03);
      for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
        builder.UpdateVertex(TopoDS::Vertex(v.Current()), 0.03);
      }
    }
  }
}

// The one solid of a fuse of the shapes, each face named S:f<i>; with
// `spoiled`, the surface of each face under 1 mm2 (the bands: 0.04 mm2 on
// the blocks, 0.19 mm2 round the cylinder; every other face here is over
// 75 mm2) is moved
// 0.002 mm along each axis, off its edges, which makes the solid invalid at
// the bands (the shape is the test's own, made here); with `loose`, the
// band on top of the blocks is loosened too (loosen_top_band).
g::ShapePtr fused(const std::vector<TopoDS_Shape>& parts, bool spoiled, bool loose = false) {
  TopoDS_Shape result = parts.front();
  for (std::size_t i = 1; i < parts.size(); ++i) {
    BRepAlgoAPI_Fuse fuse(result, parts[i]);
    fuse.Build();
    CHECK(fuse.IsDone());
    result = fuse.Shape();
  }
  TopoDS_Shape solid;
  int solids = 0;
  for (TopExp_Explorer it(result, TopAbs_SOLID); it.More(); it.Next(), ++solids) {
    solid = it.Current();
  }
  CHECK(solids == 1);
  if (spoiled) {
    BRep_Builder builder;
    for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Current());
      if (area(face) >= 1.0) {
        continue;
      }
      TopLoc_Location location;
      const occ::handle<Geom_Surface> moved = occ::down_cast<Geom_Surface>(BRep_Tool::Surface(face, location)->Copy());
      moved->Translate(gp_Vec(0.002, 0.002, 0.002));
      builder.UpdateFace(face, moved, location, BRep_Tool::Tolerance(face));
    }
    CHECK(!BRepCheck_Analyzer(solid).IsValid());
  }
  if (loose) {
    loosen_top_band(solid);
  }
  const g::Shape plain(solid);
  std::vector<g::Shape::NamedFace> faces;
  for (int i = 0; i < plain.face_count(); ++i) {
    faces.push_back({plain.face(i), {"S:f" + std::to_string(i)}});
  }
  return std::make_shared<g::Shape>(solid, faces);
}

// Two blocks 10 x 10 x 10 with a slab `gap` thick between them along X.
g::ShapePtr blocks(double gap, bool spoiled, bool loose = false) {
  return fused({BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(10, 10, 10)).Shape(),
                BRepPrimAPI_MakeBox(gp_Pnt(10, 0, 0), gp_Pnt(10 + gap, 10, 10)).Shape(),
                BRepPrimAPI_MakeBox(gp_Pnt(10 + gap, 0, 0), gp_Pnt(20 + gap, 10, 10)).Shape()},
               spoiled, loose);
}

// What loosen_top_band changed: the largest edge tolerance of the shape,
// and the largest distance along X from the slab's middle (x = 10.002) of
// the middle of an edge's 3D curve at the top (z = 10) near the slab.
std::pair<double, double> loosened(const TopoDS_Shape& shape) {
  double tolerance = 0.0;
  double farthest = 0.0;
  for (TopExp_Explorer e(shape, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(edge));
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    if (curve.IsNull()) {
      continue;
    }
    const gp_Pnt middle = curve->Value(0.5 * (first + last));
    const double off = std::abs(middle.X() - 10.002);
    if (std::abs(middle.Z() - 10.0) < 0.1 && off < 0.1) {
      farthest = std::max(farthest, off);
    }
  }
  return {tolerance, farthest};
}

bool valid_closed_solid(const TopoDS_Shape& shape) {
  int solids = 0;
  bool closed = true;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  for (TopExp_Explorer it(shape, TopAbs_SHELL); it.More(); it.Next()) {
    closed = closed && BRep_Tool::IsClosed(it.Current());
  }
  return solids == 1 && closed && BRepCheck_Analyzer(shape).IsValid();
}

// The names of the faces of `shape`; with `narrow`, only of the faces under
// 0.1 mm2, else of the others.
std::vector<std::string> names(const g::Shape& shape, bool narrow) {
  std::vector<std::string> out;
  for (int i = 0; i < shape.face_count(); ++i) {
    if ((area(shape.face(i)) < 0.1) != narrow) {
      continue;
    }
    for (const std::string& name : shape.face_names(i)) {
      out.push_back(name);
    }
  }
  return out;
}

// Whether the cleaned body bounds `expected`, the volume of the parts fused
// (the spoiled body's own is no measure: a band's surface moved off its
// edges counts a volume of its own), within `limit`; when not, the volumes,
// each face's area before and after, and the cleaning's details on stderr,
// to show where the volume went.
bool same_volume(const g::Shape& body, const g::SliverCleaning& cleaning, double expected, double limit) {
  const double after = volume(cleaning.body->occt());
  if (std::abs(after - expected) < limit) {
    return true;
  }
  std::fprintf(stderr, "volume expected %.9g, before %.9g, after %.9g\n", expected, volume(body.occt()), after);
  for (int i = 0; i < body.face_count(); ++i) {
    std::fprintf(stderr, "  face %d before: area %.9g\n", i, area(body.face(i)));
  }
  for (int i = 0; i < cleaning.body->face_count(); ++i) {
    std::fprintf(stderr, "  face %d after: area %.9g\n", i, area(cleaning.body->face(i)));
  }
  std::fprintf(stderr, "%s\n", cleaning.details.c_str());
  return false;
}

bool holds(const std::vector<std::string>& list, const std::string& name) {
  for (const std::string& entry : list) {
    if (entry == name) {
      return true;
    }
  }
  return false;
}

void test_blocks_with_a_thin_slab() {
  const g::ShapePtr body = blocks(0.004, true);
  CHECK(body->face_count() == 14);
  const double before = volume(body->occt());
  const std::vector<std::string> kept = names(*body, false);
  const std::vector<std::string> bands = names(*body, true);
  CHECK(kept.size() == 10);
  CHECK(bands.size() == 4);

  const g::SliverCleaning cleaning = g::clean_sliver_faces(*body, kTolerance);
  CHECK(cleaning.faces == 4);
  CHECK(cleaning.body != nullptr);
  if (cleaning.body == nullptr) {
    return;
  }
  CHECK(cleaning.details.find("taken out: a band 0.004 mm wide") != std::string::npos);
  const g::Shape& cleaned = *cleaning.body;
  CHECK(cleaned.face_count() == 10);
  CHECK(valid_closed_solid(cleaned.occt()));
  // The blocks' and the slab's volume: the faces around meet somewhere
  // within the band's width, so within the tolerance times the blocks'
  // section (10 x 10).
  CHECK(same_volume(*body, cleaning, 10.0 * 10.0 * 20.004, kTolerance * 100.0));
  const std::vector<std::string> after = names(cleaned, false);
  CHECK(after.size() == 10);
  for (const std::string& name : kept) {
    CHECK(holds(after, name));
  }
  for (const std::string& name : bands) {
    CHECK(!holds(after, name));
  }
  // The blocks' tops meet in one edge: no edge of the body is as short as
  // a band was wide.
  for (int i = 0; i < cleaned.edge_count(); ++i) {
    GProp_GProps props;
    BRepGProp::LinearProperties(cleaned.edge(i), props);
    CHECK(props.Mass() > 1.0);
  }
  // The body cleaned is as it was.
  CHECK(body->face_count() == 14);
  CHECK(std::abs(volume(body->occt()) - before) < 1e-9);
  CHECK(names(*body, true).size() == 4);
}

void test_a_valid_solid_stays() {
  const g::ShapePtr body = blocks(0.004, false);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const g::SliverCleaning cleaning = g::clean_sliver_faces(*body, kTolerance);
  CHECK(cleaning.faces == 0);
  CHECK(cleaning.body == nullptr);
  CHECK(cleaning.details.find("kept: a band 0.004 mm wide") != std::string::npos);
  CHECK(cleaning.details.find("its solid is valid") != std::string::npos);
  CHECK(cleaning.details.find("taken out") == std::string::npos);
}

void test_cylinders_with_a_thin_disc() {
  const gp_Ax2 low(gp_Pnt(0, 0, 0), gp::DZ());
  const gp_Ax2 middle(gp_Pnt(0, 0, 5), gp::DZ());
  const gp_Ax2 high(gp_Pnt(0, 0, 5.006), gp::DZ());
  const g::ShapePtr body = fused({BRepPrimAPI_MakeCylinder(low, 5.0, 5.0).Shape(),
                                  BRepPrimAPI_MakeCylinder(middle, 5.0, 0.006).Shape(),
                                  BRepPrimAPI_MakeCylinder(high, 5.0, 5.0).Shape()},
                                 true);
  CHECK(body->face_count() == 5);
  const double before = volume(body->occt());
  const g::SliverCleaning cleaning = g::clean_sliver_faces(*body, kTolerance);
  CHECK(cleaning.faces == 1);
  CHECK(cleaning.body != nullptr);
  if (cleaning.body == nullptr) {
    return;
  }
  CHECK(cleaning.body->face_count() == 4);
  CHECK(valid_closed_solid(cleaning.body->occt()));
  // As with the blocks: the cylinders' and the disc's volume, within the
  // tolerance times their section (pi 5^2).
  CHECK(same_volume(*body, cleaning, kPi * 25.0 * 10.006, kTolerance * kPi * 25.0));
  CHECK(names(*cleaning.body, false).size() == 4);
  // The body cleaned is as it was.
  CHECK(body->face_count() == 5);
  CHECK(std::abs(volume(body->occt()) - before) < 1e-9);
}

void test_a_band_whose_sides_lie_off_it() {
  const g::ShapePtr body = blocks(0.004, true, true);
  CHECK(body->face_count() == 14);
  const double before = volume(body->occt());
  const std::pair<double, double> loose = loosened(body->occt());
  CHECK(std::abs(loose.first - 0.03) < 1e-9);
  CHECK(std::abs(loose.second - 0.022) < 1e-6);
  const std::vector<std::string> kept = names(*body, false);

  const g::SliverCleaning cleaning = g::clean_sliver_faces(*body, kTolerance);
  // The top band too, measured on its face: between its sides' 3D curves it
  // is wider than four times the tolerance.
  CHECK(cleaning.faces == 4);
  const bool listed = cleaning.details.find("taken out: a band 0.004 mm wide on its face (over 0.04 mm between "
                                            "its edges' 3D curves) and ") != std::string::npos;
  CHECK(listed);
  CHECK(cleaning.body != nullptr);
  if (cleaning.faces != 4 || !listed || cleaning.body == nullptr) {
    std::fprintf(stderr, "the cleaning's lines:\n%s\n", cleaning.details.c_str());
  }
  if (cleaning.body == nullptr) {
    return;
  }
  // Sewn where the band's outline is: the blocks' tops meet in one edge.
  const g::Shape& cleaned = *cleaning.body;
  CHECK(cleaned.face_count() == 10);
  CHECK(valid_closed_solid(cleaned.occt()));
  CHECK(same_volume(*body, cleaning, 10.0 * 10.0 * 20.004, kTolerance * 100.0));
  const std::vector<std::string> after = names(cleaned, false);
  CHECK(after.size() == 10);
  for (const std::string& name : kept) {
    CHECK(holds(after, name));
  }
  // The body cleaned is as it was: its sides' 3D curves and tolerances too.
  CHECK(body->face_count() == 14);
  CHECK(std::abs(volume(body->occt()) - before) < 1e-9);
  const std::pair<double, double> still = loosened(body->occt());
  CHECK(std::abs(still.first - loose.first) < 1e-12);
  CHECK(std::abs(still.second - loose.second) < 1e-12);
}

void test_wider_bands_and_none() {
  const g::SliverCleaning wider = g::clean_sliver_faces(*blocks(0.03, false), kTolerance);
  CHECK(wider.faces == 0);
  CHECK(wider.body == nullptr);
  CHECK(wider.details.find("kept: a band 0.03 mm wide") != std::string::npos);
  CHECK(wider.details.find(" mm2 (wider than the tolerance)") != std::string::npos);
  CHECK(wider.details.find("wider than the tolerance") != std::string::npos);
  const g::SliverCleaning none =
      g::clean_sliver_faces(*fused({BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape()}, false), kTolerance);
  CHECK(none.faces == 0);
  CHECK(none.body == nullptr);
  CHECK(none.details.empty());
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(sliver_faces) {
  test::guarded("blocks with a thin slab", test::test_blocks_with_a_thin_slab);
  test::guarded("a valid solid stays", test::test_a_valid_solid_stays);
  test::guarded("cylinders with a thin disc", test::test_cylinders_with_a_thin_disc);
  test::guarded("wider bands and none", test::test_wider_bands_and_none);
  test::guarded("a band whose sides lie off it", test::test_a_band_whose_sides_lie_off_it);  if (test::failures == 0) {
    std::puts("test_sliver_faces: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
