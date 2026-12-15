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
//   listed as wider than the tolerance; a plain block: nothing to take out.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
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

// The one solid of a fuse of the shapes, each face named S:f<i>; with
// `spoiled`, the surface of each face under 1 mm2 (the bands: 0.04 mm2 on
// the blocks, 0.19 mm2 round the cylinder; every other face here is over
// 75 mm2) is moved
// 0.002 mm along each axis, off its edges, which makes the solid invalid at
// the bands (the shape is the test's own, made here).
g::ShapePtr fused(const std::vector<TopoDS_Shape>& parts, bool spoiled) {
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
  const g::Shape plain(solid);
  std::vector<g::Shape::NamedFace> faces;
  for (int i = 0; i < plain.face_count(); ++i) {
    faces.push_back({plain.face(i), {"S:f" + std::to_string(i)}});
  }
  return std::make_shared<g::Shape>(solid, faces);
}

// Two blocks 10 x 10 x 10 with a slab `gap` thick between them along X.
g::ShapePtr blocks(double gap, bool spoiled) {
  return fused({BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(10, 10, 10)).Shape(),
                BRepPrimAPI_MakeBox(gp_Pnt(10, 0, 0), gp_Pnt(10 + gap, 10, 10)).Shape(),
                BRepPrimAPI_MakeBox(gp_Pnt(10 + gap, 0, 0), gp_Pnt(20 + gap, 10, 10)).Shape()},
               spoiled);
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

void test_wider_bands_and_none() {
  const g::SliverCleaning wider = g::clean_sliver_faces(*blocks(0.03, false), kTolerance);
  CHECK(wider.faces == 0);
  CHECK(wider.body == nullptr);
  CHECK(wider.details.find("kept: a band 0.03 mm wide") != std::string::npos);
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
  if (test::failures == 0) {
    std::puts("test_sliver_faces: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
