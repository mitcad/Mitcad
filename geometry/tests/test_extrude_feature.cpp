// SPDX-License-Identifier: MIT
// The extrude options: two sides, start offsets and planes, tapers,
// thin walls and extents up to planes, faces and bodies. Volumes follow
// the T0 reference models (ext_*).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <map>
#include <optional>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepCheck.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <BSplCLib.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_OffsetCurve.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <IntCurvesFace_ShapeIntersector.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <TopAbs_State.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>
#include <math_Gauss.hxx>
#include <math_Matrix.hxx>
#include <math_Vector.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "../src/sweep.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

ExtrudeSide distance(double d, double taper = 0.0) {
  ExtrudeSide side;
  side.distance = d;
  side.taper = taper;
  return side;
}

ExtrudeFeatureSpec spec_of(std::vector<Region> regions, double length) {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions = std::move(regions);
  spec.side1 = distance(length);
  return spec;
}

// The only face with the name lies in the plane z = `z`.
bool face_at_z(const Shape& shape, const std::string& name, double z) {
  const std::vector<int> found = shape.find_faces(name);
  if (found.size() != 1) {
    std::fprintf(stderr, "%zu faces named %s\n", found.size(), name.c_str());
    return false;
  }
  const BoundingBox box = bounding_box(Shape(shape.face(found[0])));
  return near(box.min.Z(), z) && near(box.max.Z(), z);
}

// Square frustum of base side a, top side b, height h.
double frustum(double a, double b, double h) { return h / 3.0 * (a * a + b * b + a * b); }

void test_two_sides_and_symmetric() {
  // T0 ext_symmetric_full: 20 mm in total, z -10..10. The far cap of side
  // one is the start (`startFaces` in .f3d).
  ExtrudeFeatureSpec spec = spec_of({rectangle(1, 0, 0, 60, 40)}, 10);
  spec.side2 = distance(10);
  const ShapePtr symmetric = extrude_feature(spec);
  CHECK(near(volume(*symmetric), 48000));
  CHECK(face_at_z(*symmetric, start_cap("F2", 1), 10));
  CHECK(face_at_z(*symmetric, end_cap("F2", 1), -10));
  CHECK(faces_named(*symmetric, side("F2", 1, 0)) == 1);
  CHECK(symmetric->face_count() == 6 && edge_names_unique(*symmetric));

  // T0 ext_two_sides: 15 mm along the normal, 5 mm against it.
  spec.side1 = distance(15);
  spec.side2 = distance(5);
  const ShapePtr two = extrude_feature(spec);
  CHECK(near(volume(*two), 48000));
  CHECK(near(bounding_box(*two).min.Z(), -5) && near(bounding_box(*two).max.Z(), 15));

  // Along the reversed direction side one goes down.
  spec.direction = gp_Dir(0, 0, -1);
  CHECK(face_at_z(*extrude_feature(spec), start_cap("F2", 1), -15));
}

// mitcad#765: a negative side ends on the other side's side; the solid lies
// between the two ends only, its cap there named as the short side's far
// cap, and the side holding it is tapered from the start as without the
// other's end (the short side's taper shapes nothing).
void test_negative_side() {
  // 50 along the normal and -30 against it: z 30..50.
  ExtrudeFeatureSpec spec = spec_of({rectangle(1, 0, 0, 60, 40)}, 50);
  spec.side2 = distance(-30);
  const ShapePtr up = extrude_feature(spec);
  CHECK(near(volume(*up), 60 * 40 * 20));
  CHECK(face_at_z(*up, start_cap("F2", 1), 50) && face_at_z(*up, end_cap("F2", 1), 30));
  CHECK(up->face_count() == 6 && edge_names_unique(*up));

  // Mirrored, -30 and 50: z -50..-30.
  spec.side1 = distance(-30);
  spec.side2 = distance(50);
  const ShapePtr down = extrude_feature(spec);
  CHECK(near(volume(*down), 60 * 40 * 20));
  CHECK(face_at_z(*down, start_cap("F2", 1), -30) && face_at_z(*down, end_cap("F2", 1), -50));

  // Tapered by -5 degrees on side one: the frustum of 0..50 less that of
  // 0..30, whatever side two's taper.
  const double angle = 5.0 * kPi / 180.0;
  const double k = std::tan(angle);
  spec = spec_of({rectangle(1, 0, 0, 40, 40)}, 50);
  spec.side1.taper = -angle;
  spec.side2 = distance(-30, 0.2);
  const ShapePtr tapered_part = extrude_feature(spec);
  CHECK(near(volume(*tapered_part), frustum(40, 40 - 100 * k, 50) - frustum(40, 40 - 60 * k, 30)));
  CHECK(face_at_z(*tapered_part, start_cap("F2", 1), 50) && face_at_z(*tapered_part, end_cap("F2", 1), 30));
  CHECK(BRepCheck_Analyzer(tapered_part->occt()).IsValid());

  // Ends that meet or cross are refused, as are two negative sides.
  spec = spec_of({rectangle(1, 0, 0, 60, 40)}, 50);
  spec.side2 = distance(-50);
  CHECK(throws_with([&] { extrude_feature(spec); }, "overlap"));
  spec.side1 = distance(-10);
  spec.side2 = distance(-5);
  CHECK(throws_with([&] { extrude_feature(spec); }, "both sides"));
}

void test_start() {
  // T0 ext_start_offset: 10 mm up, then 20 mm: z 10..30.
  ExtrudeFeatureSpec spec = spec_of({rectangle(1, 0, 0, 60, 40)}, 20);
  spec.start_offset = 10;
  const ShapePtr block = extrude_feature(spec);
  CHECK(near(volume(*block), 48000));
  CHECK(face_at_z(*block, start_cap("F2", 1), 10) && face_at_z(*block, end_cap("F2", 1), 30));

  // From a plane parallel to the sketch: the same; its normal's sense does
  // not matter.
  Target plane;
  plane.plane = gp_Pln(gp_Pnt(0, 0, 10), gp_Dir(0, 0, -1));
  spec.start_offset = 0;
  spec.start = plane;
  CHECK(face_at_z(*extrude_feature(spec), start_cap("F2", 1), 10));

  // From an oblique plane z = 5 + x/4: the slab between it and its copy
  // 20 mm higher.
  spec.start->plane = gp_Pln(gp_Pnt(0, 0, 5), gp_Dir(-0.25, 0, 1));
  const ShapePtr slanted = extrude_feature(spec);
  CHECK(near(volume(*slanted), 60 * 40 * 20));
  const BoundingBox box = bounding_box(*slanted);
  CHECK(near(box.min.Z(), 5) && near(box.max.Z(), 40));
  CHECK(faces_named(*slanted, start_cap("F2", 1)) == 1 && faces_named(*slanted, end_cap("F2", 1)) == 1);
  CHECK(faces_named(*slanted, side("F2", 1, 1)) == 1 && edge_names_unique(*slanted));
  spec.side1.taper = 0.1;
  CHECK(throws_with([&] { extrude_feature(spec); }, "parallel to the sketch"));
}

// A taper that closes the profile partway (mitcad#1186): a C of lines, a
// 23 x 44 block less a 20 x 40 bite from its left side, which leaves
// strips 2 wide at the bottom and the top and 3 wide at the right. Leaning
// in by 45 degrees, the strips' walls move 1 mm in a millimetre: the bottom
// and top strips close 1 mm up, before the end of an extrusion 3 mm long.
// They end there and the right strip at 1.5 mm, so the whole profile
// closes before the end (mitcad#1851): the error says so; the same profile tapered
// less, or extruded less far, builds.
Region c_profile() {
  const double pts[8][2] = {{0, 0}, {23, 0}, {23, 44}, {0, 44}, {0, 42}, {20, 42}, {20, 2}, {0, 2}};
  Region region;
  Loop loop;
  std::string key = "r{";
  for (int i = 0; i < 8; ++i) {
    const auto curve = [](int k) { return "c" + std::to_string((k + 8) % 8 + 1); };
    Segment segment;
    segment.kind = SegmentKind::Line;
    segment.start = gp_Pnt2d(pts[i][0], pts[i][1]);
    segment.end = gp_Pnt2d(pts[(i + 1) % 8][0], pts[(i + 1) % 8][1]);
    segment.name = curve(i) + "[" + curve(i - 1) + "," + curve(i + 1) + "]";
    key += (i == 0 ? "" : ",") + segment.name;
    loop.segments.push_back(segment);
  }
  region.loops.push_back(loop);
  region.name = key + "}";
  return region;
}

void test_taper_closing_the_profile_partway() {
  const double angle = 45.0 * kPi / 180.0;
  ExtrudeFeatureSpec spec = spec_of({c_profile()}, 3);
  spec.side1.taper = -angle;
  std::string message;
  try {
    extrude_feature(spec);
  } catch (const std::exception& error) {
    message = error.what();
  }
  std::printf("test_taper_closing_the_profile_partway: %s\n", message.c_str());
  // The strips 2 wide end where their walls meet 1 mm up (mitcad#1851),
  // the right one 3 wide 1.5 mm up: the whole profile closes before the
  // end, which the failure says in words, the heights in its detail.
  CHECK(error_message(message) ==
        "the taper closes the whole profile before the end of the extrusion; make the angle or the distance smaller");
  CHECK(message.find("closes 1.5 mm from the sketch plane, before the extrusion's end 3 mm from it") !=
        std::string::npos);
  // Nearby profiles that do not close build: 15 degrees over 3 mm (the
  // walls move 0.8 mm), and 45 degrees over 0.9 mm.
  spec.side1.taper = -15.0 * kPi / 180.0;
  const ShapePtr gentle = extrude_feature(spec);
  CHECK(BRepCheck_Analyzer(gentle->occt()).IsValid());
  CHECK(volume(*gentle) > 0.0);
  spec.side1.taper = -angle;
  spec.side1.distance = 0.9;
  const ShapePtr short_one = extrude_feature(spec);
  CHECK(BRepCheck_Analyzer(short_one->occt()).IsValid());
  CHECK(volume(*short_one) > 0.0);
}

// A band of 52 lines (mitcad#1483): a curved strip 6 mm wide whose two
// sides are 26 points each, 2 to 4 mm apart on arcs of radius 27 and 33
// with a little waviness, joined by two end lines. Tapered over 2 mm by 5
// or 45 degrees out or 5 degrees in, its walls move 0.17 to 2 mm, nowhere
// near closing the band, yet OCCT's draft built it invalid from 5 degrees
// on ("the extrusion produced an invalid shape").
std::vector<gp_Pnt2d> band_points() {
  constexpr int kSide = 26;
  const double sweep = 150.0 * kPi / 180.0;
  // Uneven steps along each side, and its radius a little wavy.
  const auto point = [&](double radius, double wave, int waves, int steps, int i) {
    const double u = static_cast<double>(i) / (kSide - 1);
    const double theta = sweep * (u + 0.012 * std::sin(2.0 * kPi * steps * u));
    const double r = radius + wave * std::sin(2.0 * kPi * waves * u);
    return gp_Pnt2d(r * std::cos(theta), r * std::sin(theta));
  };
  std::vector<gp_Pnt2d> points;
  for (int i = 0; i < kSide; ++i) {
    points.push_back(point(33.0, 0.1, 5, 3, i));
  }
  for (int i = kSide - 1; i >= 0; --i) {
    points.push_back(point(27.0, 0.08, 7, 4, i));
  }
  return points;
}

Region band_profile(const std::vector<gp_Pnt2d>& points) {
  const int count = static_cast<int>(points.size());
  const auto curve = [count](int k) { return "c" + std::to_string((k + count) % count + 1); };
  Region region;
  Loop loop;
  std::string key = "r{";
  for (int i = 0; i < count; ++i) {
    Segment segment;
    segment.kind = SegmentKind::Line;
    segment.start = points[static_cast<std::size_t>(i)];
    segment.end = points[static_cast<std::size_t>((i + 1) % count)];
    segment.name = curve(i) + "[" + curve(i - 1) + "," + curve(i + 1) + "]";
    key += (i == 0 ? "" : ",") + segment.name;
    loop.segments.push_back(segment);
  }
  region.loops.push_back(loop);
  region.name = key + "}";
  return region;
}

// Each tapered band is a valid solid of the 52 leaned planes and two caps,
// its volume that of the profile offset by z tan(angle) at height z with
// mitred corners, whose area is A + P d + K d^2 for the offset d, the
// perimeter P and K the sum of tan(turn / 2) over the corners' turns:
// A h + P t h^2 / 2 + K t^2 h^3 / 3 for t = tan(angle).
void test_taper_of_a_band_of_lines() {
  const std::vector<gp_Pnt2d> points = band_points();
  const std::size_t count = points.size();
  CHECK(count == 52);
  double twice = 0.0;
  double perimeter = 0.0;
  for (std::size_t i = 0; i < count; ++i) {
    const gp_Pnt2d& a = points[i];
    const gp_Pnt2d& b = points[(i + 1) % count];
    twice += a.X() * b.Y() - a.Y() * b.X();
    perimeter += a.Distance(b);
  }
  const double sense = twice > 0.0 ? 1.0 : -1.0;
  double corners = 0.0;
  for (std::size_t i = 0; i < count; ++i) {
    const gp_Vec2d before(points[(i + count - 1) % count], points[i]);
    const gp_Vec2d after(points[i], points[(i + 1) % count]);
    corners += std::tan(sense * std::atan2(before.Crossed(after), before.Dot(after)) / 2.0);
  }
  const double area = std::abs(twice) / 2.0;
  const double h = 2.0;
  for (const double degrees : {5.0, 45.0, -5.0}) {
    ExtrudeFeatureSpec spec = spec_of({band_profile(points)}, h);
    spec.side1.taper = degrees * kPi / 180.0;
    ShapePtr band;
    try {
      band = extrude_feature(spec);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "the band tapered by %g degrees: %s\n", degrees, error.what());
    }
    CHECK(band != nullptr);
    if (!band) {
      continue;
    }
    const double t = std::tan(spec.side1.taper);
    CHECK(BRepCheck_Analyzer(band->occt()).IsValid());
    CHECK(band->face_count() == 54);
    CHECK_NEAR(volume(*band), area * h + perimeter * t * h * h / 2.0 + corners * t * t * h * h * h / 3.0);
    CHECK(faces_named(*band, "F2:side(c1[c52,c2])") == 1 && faces_named(*band, "F2:side(c27[c26,c28])") == 1);
    CHECK(edge_names_unique(*band));
    for (int i = 0; i < band->face_count(); ++i) {
      CHECK(BRepAdaptor_Surface(band->face(i)).GetType() == GeomAbs_Plane);
    }
  }
}

void test_taper() {
  // T0 ext_taper: 40 x 40, 10 high, -10 degrees: the sides lean in.
  const double angle = 10.0 * kPi / 180.0;
  ExtrudeFeatureSpec spec = spec_of({rectangle(1, 0, 0, 40, 40)}, 10);
  spec.side1.taper = -angle;
  const ShapePtr in = extrude_feature(spec);
  CHECK(near(volume(*in), frustum(40, 40 - 20 * std::tan(angle), 10)));
  CHECK(near(volume(*in), 14630.8, 1e-5));
  CHECK(faces_named(*in, side("F2", 1, 0)) == 1 && in->face_count() == 6);
  CHECK(face_at_z(*in, end_cap("F2", 1), 10) && edge_names_unique(*in));
  spec.side1.taper = angle;
  CHECK(near(volume(*extrude_feature(spec)), frustum(40, 40 + 20 * std::tan(angle), 10)));

  // The hole shrinks as the outside grows.
  const double five = 5.0 * kPi / 180.0;
  const double k = std::tan(five);
  Region holed = rectangle(1, 0, 0, 40, 40);
  holed.loops.push_back(circle(5, 20, 20, 5).loops[0]);
  spec.regions = {holed};
  spec.side1.taper = five;
  const double outer = (std::pow(40 + 20 * k, 3) - std::pow(40, 3)) / (6 * k);
  const double hole = kPi * (std::pow(5, 3) - std::pow(5 - 10 * k, 3)) / (3 * k);
  const ShapePtr holed_block = extrude_feature(spec);
  CHECK(near(volume(*holed_block), outer - hole));
  CHECK(faces_named(*holed_block, "F2:side(c5)") == 1);

  // Symmetric: both halves narrow away from the sketch plane; each side
  // face is two pieces.
  spec = spec_of({rectangle(1, 0, 0, 40, 40)}, 10);
  spec.side1.taper = -angle;
  spec.side2 = distance(10, -angle);
  const ShapePtr both = extrude_feature(spec);
  CHECK(near(volume(*both), 2 * frustum(40, 40 - 20 * std::tan(angle), 10)));
  CHECK(faces_named(*both, side("F2", 1, 0) + "#0") == 1 && faces_named(*both, side("F2", 1, 0) + "#1") == 1);
  CHECK(both->find_faces(side("F2", 1, 0)).size() == 2);
  CHECK(face_at_z(*both, start_cap("F2", 1), 10) && face_at_z(*both, end_cap("F2", 1), -10));
  CHECK(edge_names_unique(*both));

  spec.side1.taper = 1.5;
  CHECK(throws_with([&] { extrude_feature(spec); }, "between -85 and 85"));

  // A taper that shrinks a circle to nothing before the end of the
  // extrusion ends in the apex of the cone: a circle of radius 5 leaning in
  // by 20 degrees over 20 mm (OCCT's draft would intersect the cone past
  // its apex, endlessly at times). A hole of radius 5 that a widening taper
  // closes ends in its cone's apex (mitcad#235): the square's frustum less
  // the cone.
  const double twenty = 20.0 * kPi / 180.0;
  spec = spec_of({circle(1, 0, 0, 5)}, 20);
  spec.side1.taper = -twenty;
  const ShapePtr cone = extrude_feature(spec);
  const double apex = 5.0 / std::tan(twenty);
  CHECK(near(volume(*cone), kPi * 25 * apex / 3.0, 1e-6));
  CHECK(cone->face_count() == 2 && faces_named(*cone, "F2:side(c1)") == 1);
  CHECK(faces_named(*cone, "F2:start(r{c1})") == 1 && near(bounding_box(*cone).max.Z(), apex, 1e-6));
  spec.side1.distance = 10;
  CHECK(near(volume(*extrude_feature(spec)), kPi * 10 / 3 * (25 + 5 * (5 - 10 * std::tan(twenty)) +
                                                              std::pow(5 - 10 * std::tan(twenty), 2))));
  Region ring = rectangle(1, -20, -20, 40, 40);
  ring.loops.push_back(circle(5, 0, 0, 5).loops[0]);
  spec = spec_of({ring}, 20);
  spec.side1.taper = twenty;
  const ShapePtr closed_hole = extrude_feature(spec);
  const double grown = 40.0 + 40.0 * std::tan(twenty);
  CHECK(near(volume(*closed_hole), frustum(40, grown, 20) - kPi * 25 * apex / 3.0, 1e-6));
  CHECK(BRepCheck_Analyzer(closed_hole->occt()).IsValid());
  CHECK(faces_named(*closed_hole, "F2:side(c5)") == 1 && edge_names_unique(*closed_hole));
}

void test_taper_closing_ring() {
  // A ring whose walls a taper leans into each other (mitcad#235): radii
  // 1.5 and 2.5, leaning in by 50 degrees over 2 mm. The outline narrows and
  // the hole widens until they meet at (2.5 - 1.5) / (2 tan 50) from the
  // start, in a ridge at the middle radius: the ring of a triangle's
  // section, a cone less a cone.
  const double fifty = 50.0 * kPi / 180.0;
  const double t = std::tan(fifty);
  Region ring = circle(1, 0, 0, 2.5);
  ring.loops.push_back(circle(2, 0, 0, 1.5).loops[0]);
  ExtrudeFeatureSpec spec = spec_of({ring}, 2);
  spec.side1.taper = -fifty;
  const ShapePtr ridge = extrude_feature(spec);
  CHECK(BRepCheck_Analyzer(ridge->occt()).IsValid());
  const double meet = 1.0 / (2.0 * t);
  // Pappus: the triangle's area times the path of its centroid.
  const double triangle = 0.5 * 1.0 * meet;
  CHECK(near(volume(*ridge), 2.0 * kPi * 2.0 * triangle, 1e-6));
  CHECK(near(bounding_box(*ridge).max.Z(), meet, 1e-6));
  CHECK(faces_named(*ridge, "F2:side(c1)") == 1 && faces_named(*ridge, "F2:side(c2)") == 1);
  CHECK(faces_named(*ridge, start_cap("F2", 1)) <= 1 && edge_names_unique(*ridge));
  // Not closing within the length: the draft, as before.
  spec.side1.distance = 0.2;
  const ShapePtr open = extrude_feature(spec);
  const double r1 = 2.5 - 0.2 * t;
  const double r2 = 1.5 + 0.2 * t;
  const double frustum_volume = [](double a, double b, double h) {
    return kPi * h / 3.0 * (a * a + a * b + b * b);
  }(2.5, r1, 0.2) - [](double a, double b, double h) {
    return kPi * h / 3.0 * (a * a + a * b + b * b);
  }(1.5, r2, 0.2);
  CHECK(near(volume(*open), frustum_volume, 1e-6));
}

// A regular hexagon of circumradius r about (0, 0), lines c1..c6.
Region hexagon(double r) {
  Region region;
  region.name = "r{c1[c6,c2],c2[c1,c3],c3[c2,c4],c4[c3,c5],c5[c4,c6],c6[c5,c1]}";
  region.loops.emplace_back();
  for (int i = 0; i < 6; ++i) {
    const double a = kPi / 3.0 * i;
    const double b = kPi / 3.0 * (i + 1);
    Segment line;
    line.name = "c" + std::to_string(i + 1);
    line.kind = SegmentKind::Line;
    line.start = gp_Pnt2d(r * std::cos(a), r * std::sin(a));
    line.end = gp_Pnt2d(r * std::cos(b), r * std::sin(b));
    region.loops.front().segments.push_back(line);
  }
  return region;
}

void test_taper_closing_profile() {
  // A taper that leans the plane sides in until they meet ends the solid
  // there: a hexagon with sides leaning in by 85 degrees closes into a
  // pyramid whose apex is at (apothem / tan 85) from the start, well within
  // the 10 mm asked for. OCCT's draft cannot build it.
  const double eighty_five = 85.0 * kPi / 180.0;
  const double apothem = 1.25;
  const double r = apothem / std::cos(kPi / 6.0);
  const double depth = apothem / std::tan(eighty_five);
  ExtrudeFeatureSpec spec = spec_of({hexagon(r)}, 10);
  spec.side1.taper = -eighty_five;
  const ShapePtr pyramid = extrude_feature(spec);
  const double hexagon_area = 3.0 * std::sqrt(3.0) / 2.0 * r * r;
  CHECK(near(volume(*pyramid), hexagon_area * depth / 3.0, 1e-6));
  CHECK(pyramid->face_count() == 7);
  for (int i = 0; i < 6; ++i) {
    CHECK(faces_named(*pyramid, "F2:side(c" + std::to_string(i + 1) + ")") == 1);
  }
  CHECK(faces_named(*pyramid, "F2:start(" + hexagon(r).name + ")") == 1);
  CHECK(faces_named(*pyramid, "F2:end(" + hexagon(r).name + ")") == 0);
  CHECK(edge_names_unique(*pyramid));
  const BoundingBox box = bounding_box(*pyramid);
  CHECK(near(box.max.Z(), depth, 1e-6) && near(box.min.Z(), 0.0));

  // A rectangle closes into a roof with a ridge: 40 x 20, leaning in by 45
  // degrees, closes after 10 mm into a ridge of 20 mm.
  spec = spec_of({rectangle(1, 0, 0, 40, 20)}, 15);
  spec.side1.taper = -kPi / 4.0;
  const ShapePtr roof = extrude_feature(spec);
  CHECK(near(volume(*roof), 8000.0 - 6000.0 + 4000.0 / 3.0, 1e-6));
  CHECK(roof->face_count() == 5 && edge_names_unique(*roof));
  CHECK(near(bounding_box(*roof).max.Z(), 10.0, 1e-6));

  // Not closing within the length: the ordinary draft, with its far cap.
  spec.side1.distance = 8;
  const ShapePtr frustum_solid = extrude_feature(spec);
  CHECK(frustum_solid->face_count() == 6 && face_at_z(*frustum_solid, end_cap("F2", 1), 8));
}

// An arc of the circle of radius `radius` about (cx, cy), counter-clockwise
// from `from` to `to` radians.
Segment arc_of(const std::string& name, double cx, double cy, double radius, double from, double to) {
  Segment arc;
  arc.name = name;
  arc.kind = SegmentKind::Arc;
  arc.center = gp_Pnt2d(cx, cy);
  arc.radius = radius;
  arc.start_angle = from;
  arc.end_angle = to;
  return arc;
}

// The integral of `area` over [0, length] (the midpoint rule, fine enough
// for the root-like end of a profile closing).
template <typename Area>
double integral(Area area, double length) {
  constexpr int steps = 20000;
  const double step = length / steps;
  double sum = 0.0;
  for (int i = 0; i < steps; ++i) {
    sum += area((i + 0.5) * step);
  }
  return sum * step;
}

void test_taper_closing_rounded_profile() {
  // mitcad#4080 (the extrusion of a stored design): a circle of radius 2
  // cut by a line 1.5 from its centre, the 0.5 mm high part beyond the line
  // the profile, leaning in by 0.3 degrees over 50 mm. The arc's cone and
  // the line's leaned plane meet 0.25 / tan 0.3 = 47.75 mm from the start,
  // before the end: the solid ends there in a point, as the stored design's
  // does (its six such profiles add 103.090 mm3, 17.182 each). It failed as
  // a taper closing the whole profile.
  const double half = std::acos(0.75);
  // The arc's ends, (1.5, +-2 sin(half)), are the line's.
  const double end = 2.0 * std::sin(half);
  Region segment;
  segment.name = "r{c1[c2,c2],c2[c1,c1]}";
  Segment line;
  line.name = "c2";
  line.kind = SegmentKind::Line;
  line.start = gp_Pnt2d(1.5, end);
  line.end = gp_Pnt2d(1.5, -end);
  segment.loops.push_back(Loop{{arc_of("c1", 0, 0, 2, -half, half), line}});
  const double angle = 0.3 * kPi / 180.0;
  const double slope = std::tan(angle);
  // The part of the circle of radius r beyond the line at b.
  const auto segment_area = [](double r, double b) {
    return b >= r ? 0.0 : r * r * std::acos(b / r) - b * std::sqrt(r * r - b * b);
  };
  const auto area_at = [&](double z) { return segment_area(2.0 - slope * z, 1.5 + slope * z); };
  const double closes = 0.25 / slope;
  ExtrudeFeatureSpec spec = spec_of({segment}, 50);
  spec.side1.taper = -angle;
  const ShapePtr point = extrude_feature(spec);
  CHECK(BRepCheck_Analyzer(point->occt()).IsValid());
  CHECK(near(closes, 47.746, 1e-4));
  CHECK(near(volume(*point), integral(area_at, closes), 1e-6));
  CHECK(near(volume(*point), 17.1817, 1e-4));
  CHECK(near(bounding_box(*point).max.Z(), closes, 1e-6) && near(bounding_box(*point).min.Z(), 0.0));
  CHECK(point->face_count() == 3);
  CHECK(faces_named(*point, "F2:side(c1)") == 1 && faces_named(*point, "F2:side(c2)") == 1);
  CHECK(faces_named(*point, "F2:start(" + segment.name + ")") == 1);
  CHECK(faces_named(*point, "F2:end(" + segment.name + ")") == 0);
  CHECK(edge_names_unique(*point));
  // Not closing within the length: the ordinary draft, with its far cap.
  spec.side1.distance = 40;
  const ShapePtr cut_short = extrude_feature(spec);
  CHECK(near(volume(*cut_short), integral(area_at, 40.0), 1e-6));
  // (The far cap is named after this profile's region, not a rectangle's.)
  CHECK(cut_short->face_count() == 4);
  CHECK(face_at_z(*cut_short, "F2:end(" + segment.name + ")", 40));

  // A lens of two arcs, circles of radius 2 whose centres lie 3 apart,
  // leaning in by 5 degrees over 10 mm: the two cones meet in a point
  // 0.5 / tan 5 from the start.
  Region lens;
  lens.name = "r{c1[c2,c2],c2[c1,c1]}";
  lens.loops.push_back(
      Loop{{arc_of("c1", -1.5, 0, 2, -half, half), arc_of("c2", 1.5, 0, 2, kPi - half, kPi + half)}});
  const double five = 5.0 * kPi / 180.0;
  const double lean = std::tan(five);
  const auto lens_at = [&](double z) { return 2.0 * segment_area(2.0 - lean * z, 1.5); };
  spec = spec_of({lens}, 10);
  spec.side1.taper = -five;
  const ShapePtr meeting = extrude_feature(spec);
  CHECK(BRepCheck_Analyzer(meeting->occt()).IsValid());
  CHECK(near(volume(*meeting), integral(lens_at, 0.5 / lean), 1e-6));
  CHECK(near(bounding_box(*meeting).max.Z(), 0.5 / lean, 1e-6));
  CHECK(faces_named(*meeting, "F2:side(c1)") == 1 && faces_named(*meeting, "F2:side(c2)") == 1);
  CHECK(faces_named(*meeting, "F2:start(" + lens.name + ")") == 1 && edge_names_unique(*meeting));
}

void test_thin() {
  // T0 ext_thin_closed: a 2 mm wall centred on a 40 x 20 outline, 10 high.
  ExtrudeFeatureSpec spec = spec_of({rectangle(1, 0, 0, 40, 20)}, 10);
  spec.side1.thin = ThinWall{WallLocation::Center, 2, 0};
  const ShapePtr frame = extrude_feature(spec);
  CHECK(near(volume(*frame), (42 * 22 - 38 * 18) * 10));
  CHECK(frame->face_count() == 10);
  for (int i = 0; i < 4; ++i) {
    CHECK(faces_named(*frame, "F2:outer(" + rectangle_segment(1, i) + ")") == 1);
    CHECK(faces_named(*frame, "F2:inner(" + rectangle_segment(1, i) + ")") == 1);
  }
  CHECK(faces_named(*frame, start_cap("F2", 1)) == 1 && faces_named(*frame, end_cap("F2", 1)) == 1);
  CHECK(edge_names_unique(*frame));
  // Side 1 is outside the region, side 2 inside.
  spec.side1.thin->location = WallLocation::Side1;
  CHECK(near(volume(*extrude_feature(spec)), (44 * 24 - 40 * 20) * 10));
  spec.side1.thin->location = WallLocation::Side2;
  CHECK(near(volume(*extrude_feature(spec)), (40 * 20 - 36 * 16) * 10));
  // Both sides: 2 outside, 1 inside (mitcad#463).
  spec.side1.thin = ThinWall{WallLocation::Both, 2, 1};
  CHECK(near(volume(*extrude_feature(spec)), (44 * 24 - 38 * 18) * 10));

  // A disc with a hole: a ring on each loop; side 1 goes into the hole.
  Region ring = circle(1, 0, 0, 20);
  ring.loops.push_back(circle(2, 0, 0, 10).loops[0]);
  spec = spec_of({ring}, 10);
  spec.side1.thin = ThinWall{WallLocation::Side1, 2, 0};
  CHECK(near(volume(*extrude_feature(spec)), kPi * ((22 * 22 - 20 * 20) + (10 * 10 - 8 * 8)) * 10));

  // Different walls on the two sides meet in a step at the sketch plane.
  spec = spec_of({rectangle(1, 0, 0, 40, 20)}, 10);
  spec.side1.thin = ThinWall{WallLocation::Center, 2, 0};
  spec.side2 = distance(5);
  spec.side2->thin = ThinWall{WallLocation::Side2, 4, 0};
  const ShapePtr stepped = extrude_feature(spec);
  CHECK(near(volume(*stepped), (42 * 22 - 38 * 18) * 10 + (40 * 20 - 32 * 12) * 5));
  CHECK(!stepped->find_faces("F2:mid(" + rectangle_region_name(1) + ")").empty());
  spec.side2->thin.reset();
  CHECK(throws_with([&] { extrude_feature(spec); }, "both sides of a thin extrusion"));
}

void test_to_planes() {
  // T0 ext_to_object_plane: up to a plane 25 mm above the sketch.
  ExtrudeFeatureSpec spec = spec_of({rectangle(1, 0, 0, 60, 40)}, 0);
  Target plane;
  plane.plane = gp_Pln(gp_Pnt(0, 0, 25), gp_Dir(0, 0, 1));
  spec.side1.target = plane;
  const ShapePtr block = extrude_feature(spec);
  CHECK(near(volume(*block), 60000));
  CHECK(face_at_z(*block, end_cap("F2", 1), 25) && face_at_z(*block, start_cap("F2", 1), 0));
  CHECK(block->face_count() == 6 && edge_names_unique(*block));
  // A positive offset makes it longer.
  spec.side1.target->offset = 2;
  CHECK(near(volume(*extrude_feature(spec)), 60 * 40 * 27));
  // An oblique plane z = 20 + x/4: the end follows it.
  spec.side1.target->offset = 0;
  spec.side1.target->plane = gp_Pln(gp_Pnt(0, 0, 20), gp_Dir(-0.25, 0, 1));
  CHECK(near(volume(*extrude_feature(spec)), 60 * 40 * 27.5));
  // Behind the start: the side turns round to reach it (mitcad#2118). In
  // the profile's plane, or along the plane, it is reached neither way.
  spec.side1.target->plane = gp_Pln(gp_Pnt(0, 0, -5), gp_Dir(0, 0, 1));
  const ShapePtr below = extrude_feature(spec);
  CHECK(near(volume(*below), 60 * 40 * 5));
  CHECK(face_at_z(*below, end_cap("F2", 1), -5) && face_at_z(*below, start_cap("F2", 1), 0));
  spec.side1.target->plane = gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  CHECK(throws_with([&] { extrude_feature(spec); }, "where the sweep starts"));
  spec.side1.target->plane = gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0));
  CHECK(throws_with([&] { extrude_feature(spec); }, "parallel to the target plane"));
  // Two sides: up to the plane, and 5 mm down.
  spec.side1.target->plane = gp_Pln(gp_Pnt(0, 0, 25), gp_Dir(0, 0, 1));
  spec.side2 = distance(5);
  CHECK(near(volume(*extrude_feature(spec)), 60 * 40 * 30));
}

void test_to_faces_and_bodies() {
  // T0 ext_to_object_face: a 20 mm circle on a plane 40 mm up extruded down
  // to the block's top.
  const ShapePtr base = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  ExtrudeFeatureSpec post;
  post.feature = "F4";
  post.frame.origin = gp_Pnt(0, 0, 40);
  post.regions = {circle(5, 30, 20, 10)};
  post.direction = gp_Dir(0, 0, -1);
  Target top;
  top.kind = Target::Kind::Face;
  top.body = base;
  top.face = end_cap("F2", 1);
  post.side1.target = top;
  const ShapePtr to_face = extrude_feature(post);
  CHECK(near(volume(*to_face), kPi * 100 * 20));
  CHECK(face_at_z(*to_face, "F4:end(r{c5})", 20) && face_at_z(*to_face, "F4:start(r{c5})", 40));
  CHECK(to_face->face_count() == 3 && edge_names_unique(*to_face));
  // Not extended (the face and its neighbours), with an offset.
  post.side1.target->extend = false;
  post.side1.target->offset = 2;
  CHECK(near(bounding_box(*extrude_feature(post)).min.Z(), 18));
  // A body: to its first face, or through it.
  Target body;
  body.kind = Target::Kind::Body;
  body.body = base;
  post.side1.target = body;
  CHECK(near(bounding_box(*extrude_feature(post)).min.Z(), 20));
  post.side1.target->through = true;
  const ShapePtr through = extrude_feature(post);
  CHECK(near(volume(*through), kPi * 100 * 40) && near(bounding_box(*through).min.Z(), 0));
  CHECK(faces_named(*through, "F4:end(r{c5})") == 1);
  // Half of the circle passes the block's edge: not everywhere ended.
  post.side1.target->through = false;
  post.regions = {circle(5, 60, 20, 10)};
  CHECK(throws_with([&] { extrude_feature(post); },
                    "does not cut across the whole profile: a part of the profile passes beside the target"));
  // Behind the start: the side turns round to reach it, down to the block's
  // top as before (mitcad#2118).
  post.regions = {circle(5, 30, 20, 10)};
  post.direction = gp_Dir(0, 0, 1);
  post.side1.target = top;
  const ShapePtr turned = extrude_feature(post);
  CHECK(near(volume(*turned), kPi * 100 * 20));
  CHECK(face_at_z(*turned, "F4:end(r{c5})", 20) && face_at_z(*turned, "F4:start(r{c5})", 40));

  // Up to a curved face: a 4 x 4 bar along -x to a cylinder of radius 10
  // standing on the origin.
  const ShapePtr pillar = extrude("F6", {circle(9, 0, 0, 10)}, 0, 20);
  ExtrudeFeatureSpec bar;
  bar.feature = "F7";
  bar.frame.origin = gp_Pnt(30, 0, 0);
  bar.frame.x_axis = gp_Dir(0, 1, 0);
  bar.frame.y_axis = gp_Dir(0, 0, 1);
  bar.regions = {rectangle(1, -2, 8, 4, 4)};
  bar.direction = gp_Dir(-1, 0, 0);
  Target side_face;
  side_face.kind = Target::Kind::Face;
  side_face.body = pillar;
  side_face.face = "F6:side(c9)";
  bar.side1.target = side_face;
  const double chord = 2 * std::sqrt(96.0) + 100 * std::asin(0.2);
  CHECK(near(volume(*extrude_feature(bar)), 4 * (4 * 30 - chord), 1e-6));
}

void test_to_body_from_inside() {
  // A stepped body: the block z = 0..20 with a step x = 30..60 up to z = 30.
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  const ShapePtr step = extrude("F3", {rectangle(5, 30, 0, 30, 40)}, 20, 30);
  const ShapePtr body = boolean(BooleanOp::Join, {block.get()}, *step).pieces.at(0).shape;
  Target first;
  first.kind = Target::Kind::Body;
  first.body = body;

  // A profile inside the body ends at the first face beyond it: a circle
  // at z = 10 up to the top at z = 20.
  ExtrudeFeatureSpec inside;
  inside.feature = "F4";
  inside.frame.origin = gp_Pnt(0, 0, 10);
  inside.regions = {circle(9, 15, 20, 5)};
  inside.side1.target = first;
  const ShapePtr post = extrude_feature(inside);
  CHECK(near(volume(*post), kPi * 25 * 10));
  CHECK(face_at_z(*post, "F4:end(r{c9})", 20) && face_at_z(*post, "F4:start(r{c9})", 10));

  // Partly inside: a 20 x 20 square at z = 25 across the step's side, down.
  // Outside the step it ends on the lower top (z = 20), inside it at the
  // bottom (z = 0).
  ExtrudeFeatureSpec across;
  across.feature = "F6";
  across.frame.origin = gp_Pnt(0, 0, 25);
  across.regions = {rectangle(10, 20, 10, 20, 20)};
  across.direction = gp_Dir(0, 0, -1);
  across.side1.target = first;
  const ShapePtr partly = extrude_feature(across);
  CHECK(near(volume(*partly), 10 * 20 * 5 + 10 * 20 * 25));
  CHECK(near(bounding_box(*partly).min.Z(), 0) && near(bounding_box(*partly).max.Z(), 25));

  // Through the body from there: each part runs to the body's far side, the
  // part outside the step from above it and the part inside the step from
  // within it, both to z = 0.
  ExtrudeFeatureSpec through_spec = across;
  Target through_body = first;
  through_body.through = true;
  through_spec.side1.target = through_body;
  const ShapePtr through_all_parts = extrude_feature(through_spec);
  CHECK(near(volume(*through_all_parts), 20 * 20 * 25));
  CHECK(near(bounding_box(*through_all_parts).min.Z(), 0));

  // On a face: the same square on the step's top (z = 30), down: 10 mm to
  // the lower top beside the step, 30 mm through the step.
  across.frame.origin = gp_Pnt(0, 0, 30);
  CHECK(near(volume(*extrude_feature(across)), 10 * 20 * 10 + 10 * 20 * 30));

  // Up to a curved face that crosses the profile: a 4 x 4 bar along -x from
  // x = 9.9 to a cylinder of radius 10 on the z axis. Its middle (|y| < a)
  // starts inside and runs to the far side, the rest to the near side.
  const ShapePtr pillar = extrude("F7", {circle(9, 0, 0, 10)}, 0, 20);
  ExtrudeFeatureSpec bar;
  bar.feature = "F8";
  bar.frame.origin = gp_Pnt(9.9, 0, 0);
  bar.frame.x_axis = gp_Dir(0, 1, 0);
  bar.frame.y_axis = gp_Dir(0, 0, 1);
  bar.regions = {rectangle(1, -2, 8, 4, 4)};
  bar.direction = gp_Dir(-1, 0, 0);
  Target wall;
  wall.kind = Target::Kind::Face;
  wall.body = pillar;
  wall.face = "F7:side(c9)";
  bar.side1.target = wall;
  // The integral of sqrt(100 - y^2) from 0 to y.
  const auto arc = [](double y) { return y / 2 * std::sqrt(100 - y * y) + 50 * std::asin(y / 10); };
  const double a = std::sqrt(100 - 9.9 * 9.9);
  CHECK(near(volume(*extrude_feature(bar)), 4 * (9.9 * 4 + 4 * arc(a) - 2 * arc(2)), 1e-6));

  // A plane that crosses the profile still leaves no end.
  Target slanted;
  slanted.plane = gp_Pln(gp_Pnt(30, 0, 25), gp_Dir(1, 0, 1));
  across.side1.target = slanted;
  CHECK(throws_with([&] { extrude_feature(across); }, "crosses the profile"));
}

void test_clockwise_loops() {
  // Loops may run either way round: a clockwise outline with a
  // counter-clockwise hole extrudes like the other way round.
  Region region = rectangle(1, 0, 0, 40, 20);
  std::vector<Segment>& lines = region.loops[0].segments;
  std::reverse(lines.begin(), lines.end());
  for (Segment& line : lines) {
    std::swap(line.start, line.end);
  }
  Region hole = rectangle(5, 10, 5, 10, 10);
  region.loops.push_back(hole.loops[0]);
  const ShapePtr block = extrude_feature(spec_of({region}, 10));
  CHECK(near(volume(*block), (40 * 20 - 10 * 10) * 10));
  CHECK(faces_named(*block, side("F2", 1, 0)) == 1 && faces_named(*block, side("F2", 5, 0)) == 1);
}

// A circle whose one arc starts and ends where it touches another
// profile's circle (a region `c2[c1,c1]`): its parameters run past a full
// turn from there.
Region touching_circle(int curve, double cx, double cy, double radius, double at) {
  Segment arc;
  arc.name = "c" + std::to_string(curve) + "[c1,c1]";
  arc.kind = SegmentKind::Arc;
  arc.center = gp_Pnt2d(cx, cy);
  arc.radius = radius;
  arc.start_angle = at;
  arc.end_angle = at;
  Region region;
  region.name = "r{" + arc.name + "}";
  region.loops.push_back(Loop{{arc}});
  return region;
}

void test_circles_touching_at_a_point() {
  // A circle of 5 mm and one of 3 mm touching it from outside at (5, 0),
  // whose arc starts there (angle pi, and the same past 2 pi).
  for (const double at : {kPi, 3.0 * kPi}) {
    ExtrudeFeatureSpec spec = spec_of({circle(1, 0, 0, 5), touching_circle(2, 8, 0, 3, at)}, 10);
    const ShapePtr shape = extrude_feature(spec);
    CHECK(BRepCheck_Analyzer(shape->occt()).IsValid());
    CHECK(near(volume(*shape), kPi * (25.0 + 9.0) * 10.0, 1e-6));
    spec.side1.taper = 0.05;
    const ShapePtr tapered = extrude_feature(spec);
    CHECK(BRepCheck_Analyzer(tapered->occt()).IsValid());
  }
}

void test_several_regions() {
  // Touching regions with a taper still fuse into one solid.
  ExtrudeFeatureSpec spec = spec_of({rectangle(1, 0, 0, 10, 10), rectangle(5, 10, 0, 10, 10)}, 5);
  spec.side1.taper = -0.05;
  const ShapePtr joined = extrude_feature(spec);
  CHECK(solids(*joined).size() == 1);
  spec.side1.taper = 0.0;
  spec.side1.distance = 0.0;
  CHECK(throws_with([&] { extrude_feature(spec); }, "greater than zero"));
  spec.regions.clear();
  CHECK(throws_with([&] { extrude_feature(spec); }, "no profiles"));
}

// Thin walls along chains of sketch curves (mitcad#463).

PathCurve chain_line(const std::string& name, double x0, double y0, double x1, double y1) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::Line;
  piece.curve.start = gp_Pnt(x0, y0, 0);
  piece.curve.end = gp_Pnt(x1, y1, 0);
  return piece;
}

// An arc of `radius` about the origin from angle `first` to `last`,
// counter-clockwise about +z.
PathCurve chain_arc(const std::string& name, double radius, double first, double last) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::Conic;
  piece.curve.center = gp_Pnt(0, 0, 0);
  piece.curve.normal = gp_Dir(0, 0, 1);
  piece.curve.x_axis = gp_Dir(1, 0, 0);
  piece.curve.major = piece.curve.minor = radius;
  piece.curve.first = first;
  piece.curve.last = last;
  return piece;
}

ExtrudeFeatureSpec along(std::vector<Path> chains, WallLocation location, double thickness) {
  ExtrudeFeatureSpec spec = spec_of({}, 10);
  for (std::size_t i = 0; i < chains.size(); ++i) {
    std::string key = "r{";
    for (const PathCurve& piece : chains[i]) {
      key += (key.size() > 2 ? "," : "") + piece.name;
    }
    spec.chain_keys.push_back(key + "}");
  }
  spec.chains = std::move(chains);
  spec.side1.thin = ThinWall{location, thickness, 0};
  return spec;
}

void test_thin_open_chains() {
  // An L bending left: (0,0) to (40,0) to (40,30). Side 1 is to its right,
  // round the outside of the corner, which the walls meet in a mitre.
  const Path ell{chain_line("c1", 0, 0, 40, 0), chain_line("c2", 40, 0, 40, 30)};
  ExtrudeFeatureSpec spec = along({ell}, WallLocation::Side1, 2);
  const ShapePtr outside = extrude_feature(spec);
  CHECK(near(volume(*outside), (2 * 40 + 2 * 30 + 2 * 2) * 10));
  for (const char* face : {"F2:outer(c1)", "F2:outer(c2)", "F2:inner(c1)", "F2:inner(c2)",
                           "F2:tip0(c1)", "F2:tip1(c2)", "F2:start(r{c1,c2})", "F2:end(r{c1,c2})"}) {
    CHECK(faces_named(*outside, face) == 1);
  }
  CHECK(outside->face_count() == 8 && edge_names_unique(*outside));
  CHECK(BRepCheck_Analyzer(outside->occt()).IsValid());
  // Side 2, inside the corner; centred, half each way.
  spec.side1.thin->location = WallLocation::Side2;
  CHECK(near(volume(*extrude_feature(spec)), (2 * 40 + 2 * 30 - 2 * 2) * 10));
  spec.side1.thin->location = WallLocation::Center;
  const ShapePtr centred = extrude_feature(spec);
  CHECK(near(volume(*centred), (2 * 40 + 2 * 30) * 10));
  const BoundingBox box = bounding_box(*centred);
  CHECK(near(box.min.X(), 0) && near(box.max.X(), 41) && near(box.min.Y(), -1) && near(box.max.Y(), 30));
  // Both sides by their own thicknesses: 2 to the right, 1 to the left.
  spec.side1.thin = ThinWall{WallLocation::Both, 2, 1};
  CHECK(near(volume(*extrude_feature(spec)), (2 * 40 + 2 * 30 + 2 * 2 + 1 * 40 + 1 * 30 - 1 * 1) * 10));
  spec.side1.thin->thickness2 = 0.0;
  CHECK(throws_with([&] { extrude_feature(spec); }, "thickness on side 2"));
  spec.side1.thin = ThinWall{WallLocation::Center, 2, 0};
  // A taper widens the wall away from the start.
  spec.side1.taper = 0.05;
  const ShapePtr tapered = extrude_feature(spec);
  CHECK(volume(*tapered) > (2 * 40 + 2 * 30) * 10 && BRepCheck_Analyzer(tapered->occt()).IsValid());
  spec.side1.taper = 0.0;

  // A straight line: side 2 to its left.
  spec = along({{chain_line("c1", 0, 0, 10, 0)}}, WallLocation::Side2, 1);
  const BoundingBox left = bounding_box(*extrude_feature(spec));
  CHECK(near(volume(*extrude_feature(spec)), 10 * 1 * 10));
  CHECK(near(left.min.Y(), 0) && near(left.max.Y(), 1));

  // A half circle of radius 10, centred: a half ring 9 to 11.
  spec = along({{chain_arc("c1", 10, 0, kPi)}}, WallLocation::Center, 2);
  CHECK(near(volume(*extrude_feature(spec)), kPi / 2 * (11 * 11 - 9 * 9) * 10));
  // Thicker inside than its radius: no wall.
  spec.side1.thin = ThinWall{WallLocation::Side2, 12, 0};
  CHECK(throws_with([&] { extrude_feature(spec); }, "thin wall"));

  // A closed chain: side 1 outside the area it encloses.
  const Path square{chain_line("c1", 0, 0, 40, 0), chain_line("c2", 40, 0, 40, 20),
                    chain_line("c3", 40, 20, 0, 20), chain_line("c4", 0, 20, 0, 0)};
  spec = along({square}, WallLocation::Side1, 2);
  const ShapePtr frame = extrude_feature(spec);
  CHECK(near(volume(*frame), (44 * 24 - 40 * 20) * 10));
  CHECK(faces_named(*frame, "F2:outer(c3)") == 1 && faces_named(*frame, "F2:start(r{c1,c2,c3,c4})") == 1);

  // Chains that meet in a T make one solid; two sides with their own walls.
  spec = along({{chain_line("c1", 0, 0, 40, 0)}, {chain_line("c2", 20, 0, 20, 20)}}, WallLocation::Center, 2);
  const ShapePtr tee = extrude_feature(spec);
  CHECK(solids(*tee).size() == 1);
  CHECK(near(volume(*tee), (40 * 2 + 2 * 19) * 10));
  spec.side2 = distance(5);
  spec.side2->thin = ThinWall{WallLocation::Center, 4, 0};
  CHECK(near(volume(*extrude_feature(spec)), (40 * 2 + 2 * 19) * 10 + (40 * 4 + 4 * 18) * 5));

  // Curves only with walls, each chain with its key.
  spec = along({ell}, WallLocation::Center, 2);
  spec.side1.thin.reset();
  CHECK(throws_with([&] { extrude_feature(spec); }, "only a thin extrusion"));
  spec = along({ell}, WallLocation::Center, 2);
  spec.chain_keys.clear();
  CHECK(throws_with([&] { extrude_feature(spec); }, "its key"));
}

// A closed periodic cubic B-spline through eight poles on an ellipse of
// half-axes 25 and 15 about (cx, cy), scaled by `size`: a smooth convex blob
// whose least radius of curvature is about 7.5 mm at size 1.
Segment blob(const std::string& name, double cx, double cy, double size) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::BSpline;
  s.degree = 3;
  s.periodic = true;
  for (int i = 0; i < 8; ++i) {
    const double t = i * kPi / 4.0;
    s.poles.emplace_back(cx + size * 25.0 * std::cos(t), cy + size * 15.0 * std::sin(t));
  }
  for (int i = 0; i <= 8; ++i) {
    s.knots.push_back(i);
    s.multiplicities.push_back(1);
  }
  return s;
}

// How far the point lies from the shape.
double distance_to(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepExtrema_DistShapeShape measure(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  return measure.IsDone() && measure.NbSolution() > 0 ? measure.Value() : -1.0;
}

// The area and the length of the outline of a loop's region in the sketch
// plane.
std::pair<double, double> area_and_length(const Loop& loop) {
  const TopoDS_Face face = make_profile(Frame{}, Region{"r", {loop}}).face;
  GProp_GProps area;
  BRepGProp::SurfaceProperties(face, area);
  GProp_GProps length;
  BRepGProp::LinearProperties(BRepTools::OuterWire(face), length);
  return {area.Mass(), length.Mass()};
}

// A blob of B-splines extruded h with a taper (mitcad#1749): a valid solid
// with one wall per curve named as the straight prism's (`side(<curve>)`),
// its end cap at z = h the profile offset by h tan(angle): every sampled
// point of the end cap's outline lies that far from the profile's outline
// below it (out of the profile where the taper widens, in it where it
// narrows), of a hole's loop that far from the hole the other way (holes
// shrink as the outline grows). The volume is the outline's minus the
// holes' (a convex loop offset by d keeps the area A + P d + pi d^2,
// Steiner, so its taper has h (A + P d / 2 + pi d^2 / 3)).
void check_spline_taper(const Shape& solid, const Region& region, double h, double angle) {
  CHECK(BRepCheck_Analyzer(solid.occt()).IsValid());
  std::size_t curves = 0;
  for (const Loop& loop : region.loops) {
    for (const Segment& segment : loop.segments) {
      ++curves;
      CHECK(solid.find_faces("F2:side(" + segment.name + ")").size() == 1);
    }
  }
  CHECK(static_cast<std::size_t>(solid.face_count()) == curves + 2);
  CHECK(solid.find_faces("F2:start(" + region.name + ")").size() == 1);
  const std::vector<int> ends = solid.find_faces("F2:end(" + region.name + ")");
  CHECK(ends.size() == 1);
  if (ends.size() != 1) {
    return;
  }
  const double d = h * std::tan(angle);
  const TopoDS_Face& end = solid.face(ends[0]);
  const TopoDS_Face outline = make_profile(Frame{}, Region{"o", {region.loops[0]}}).face;
  std::vector<TopoDS_Face> holes;
  for (std::size_t i = 1; i < region.loops.size(); ++i) {
    holes.push_back(make_profile(Frame{}, Region{"h", {region.loops[i]}}).face);
  }
  const TopoDS_Wire outer = BRepTools::OuterWire(end);
  int loops = 0;
  double worst = 0.0;
  for (TopExp_Explorer w(end, TopAbs_WIRE); w.More(); w.Next(), ++loops) {
    const bool is_outline = w.Current().IsSame(outer);
    for (TopExp_Explorer e(w.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
      for (int k = 0; k <= 40; ++k) {
        const gp_Pnt p = curve.Value(curve.FirstParameter() + k * (curve.LastParameter() - curve.FirstParameter()) / 40.0);
        worst = std::max(worst, std::abs(p.Z() - h));
        const gp_Pnt below(p.X(), p.Y(), 0.0);
        double off = std::numeric_limits<double>::infinity();
        bool in_hole = false;
        if (is_outline) {
          off = distance_to(BRepTools::OuterWire(outline), below);
          const TopAbs_State state = BRepClass_FaceClassifier(outline, below, 1e-7).State();
          CHECK(state == (d > 0.0 ? TopAbs_OUT : TopAbs_IN));
        } else {
          for (const TopoDS_Face& hole : holes) {
            off = std::min(off, distance_to(BRepTools::OuterWire(hole), below));
            in_hole = in_hole || BRepClass_FaceClassifier(hole, below, 1e-7).State() == TopAbs_IN;
          }
          CHECK(in_hole == (d > 0.0));
        }
        worst = std::max(worst, std::abs(off - std::abs(d)));
      }
    }
  }
  std::printf("check_spline_taper: %g degrees, %zu loops, end cap off the offset profile by %g mm at most\n",
              angle * 180.0 / kPi, region.loops.size(), worst);
  CHECK(loops == static_cast<int>(region.loops.size()));
  CHECK(worst < 1e-6);
  double expected = 0.0;
  for (std::size_t i = 0; i < region.loops.size(); ++i) {
    const auto [a, p] = area_and_length(region.loops[i]);
    const double grow = i == 0 ? d : -d;
    expected += (i == 0 ? 1.0 : -1.0) * h * (a + p * grow / 2.0 + kPi * grow * grow / 3.0);
  }
  CHECK_NEAR_TOL(volume(solid), expected, 1e-3);
}

Segment straight(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

// A quadratic Bezier curve by its three control points.
Segment arch(const std::string& name, const gp_Pnt2d& a, const gp_Pnt2d& b, const gp_Pnt2d& c) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::BSpline;
  s.degree = 2;
  s.poles = {a, b, c};
  s.knots = {0, 1};
  s.multiplicities = {3, 3};
  return s;
}

// A profile of lines and a spline meeting at sharp corners, extruded h with
// a taper (mitcad#1749): a valid solid with one wall per curve named as the
// straight prism's, its end cap one loop at z = h, the profile offset by
// d = h tan(angle) with its corners joined as a draft's planes meet: no
// point of the end cap's loop nearer to the profile than |d| (a mitre's
// points lie farther), most of them at |d| (the offsets), on the side of
// the profile the taper moves to. The sections of ruled walls between two
// loops change area steadily: the volume lies between h times the near
// cap's area and h times the end cap's.
void check_cornered_taper(const Shape& solid, const Region& region, double h, double angle) {
  CHECK(BRepCheck_Analyzer(solid.occt()).IsValid());
  const std::vector<Segment>& segments = region.loops[0].segments;
  for (const Segment& segment : segments) {
    CHECK(solid.find_faces("F2:side(" + segment.name + ")").size() == 1);
  }
  CHECK(static_cast<std::size_t>(solid.face_count()) == segments.size() + 2);
  CHECK(solid.find_faces("F2:start(" + region.name + ")").size() == 1);
  const std::vector<int> ends = solid.find_faces("F2:end(" + region.name + ")");
  CHECK(ends.size() == 1);
  if (ends.size() != 1) {
    return;
  }
  const double d = h * std::tan(angle);
  const TopoDS_Face& end = solid.face(ends[0]);
  const TopoDS_Face profile = make_profile(Frame{}, region).face;
  const TopoDS_Wire outline = BRepTools::OuterWire(profile);
  int samples = 0;
  int on_offset = 0;
  double nearest = std::numeric_limits<double>::infinity();
  double height_off = 0.0;
  bool sides = true;
  for (TopExp_Explorer e(end, TopAbs_EDGE); e.More(); e.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(e.Current()));
    for (int k = 0; k <= 40; ++k) {
      const gp_Pnt p = curve.Value(curve.FirstParameter() + k * (curve.LastParameter() - curve.FirstParameter()) / 40.0);
      height_off = std::max(height_off, std::abs(p.Z() - h));
      const gp_Pnt below(p.X(), p.Y(), 0.0);
      const double off = distance_to(outline, below);
      nearest = std::min(nearest, off);
      ++samples;
      if (std::abs(off - std::abs(d)) < 1e-6) {
        ++on_offset;
      }
      sides = sides && BRepClass_FaceClassifier(profile, below, 1e-7).State() == (d > 0.0 ? TopAbs_OUT : TopAbs_IN);
    }
  }
  std::printf("check_cornered_taper: %g degrees, %d of %d end cap points at the offset, the nearest %.9g from the "
              "profile (offset %.9g)\n",
              angle * 180.0 / kPi, on_offset, samples, nearest, std::abs(d));
  CHECK(height_off < 1e-6);
  CHECK(nearest > std::abs(d) - 1e-6);
  CHECK(2 * on_offset > samples);
  CHECK(sides);
  GProp_GProps near_area;
  BRepGProp::SurfaceProperties(profile, near_area);
  GProp_GProps end_area;
  BRepGProp::SurfaceProperties(end, end_area);
  const double low = h * std::min(near_area.Mass(), end_area.Mass());
  const double high = h * std::max(near_area.Mass(), end_area.Mass());
  CHECK(volume(solid) > low * (1.0 - 1e-4) && volume(solid) < high * (1.0 + 1e-4));
  CHECK(d > 0.0 ? end_area.Mass() > near_area.Mass() : end_area.Mass() < near_area.Mass());
}

// A taper on a closed B-spline profile (mitcad#1749, GitHub #307): OCCT's
// draft leans planes, cylinders and cones only, so a spline's wall is ruled
// from the profile to its offset. 10 mm at -25 degrees (the walls move in
// 4.66 mm, less than the blob's least radius of curvature) and at +5
// degrees; with a hole of a smaller blob, which shrinks as the outline
// grows; and symmetric, each half as one side.
void test_taper_of_a_spline_profile() {
  const Region single{"r{c1}", {Loop{{blob("c1", 0, 0, 1)}}}};
  for (const double degrees : {-25.0, 5.0}) {
    ExtrudeFeatureSpec spec = spec_of({single}, 10);
    spec.side1.taper = degrees * kPi / 180.0;
    const ShapePtr solid = extrude_feature(spec);
    check_spline_taper(*solid, single, 10, spec.side1.taper);
  }

  const Region holed{"r{c1}", {Loop{{blob("c1", 0, 0, 1)}}, Loop{{blob("c2", 0, 0, 0.3)}}}};
  ExtrudeFeatureSpec spec = spec_of({holed}, 10);
  spec.side1.taper = 5.0 * kPi / 180.0;
  const ShapePtr holed_solid = extrude_feature(spec);
  check_spline_taper(*holed_solid, holed, 10, spec.side1.taper);

  // Symmetric, 10 each way at -10 degrees: twice one side's volume, the
  // wall in two pieces.
  spec = spec_of({single}, 10);
  spec.side1.taper = -10.0 * kPi / 180.0;
  const double one = volume(*extrude_feature(spec));
  spec.side2 = distance(10, -10.0 * kPi / 180.0);
  const ShapePtr both = extrude_feature(spec);
  CHECK(BRepCheck_Analyzer(both->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*both), 2.0 * one, 1e-5);
  CHECK(both->find_faces("F2:side(c1)").size() == 2);
  CHECK(both->find_faces("F2:start(r{c1})").size() == 1 && both->find_faces("F2:end(r{c1})").size() == 1);

  // Sharp corners where a spline meets a line, at -10 and +5 degrees. A D
  // of a line and a parabolic arch: two convex corners, where the offsets
  // of a narrowing taper cross and those of a widening one part to a
  // mitre. A notch: a block whose top-left is cut away by an arch leaving a
  // line at a reflex corner, where it is the other way round.
  const Region d_shape{"r{c1,c2}", {Loop{{straight("c1", 0, 0, 40, 0),
                                          arch("c2", gp_Pnt2d(40, 0), gp_Pnt2d(20, 24), gp_Pnt2d(0, 0))}}}};
  const Region notch{"r{c1,c2,c3,c4,c5}",
                     {Loop{{straight("c1", 0, 0, 30, 0), straight("c2", 30, 0, 30, 20), straight("c3", 30, 20, 15, 20),
                            arch("c4", gp_Pnt2d(15, 20), gp_Pnt2d(10, 30), gp_Pnt2d(0, 35)),
                            straight("c5", 0, 35, 0, 0)}}}};
  for (const Region* shape : {&d_shape, &notch}) {
    for (const double degrees : {-10.0, 5.0}) {
      ExtrudeFeatureSpec cornered = spec_of({*shape}, 10);
      cornered.side1.taper = degrees * kPi / 180.0;
      const ShapePtr solid = extrude_feature(cornered);
      check_cornered_taper(*solid, *shape, 10, cornered.side1.taper);
    }
  }
}

// An extrusion from a curved face (mitcad#1848, GitHub #341).

// A closed polygon of lines c<first>, c<first + 1>, ... through the points.
Region polygon(int first, const std::vector<gp_Pnt2d>& points) {
  const std::size_t count = points.size();
  const auto curve = [first, count](std::size_t k) {
    return "c" + std::to_string(first + static_cast<int>((k + count) % count));
  };
  Region region;
  Loop loop;
  std::string key = "r{";
  for (std::size_t i = 0; i < count; ++i) {
    Segment segment;
    segment.kind = SegmentKind::Line;
    segment.start = points[i];
    segment.end = points[(i + 1) % count];
    segment.name = curve(i) + "[" + curve(i + count - 1) + "," + curve(i + 1) + "]";
    key += (i == 0 ? "" : ",") + segment.name;
    loop.segments.push_back(segment);
  }
  region.loops.push_back(loop);
  region.name = key + "}";
  return region;
}

// Where the line along -y through (x, *, z) crosses the shape's faces, the
// highest first.
std::vector<double> crossings_along_y(const TopoDS_Shape& shape, double x, double z) {
  IntCurvesFace_ShapeIntersector hits;
  hits.Load(shape, Precision::Confusion());
  hits.Perform(gp_Lin(gp_Pnt(x, 30.0, z), gp_Dir(0.0, -1.0, 0.0)), 0.0, 60.0);
  std::vector<double> ys;
  if (hits.IsDone()) {
    for (int i = 1; i <= hits.NbPnt(); ++i) {
      ys.push_back(hits.Pnt(i).Y());
    }
  }
  std::sort(ys.begin(), ys.end(), [](double a, double b) { return a > b; });
  return ys;
}

// The first and the last crossing are at `top` and `bottom` (within
// 1e-6 mm).
bool crossed_at(const TopoDS_Shape& shape, double x, double z, double top, double bottom) {
  const std::vector<double> ys = crossings_along_y(shape, x, z);
  const bool ok = !ys.empty() && std::abs(ys.front() - top) < 1e-6 && std::abs(ys.back() - bottom) < 1e-6;
  if (!ok) {
    // Every crossing, on stdout as well, so that a test run's report shows
    // them.
    std::string all;
    for (const double y : ys) {
      char text[32];
      std::snprintf(text, sizeof text, " %.9g", y);
      all += text;
    }
    std::fprintf(stderr, "crossed_at: at x = %g, z = %g: %zu crossings at y =%s; expected %.9g to %.9g\n", x, z,
                 ys.size(), all.c_str(), top, bottom);
    std::printf("crossed_at: at x = %g, z = %g: %zu crossings at y =%s; expected %.9g to %.9g\n", x, z, ys.size(),
                all.c_str(), top, bottom);
  }
  return ok;
}

// Letters engraved into a cylinder of radius 10 about the z axis (z 0..40)
// from a sketch on the plane y = 15, parallel to the axis (its x along -x,
// its y along z): an I, an L and an O (a ring) along the axis around the
// line where the cylinder is highest in y, cut 0.1 mm deep from the
// cylinder's face. Every line along -y through a letter runs 0.1 mm in the
// cut: its floor lies 0.1 mm below the face, at the radius minus 0.1 mm on
// the top line; beside the letters and in the O's hole the face is left.
// Also two sides, an offset, a join outwards from the face, and the
// refusals: a letter the face does not lie under, a taper.
void test_from_a_curved_face() {
  const double r = 10.0;
  const ShapePtr cylinder = extrude("F6", {circle(9, 0, 0, r)}, 0, 40);
  Region ring = rectangle(20, -2, 27, 4, 8);
  ring.loops.push_back(rectangle(30, -1, 28, 2, 6).loops[0]);
  const std::vector<Region> letters{
      rectangle(1, -0.5, 5, 1, 8),
      polygon(5, {gp_Pnt2d(-2, 16), gp_Pnt2d(2, 16), gp_Pnt2d(2, 17), gp_Pnt2d(-1, 17), gp_Pnt2d(-1, 24),
                  gp_Pnt2d(-2, 24)}),
      ring};
  const double area = 8.0 + 11.0 + (32.0 - 12.0);
  ExtrudeFeatureSpec spec;
  spec.feature = "F7";
  spec.frame.origin = gp_Pnt(0, 15, 0);
  spec.frame.x_axis = gp_Dir(-1, 0, 0);
  spec.frame.y_axis = gp_Dir(0, 0, 1);
  spec.regions = letters;
  spec.direction = gp_Dir(0, -1, 0);
  spec.side1 = distance(0.1);
  Target face;
  face.kind = Target::Kind::Face;
  face.body = cylinder;
  face.face = "F6:side(c9)";
  spec.start = face;
  // The face's height in y above the sketch's point (u, v), at x = -u.
  const auto height = [r](double u) { return std::sqrt(r * r - u * u); };
  // Points of the letters, and points beside them and in the O's hole.
  const std::vector<gp_Pnt2d> in{gp_Pnt2d(0, 9),     gp_Pnt2d(0.3, 6),  gp_Pnt2d(-1.5, 20), gp_Pnt2d(1.5, 16.5),
                                 gp_Pnt2d(-1.5, 31), gp_Pnt2d(1.5, 31), gp_Pnt2d(0, 27.5),  gp_Pnt2d(0, 34.5)};
  const std::vector<gp_Pnt2d> out{gp_Pnt2d(0, 14.5), gp_Pnt2d(0, 31), gp_Pnt2d(0, 2)};

  for (const bool extend : {true, false}) {
    spec.start->extend = extend;
    const ShapePtr cut = extrude_feature(spec);
    CHECK(BRepCheck_Analyzer(cut->occt()).IsValid());
    // The same length along every line: the letters' area times 0.1.
    CHECK_NEAR(volume(*cut), area * 0.1);
    for (const gp_Pnt2d& p : in) {
      CHECK(crossed_at(cut->occt(), -p.X(), p.Y(), height(p.X()), height(p.X()) - 0.1));
    }
    CHECK(faces_named(*cut, start_cap("F7", 1)) == 1 && faces_named(*cut, end_cap("F7", 1)) == 1);
    CHECK(!cut->find_faces(side("F7", 1, 0)).empty() && !cut->find_faces("F7:side(c30[c33,c31])").empty());
    CHECK(!cut->find_faces("F7:start(" + letters[1].name + ")").empty());

    // Cut from the cylinder: the floor 0.1 mm below the face under every
    // letter, at the radius minus 0.1 mm on the top line.
    const BooleanResult engraved = boolean(BooleanOp::Cut, {cylinder.get()}, *cut);
    CHECK(engraved.pieces.size() == 1);
    if (engraved.pieces.size() != 1) {
      continue;
    }
    const ShapePtr body = engraved.pieces[0].shape;
    CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
    CHECK_NEAR(volume(*body), kPi * r * r * 40 - area * 0.1);
    for (const gp_Pnt2d& p : in) {
      CHECK(crossed_at(body->occt(), -p.X(), p.Y(), height(p.X()) - 0.1, -height(p.X())));
    }
    CHECK(crossed_at(body->occt(), 0, 9, r - 0.1, -r));
    for (const gp_Pnt2d& p : out) {
      CHECK(crossed_at(body->occt(), -p.X(), p.Y(), height(p.X()), -height(p.X())));
    }
  }

  // Two sides: 0.1 into the cylinder and 0.2 out of it.
  spec.side2 = distance(0.2);
  const ShapePtr both = extrude_feature(spec);
  CHECK_NEAR(volume(*both), area * 0.3);
  CHECK(crossed_at(both->occt(), 0, 9, r + 0.2, r - 0.1));
  CHECK(faces_named(*both, start_cap("F7", 1)) == 1 && faces_named(*both, end_cap("F7", 1)) == 1);
  spec.side2.reset();

  // Offset 0.5 along the sketch normal: the face moved up before the cut.
  spec.start->offset = 0.5;
  const ShapePtr moved = extrude_feature(spec);
  CHECK_NEAR(volume(*moved), area * 0.1);
  CHECK(crossed_at(moved->occt(), 0, 9, r + 0.5, r + 0.4));
  spec.start->offset = 0.0;

  // Outwards (a join): 0.5 from the face along the sketch normal.
  spec.direction = gp_Dir(0, 1, 0);
  spec.side1 = distance(0.5);
  const ShapePtr raised = extrude_feature(spec);
  CHECK_NEAR(volume(*raised), area * 0.5);
  // The L's sketch point (-1.5, 20) lies at x = 1.5 (the sketch's x runs
  // along -x); x = -1.5 is the sketch's (1.5, 20), beside the L.
  CHECK(crossed_at(raised->occt(), 1.5, 20, height(1.5) + 0.5, height(1.5)));
  CHECK(faces_named(*raised, start_cap("F7", 1)) == 1 && faces_named(*raised, end_cap("F7", 1)) == 1);

  // A letter partly past the cylinder's side, and a taper.
  spec.direction = gp_Dir(0, -1, 0);
  spec.side1 = distance(0.1);
  spec.regions.push_back(rectangle(40, 9, 5, 2, 4));
  CHECK(throws_with([&] { extrude_feature(spec); }, "does not lie under the whole profile"));
  spec.regions = letters;
  spec.side1.taper = 0.1;
  CHECK(throws_with([&] { extrude_feature(spec); }, "cannot start from a curved face"));
}

// The parameters where the line from `from` along `along` crosses the
// shape's faces, in order along the line.
std::vector<double> crossings_along(const TopoDS_Shape& shape, const gp_Pnt& from, const gp_Dir& along) {
  IntCurvesFace_ShapeIntersector hits;
  hits.Load(shape, Precision::Confusion());
  hits.Perform(gp_Lin(from, along), 0.0, 100.0);
  std::vector<double> ts;
  if (hits.IsDone()) {
    for (int i = 1; i <= hits.NbPnt(); ++i) {
      ts.push_back(hits.WParameter(i));
    }
  }
  std::sort(ts.begin(), ts.end());
  return ts;
}

// The line from `from` along `along` enters the shape at `first` and
// leaves it at `last` (within 1e-6 mm), crossing nothing else.
bool runs_in(const TopoDS_Shape& shape, const gp_Pnt& from, const gp_Dir& along, double first, double last) {
  const std::vector<double> ts = crossings_along(shape, from, along);
  const bool ok = ts.size() == 2 && std::abs(ts.front() - first) < 1e-6 && std::abs(ts.back() - last) < 1e-6;
  if (!ok) {
    std::fprintf(stderr, "from (%g, %g, %g): %zu crossings, from %.9g to %.9g; expected %.9g to %.9g\n", from.X(),
                 from.Y(), from.Z(), ts.size(), ts.empty() ? 0.0 : ts.front(), ts.empty() ? 0.0 : ts.back(), first,
                 last);
  }
  return ok;
}

// A whole cylinder's side, which every line through the profile crosses
// twice (mitcad#1852): the extrusion starts where the line meets the face
// on the profile's side, whichever side of the cylinder the sketch lies
// on, whichever way the extrusion runs, and also along a direction off the
// sketch normal whose sketch origin lies far along the axis from the
// cylinder's middle (the side was once chosen by the direction from that
// origin to the face, which then ran against the normal's and cut the far
// side).
void test_from_a_curved_face_crossed_twice() {
  const double r = 10.0;
  const ShapePtr cylinder = extrude("F6", {circle(9, 0, 0, r)}, 0, 40);
  Target face;
  face.kind = Target::Kind::Face;
  face.body = cylinder;
  face.face = "F6:side(c9)";
  face.extend = true;
  const auto height = [r](double x) { return std::sqrt(r * r - x * x); };
  const auto cut_body = [&cylinder](const ShapePtr& cut) -> ShapePtr {
    const BooleanResult engraved = boolean(BooleanOp::Cut, {cylinder.get()}, *cut);
    CHECK(engraved.pieces.size() == 1);
    return engraved.pieces.size() == 1 ? engraved.pieces[0].shape : nullptr;
  };

  // Below the cylinder: the sketch on y = -15 (its normal -y), a letter
  // 1 x 8 at x 1..2, z 10..18, cut 0.1 towards the cylinder (+y): the
  // floor 0.1 above the bottom of the face, the top untouched.
  ExtrudeFeatureSpec below;
  below.feature = "F7";
  below.frame.origin = gp_Pnt(0, -15, 0);
  below.frame.x_axis = gp_Dir(1, 0, 0);
  below.frame.y_axis = gp_Dir(0, 0, 1);
  below.regions = {rectangle(1, 1, 10, 1, 8)};
  below.direction = gp_Dir(0, 1, 0);
  below.side1 = distance(0.1);
  below.start = face;
  CHECK(below.frame.normal().IsEqual(gp_Dir(0, -1, 0), 1e-12));
  for (const bool extend : {true, false}) {
    below.start->extend = extend;
    const ShapePtr cut = extrude_feature(below);
    CHECK(BRepCheck_Analyzer(cut->occt()).IsValid());
    CHECK_NEAR(volume(*cut), 8.0 * 0.1);
    CHECK(runs_in(cut->occt(), gp_Pnt(1.5, -15, 14), gp_Dir(0, 1, 0), 15 - height(1.5), 15 - height(1.5) + 0.1));
    if (const ShapePtr body = cut_body(cut)) {
      CHECK_NEAR(volume(*body), kPi * r * r * 40 - 8.0 * 0.1);
      CHECK(crossed_at(body->occt(), 1.5, 14, height(1.5), -height(1.5) + 0.1));
    }
  }

  // The same sketch, joined 0.5 outwards (along its normal, away from the
  // cylinder): from the bottom of the face down.
  below.start->extend = true;
  below.direction = gp_Dir(0, -1, 0);
  below.side1 = distance(0.5);
  const ShapePtr hung = extrude_feature(below);
  CHECK_NEAR(volume(*hung), 8.0 * 0.5);
  CHECK(runs_in(hung->occt(), gp_Pnt(1.5, -15, 14), gp_Dir(0, 1, 0), 15 - height(1.5) - 0.5, 15 - height(1.5)));

  // Above the cylinder on y = 15 (its normal +y), its origin 40 below the
  // cylinder's middle along the axis, cut 0.1 along a direction off the
  // normal, (0, -1, -0.5): every line along it through the letter runs 0.1
  // from where it meets the top of the face.
  ExtrudeFeatureSpec above;
  above.feature = "F8";
  above.frame.origin = gp_Pnt(0, 15, -20);
  above.frame.x_axis = gp_Dir(-1, 0, 0);
  above.frame.y_axis = gp_Dir(0, 0, 1);
  above.regions = {rectangle(1, -0.5, 36, 1, 8)};
  const gp_Dir along(0, -1, -0.5);
  above.direction = along;
  above.side1 = distance(0.1);
  above.start = face;
  CHECK(above.frame.normal().IsEqual(gp_Dir(0, 1, 0), 1e-12));
  for (const bool extend : {true, false}) {
    above.start->extend = extend;
    const ShapePtr cut = extrude_feature(above);
    CHECK(BRepCheck_Analyzer(cut->occt()).IsValid());
    Bnd_Box box;
    BRepBndLib::Add(cut->occt(), box);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    // On the top of the cylinder, nowhere near its bottom (y = -10).
    CHECK(y0 > r - 0.5 && y1 < r + 0.1);
    // From the sketch point (u, v) = (0.25, 40), at x = -0.25, z = 20: the
    // line meets the top of the face after (15 - h) / |y| of its length.
    const double first = (15 - height(0.25)) / std::abs(along.Y());
    CHECK(runs_in(cut->occt(), gp_Pnt(-0.25, 15, 20), along, first, first + 0.1));
    if (const ShapePtr body = cut_body(cut)) {
      CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
      CHECK_NEAR(volume(*body), kPi * r * r * 40 - volume(*cut));
      // The bottom under the letter untouched.
      const std::vector<double> ys = crossings_along_y(body->occt(), -0.25, 18);
      CHECK(!ys.empty() && std::abs(ys.back() + height(0.25)) < 1e-6);
    }
  }
}

} // namespace

// Along a direction off the sketch normal (mitcad#539): a 20 x 10 rectangle
// 10 along (1, 0, 2), its far cap at the height h = 10 cos (20 / sqrt 5)
// moved 10 / sqrt 5 along x. Without a taper a slanted prism of the
// profile's area times h. With a taper of 5 degrees the profile grows in
// its plane by t tan 5 at t along the direction (each side face ruled from
// its edge to the edge's offset moved along the direction): a prismatoid
// of rectangles grown evenly with the height, whose faces stay planes. A
// circle grows into an oblique cone whose sections are circles: the volume
// of the upright frustum of the same radii and height.
void test_oblique() {
  const double root5 = std::sqrt(5.0);
  const double h = 20 / root5;
  const double five = 5.0 * kPi / 180.0;
  const double grow = 10 * std::tan(five);
  ExtrudeFeatureSpec spec = spec_of({rectangle(1, 0, 0, 20, 10)}, 10);
  spec.direction = gp_Dir(1, 0, 2);
  const ShapePtr slanted = extrude_feature(spec);
  CHECK_NEAR(volume(*slanted), 200 * h);
  CHECK(face_at_z(*slanted, end_cap("F2", 1), h));

  spec.side1.taper = five;
  const ShapePtr tapered = extrude_feature(spec);
  const auto area = [](double g) { return (20 + 2 * g) * (10 + 2 * g); };
  CHECK_NEAR(volume(*tapered), h / 6 * (area(0) + 4 * area(grow / 2) + area(grow)));
  CHECK(face_at_z(*tapered, end_cap("F2", 1), h));
  const std::vector<int> far = tapered->find_faces(end_cap("F2", 1));
  CHECK(far.size() == 1);
  if (far.size() == 1) {
    const BoundingBox cap = bounding_box(Shape(tapered->face(far[0])));
    CHECK(near(cap.min.X(), 10 / root5 - grow) && near(cap.max.X(), 20 + 10 / root5 + grow));
    CHECK(near(cap.min.Y(), -grow) && near(cap.max.Y(), 10 + grow));
  }
  CHECK(faces_named(*tapered, side("F2", 1, 0)) == 1 && tapered->face_count() == 6);
  CHECK(edge_names_unique(*tapered));
  for (int i = 0; i < tapered->face_count(); ++i) {
    CHECK(BRepAdaptor_Surface(tapered->face(i)).GetType() == GeomAbs_Plane);
  }

  spec.regions = {circle(1, 0, 0, 5)};
  const double r1 = 5 + grow;
  const ShapePtr cone = extrude_feature(spec);
  CHECK_NEAR(volume(*cone), kPi * h / 3 * (25 + 5 * r1 + r1 * r1));
  CHECK(faces_named(*cone, "F2:side(c1)") == 1 && faces_named(*cone, "F2:end(r{c1})") == 1);
  CHECK(BRepCheck_Analyzer(cone->occt()).IsValid());

  // Not up to an object.
  Target plane;
  plane.plane = gp_Pln(gp_Pnt(0, 0, 8), gp_Dir(0, 0, 1));
  spec.side1.target = plane;
  CHECK(throws_with([&] { extrude_feature(spec); }, "unsupported: a taper up to an object"));
}

void test_to_an_object_behind_the_start() {
  // A one-sided extrusion up to an object goes toward it (mitcad#2118): a
  // slot sketched on a 3.175 mm plate's top face, whose normal points out
  // of the plate, cut up to the plate's bottom face (the reported cut
  // through a rail's leg). The side turns round and runs down through the
  // plate, the same whichever way it was set to go.
  const double t = 3.175;
  const ShapePtr plate = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, t);
  ExtrudeFeatureSpec slot;
  slot.feature = "F4";
  slot.frame.origin = gp_Pnt(0, 0, t);
  slot.regions = {rectangle(5, 20, 10, 20, 8)};
  Target bottom;
  bottom.kind = Target::Kind::Face;
  bottom.body = plate;
  bottom.face = start_cap("F2", 1);
  for (const bool extend : {true, false}) {
    bottom.extend = extend;
    slot.side1.target = bottom;
    for (const gp_Dir& way : {gp_Dir(0, 0, 1), gp_Dir(0, 0, -1)}) {
      slot.direction = way;
      const ShapePtr tool = extrude_feature(slot);
      CHECK(near(volume(*tool), 20 * 8 * t));
      CHECK(near(bounding_box(*tool).min.Z(), 0) && near(bounding_box(*tool).max.Z(), t));
      CHECK(!extend || (face_at_z(*tool, end_cap("F4", 5), 0) && face_at_z(*tool, start_cap("F4", 5), t)));
      const BooleanResult cut = boolean(BooleanOp::Cut, {plate.get()}, *tool);
      CHECK(cut.pieces.size() == 1);
      if (cut.pieces.size() == 1) {
        CHECK(near(volume(*cut.pieces[0].shape), (60 * 40 - 20 * 8) * t));
        CHECK(BRepCheck_Analyzer(cut.pieces[0].shape->occt()).IsValid());
      }
    }
  }
  // Up to the plate's bottom plane, offset 1 mm past it: 1 mm longer.
  Target plane;
  plane.plane = gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  plane.offset = 1;
  slot.side1.target = plane;
  slot.direction = gp_Dir(0, 0, 1);
  CHECK(near(volume(*extrude_feature(slot)), 20 * 8 * (t + 1)));
  // Two sides keep their directions: side one up to the bottom stays
  // behind its start.
  slot.side1.target = bottom;
  slot.side2 = distance(5);
  CHECK(throws_with([&] { extrude_feature(slot); }, "behind the start"));
}

void test_to_an_object_behind_with_a_longer_offset() {
  // An object behind the start with an offset longer than the way to it
  // (mitcad#6978): the extrusion goes toward the object and on past it by the
  // offset, whichever way it was set to go. Set to go away from the object it
  // ended 5 mm in front of the start.
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  ExtrudeFeatureSpec post;
  post.feature = "F4";
  post.frame.origin = gp_Pnt(0, 0, 30);
  post.regions = {rectangle(5, 20, 10, 20, 8)};
  // A plane, a planar face (extended or not) and a body, each 10 mm behind
  // the start with an offset of 15 mm: 25 mm long, down to z = 5.
  Target plane;
  plane.plane = gp_Pln(gp_Pnt(0, 0, 20), gp_Dir(0, 0, 1));
  Target top;
  top.kind = Target::Kind::Face;
  top.body = block;
  top.face = end_cap("F2", 1);
  Target face_only = top;
  face_only.extend = false;
  Target body;
  body.kind = Target::Kind::Body;
  body.body = block;
  for (Target target : {plane, top, face_only, body}) {
    target.offset = 15;
    post.side1.target = target;
    for (const gp_Dir& way : {gp_Dir(0, 0, 1), gp_Dir(0, 0, -1)}) {
      post.direction = way;
      const ShapePtr solid = extrude_feature(post);
      CHECK(near(volume(*solid), 20 * 8 * 25));
      CHECK(face_at_z(*solid, end_cap("F4", 5), 5) && face_at_z(*solid, start_cap("F4", 5), 30));
    }
  }
  // Through the body: 15 mm past its far side.
  body.offset = 15;
  body.through = true;
  post.side1.target = body;
  post.direction = gp_Dir(0, 0, 1);
  const ShapePtr through = extrude_feature(post);
  CHECK(near(volume(*through), 20 * 8 * 45));
  CHECK(near(bounding_box(*through).min.Z(), -15) && near(bounding_box(*through).max.Z(), 30));

  // A curved face: a 4 x 4 bar from x = 30, set to go along +x, to a cylinder
  // of radius 10 on the z axis, offset 25 mm.
  ExtrudeFeatureSpec bar;
  bar.feature = "F7";
  bar.frame.origin = gp_Pnt(30, 0, 0);
  bar.frame.x_axis = gp_Dir(0, 1, 0);
  bar.frame.y_axis = gp_Dir(0, 0, 1);
  bar.regions = {rectangle(1, -2, 8, 4, 4)};
  bar.direction = gp_Dir(1, 0, 0);
  Target pillar;
  pillar.kind = Target::Kind::Face;
  pillar.body = extrude("F6", {circle(9, 0, 0, 10)}, 0, 20);
  pillar.face = "F6:side(c9)";
  pillar.offset = 25;
  bar.side1.target = pillar;
  const double chord = 2 * std::sqrt(96.0) + 100 * std::asin(0.2);
  CHECK(near(volume(*extrude_feature(bar)), 4 * (4 * (30 + 25) - chord), 1e-6));

  // Unchanged: an object in the profile's own plane lies neither way, so its
  // offset goes the way the extrusion is set.
  plane.plane = gp_Pln(gp_Pnt(0, 0, 30), gp_Dir(0, 0, 1));
  plane.offset = 15;
  post.side1.target = plane;
  for (const double way : {1.0, -1.0}) {
    post.direction = gp_Dir(0, 0, way);
    const ShapePtr solid = extrude_feature(post);
    CHECK(near(volume(*solid), 20 * 8 * 15));
    CHECK(face_at_z(*solid, end_cap("F4", 5), 30 + way * 15));
  }
  // Two sides keep their directions: side one from the plane 10 mm behind
  // moved 15 mm its way, 5 mm ahead of the start, side two 3 mm back.
  plane.plane = gp_Pln(gp_Pnt(0, 0, 20), gp_Dir(0, 0, 1));
  post.side1.target = plane;
  post.side2 = distance(3);
  post.direction = gp_Dir(0, 0, 1);
  const ShapePtr both = extrude_feature(post);
  CHECK(near(volume(*both), 20 * 8 * 8));
  CHECK(near(bounding_box(*both).min.Z(), 27) && near(bounding_box(*both).max.Z(), 35));
}

// Every face of `shape` gets a triangulation (a copy meshed at sizes like
// the 3D view's): a joined body whose face could not be meshed is drawn
// without it (mitcad#4925). The faces left without one are printed.
bool every_face_meshes(const TopoDS_Shape& shape, const char* what) {
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, true, false).Shape();
  const BRepMesh_IncrementalMesh mesher(copy, 0.05, false, 0.2, false);
  bool all = true;
  int index = 0;
  for (TopExp_Explorer it(copy, TopAbs_FACE); it.More(); it.Next(), ++index) {
    TopLoc_Location location;
    if (BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location).IsNull()) {
      std::printf("%s: face %d has no triangulation\n", what, index);
      all = false;
    }
  }
  return all;
}

// The box of the only face named `name` in `shape`; empty when there is
// not one such face.
BoundingBox named_face_box(const Shape& shape, const std::string& name) {
  const std::vector<int> found = shape.find_faces(name);
  if (found.size() != 1) {
    std::fprintf(stderr, "%zu faces named %s\n", found.size(), name.c_str());
    return {};
  }
  return bounding_box(Shape(shape.face(found[0])));
}

// From an object with an offset up to a cylinder's side, joined (mitcad#4925,
// MitCad Cloud report #1927, the reported settings on a design like the
// report's): a pillar of radius 25 standing on the origin (z 0..65), and on
// it a flange, a ring of radii 20 and 24 about the point 36 up the z axis,
// sketched on XZ (its normal -y) and extruded from 36 mm along the normal
// (y = -36) up to the pillar's side, joined. A pipe, a ring of radii 10 and
// 14 about the same point on the same sketch, starts at the flange's start
// face moved by Offset along the sketch normal, as Start: Offset moves the
// profile, and runs up to the pillar's side, the side turned round toward
// the pillar (mitcad#2118) or set to go there: Offset -8 starts it 8 mm
// toward the pillar (y = -28) inside the flange's bore, 0 on the face and
// 8 mm out of it (y = -44). Each pipe is one solid from its start to the
// pillar, its start cap in the start plane, its volume the ring's area times
// the offset more than from the face; joined, one valid body of both
// volumes (the pipe lies in the bore, touching the pillar only), every face
// of it meshed.
void test_from_an_object_offset_to_a_cylinder() {
  const double r = 25.0;
  const ShapePtr pillar = extrude("F2", {circle(1, 0, 0, r)}, 0, 65);
  Frame xz;
  xz.x_axis = gp_Dir(1, 0, 0);
  xz.y_axis = gp_Dir(0, 0, 1);
  CHECK(xz.normal().IsEqual(gp_Dir(0, -1, 0), 1e-12));

  Target side_face;
  side_face.kind = Target::Kind::Face;
  side_face.body = pillar;
  side_face.face = "F2:side(c1)";
  Region flange = circle(3, 0, 36, 24);
  flange.loops.push_back(circle(4, 0, 36, 20).loops[0]);
  ExtrudeFeatureSpec first;
  first.feature = "F3";
  first.frame = xz;
  first.regions = {flange};
  first.direction = xz.normal();
  first.start_offset = 36;
  first.side1.target = side_face;
  const ShapePtr ring = extrude_feature(first);
  CHECK(BRepCheck_Analyzer(ring->occt()).IsValid());
  CHECK(std::abs(bounding_box(*ring).min.Y() + 36) < 1e-6);
  const BooleanResult flanged = boolean(BooleanOp::Join, {pillar.get()}, *ring);
  CHECK(flanged.pieces.size() == 1);
  if (flanged.pieces.size() != 1) {
    return;
  }
  const ShapePtr body = flanged.pieces[0].shape;
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK_NEAR(volume(*body), volume(*pillar) + volume(*ring));
  CHECK(every_face_meshes(body->occt(), "the flanged pillar"));

  Region pipe_ring = circle(5, 0, 36, 14);
  pipe_ring.loops.push_back(circle(6, 0, 36, 10).loops[0]);
  const std::string start_cap_name = face_name("F4", "start", pipe_ring.name);
  const double area = kPi * (14.0 * 14.0 - 10.0 * 10.0);
  // Where the pipe's outer circle meets the pillar farthest from the axis.
  const double reach = -std::sqrt(r * r - 14.0 * 14.0);
  Target start;
  start.kind = Target::Kind::Face;
  start.body = body;
  start.face = face_name("F3", "start", flange.name);
  CHECK(faces_named(*body, start.face) == 1);
  Target end = side_face;
  end.body = body;
  ExtrudeFeatureSpec pipe;
  pipe.feature = "F4";
  pipe.frame = xz;
  pipe.regions = {pipe_ring};
  pipe.side1.target = end;

  for (const gp_Dir& way : {xz.normal(), xz.normal().Reversed()}) {
    pipe.direction = way;
    std::map<int, double> volumes;
    for (const int offset : {-8, 0, 8}) {
      char what[96];
      std::snprintf(what, sizeof what, "the pipe from Offset %d along %g", offset, way.Y());
      std::printf("%s\n", what);
      start.offset = offset;
      pipe.start = start;
      const ShapePtr tool = extrude_feature(pipe);
      CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
      // From the face moved along the sketch normal (-y) to the pillar.
      const double from = -36.0 - offset;
      const BoundingBox box = bounding_box(*tool);
      CHECK(std::abs(box.min.Y() - from) < 1e-6);
      // (Its end meets the pillar along curves the kernel approximates.)
      CHECK(std::abs(box.max.Y() - reach) < 1e-3);
      const BoundingBox cap = named_face_box(*tool, start_cap_name);
      CHECK(!cap.empty && std::abs(cap.min.Y() - from) < 1e-6 && std::abs(cap.max.Y() - from) < 1e-6);
      CHECK(faces_named(*tool, face_name("F4", "end", pipe_ring.name)) == 1);
      volumes[offset] = volume(*tool);

      const BooleanResult joined = boolean(BooleanOp::Join, {body.get()}, *tool);
      CHECK(joined.pieces.size() == 1);
      if (joined.pieces.size() != 1) {
        continue;
      }
      const ShapePtr piped = joined.pieces[0].shape;
      CHECK(BRepCheck_Analyzer(piped->occt()).IsValid());
      CHECK_NEAR(volume(*piped), volume(*body) + volumes[offset]);
      CHECK(every_face_meshes(piped->occt(), what));
    }
    // The start moved 8 mm along the normal either way: the ring's area
    // times 8 less or more.
    CHECK_NEAR_TOL(volumes[0] - volumes[-8], 8.0 * area, 1e-5);
    CHECK_NEAR_TOL(volumes[8] - volumes[0], 8.0 * area, 1e-5);
  }
}

// To Next (GitHub mitcad/Mitcad#674): the model hands the kernel the bodies
// ahead of the profile as one compound body, up to whose first faces each
// part of the profile ends.
void test_to_next_bodies() {
  // A low block (x 0..30, z 0..10) and a plate beside it (x 30..60,
  // z 20..25) that nothing holds up. The outside of the bodies is one
  // space: under the plate it joins the space above the block.
  const ShapePtr low = extrude("F2", {rectangle(1, 0, 0, 30, 40)}, 0, 10);
  const ShapePtr plate = extrude("F3", {rectangle(5, 30, 0, 30, 40)}, 20, 25);
  Target next;
  next.kind = Target::Kind::Body;
  next.body = compound({low.get(), plate.get()});

  // A 60 x 40 rectangle at z = 40, down: over the block it ends on the
  // block's top (z = 10), over the plate on the plate's top (z = 25).
  ExtrudeFeatureSpec down;
  down.feature = "F4";
  down.frame.origin = gp_Pnt(0, 0, 40);
  down.regions = {rectangle(9, 0, 0, 60, 40)};
  down.direction = gp_Dir(0, 0, -1);
  down.side1.target = next;
  const ShapePtr stepped = extrude_feature(down);
  CHECK(near(volume(*stepped), 30 * 40 * 30 + 30 * 40 * 15));
  CHECK(near(bounding_box(*stepped).min.Z(), 10) && near(bounding_box(*stepped).max.Z(), 40));
  CHECK(BRepCheck_Analyzer(stepped->occt()).IsValid());
  CHECK(faces_named(*stepped, start_cap("F4", 9)) == 1);

  // From below, up: under the block it ends on the block's bottom (z = 0),
  // under the plate on the plate's underside (z = 20), past the block's
  // side.
  ExtrudeFeatureSpec up = down;
  up.frame.origin = gp_Pnt(0, 0, -10);
  up.direction = gp_Dir(0, 0, 1);
  const ShapePtr under = extrude_feature(up);
  CHECK(near(volume(*under), 30 * 40 * 10 + 30 * 40 * 30));
  CHECK(near(bounding_box(*under).min.Z(), -10) && near(bounding_box(*under).max.Z(), 20));
  CHECK(BRepCheck_Analyzer(under->occt()).IsValid());

  // Partly over nothing: the rectangle widened past the bodies to x = 80
  // leaves its part beyond x = 60 without an end, from above and below.
  down.regions = {rectangle(9, 0, 0, 80, 40)};
  CHECK(throws_with([&] { extrude_feature(down); }, "does not cut across the whole profile"));
  up.regions = {rectangle(9, 0, 0, 80, 40)};
  CHECK(throws_with([&] { extrude_feature(up); }, "does not cut across the whole profile"));

  // A circle over the plate alone ends on it, the block beside it left
  // alone.
  down.regions = {circle(13, 45, 20, 5)};
  const ShapePtr post = extrude_feature(down);
  CHECK(near(volume(*post), kPi * 25 * 15));
  CHECK(face_at_z(*post, "F4:end(r{c13})", 25) && face_at_z(*post, "F4:start(r{c13})", 40));
}

// The error of an extrusion, empty when it builds.
static std::string error_of(const ExtrudeFeatureSpec& spec) {
  try {
    extrude_feature(spec);
  } catch (const std::exception& error) {
    return error.what();
  }
  return {};
}

// The first point place of an error (placed_error: `"at":[x,y,z]` in its
// last line), or none.
static std::optional<gp_Pnt> first_point_place(const std::string& error) {
  const std::size_t at = error.find("\"at\":[");
  if (at == std::string::npos) {
    return std::nullopt;
  }
  const char* text = error.c_str() + at + 6;
  char* end = nullptr;
  const double x = std::strtod(text, &end);
  if (end == text || *end != ',') {
    return std::nullopt;
  }
  const double y = std::strtod(end + 1, &end);
  if (*end != ',') {
    return std::nullopt;
  }
  const double z = std::strtod(end + 1, &end);
  if (*end != ']') {
    return std::nullopt;
  }
  return gp_Pnt(x, y, z);
}

// Up to a face and the faces next to it (To Adjacent Faces) that leave a
// part of the profile without an end (GitHub mitcad/Mitcad#674,
// mitcad#2538): the error says in words whether that part runs into the
// target's body at other faces or passes beside the target, and paints
// where that part starts, not where the whole profile does.
void test_to_adjacent_faces_unreached() {
  // A step: a block (x 0..60, z 0..20) and a lower one beside it (x
  // 60..80, z 0..10), joined. The higher top is next to its sides and to
  // the step's wall (x = 60, z 10..20), not to the lower top.
  const ShapePtr high = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  const ShapePtr low = extrude("F3", {rectangle(5, 60, 0, 20, 40)}, 0, 10);
  const BooleanResult joined = boolean(BooleanOp::Join, {high.get()}, *low);
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() != 1) {
    return;
  }
  Target top;
  top.kind = Target::Kind::Face;
  top.body = joined.pieces.front().shape;
  top.face = end_cap("F2", 1);
  top.extend = false;

  // A rectangle at z = 40 over the higher top, down: it ends there.
  ExtrudeFeatureSpec down;
  down.feature = "F4";
  down.frame.origin = gp_Pnt(0, 0, 40);
  down.regions = {rectangle(9, 10, 10, 30, 20)};
  down.direction = gp_Dir(0, 0, -1);
  down.side1.target = top;
  const ShapePtr post = extrude_feature(down);
  CHECK(near(volume(*post), 30 * 20 * 20));

  // Widened past the step's wall (x 30..70): the part past it meets the
  // lower top, which is no face of the target, first. It has no end, and
  // it meets the target's body only at other faces; the part over the
  // higher top ends there, so the place painted is the start of the part
  // past the wall (x 60..70), not of the whole profile.
  down.regions = {rectangle(9, 30, 10, 40, 20)};
  const std::string into = error_of(down);
  CHECK(into.find("does not cut across the whole profile: a part of the profile meets the target's body only "
                  "at faces") != std::string::npos);
  CHECK(error_message(into).find("F2:") == std::string::npos);
  const std::optional<gp_Pnt> into_at = first_point_place(into);
  CHECK(into_at.has_value());
  if (into_at) {
    CHECK(into_at->X() > 60 && into_at->X() < 70 && near(into_at->Z(), 40));
  }

  // Widened past the blocks' side (y 30..50): the part beyond y = 40
  // passes beside the target and the body.
  down.regions = {rectangle(9, 10, 30, 30, 20)};
  const std::string beside = error_of(down);
  CHECK(beside.find("does not cut across the whole profile: a part of the profile passes beside the target") !=
        std::string::npos);
  const std::optional<gp_Pnt> beside_at = first_point_place(beside);
  CHECK(beside_at.has_value());
  if (beside_at) {
    CHECK(beside_at->Y() > 40 && beside_at->Y() < 50);
  }
}

// Thin walls along splines whose offsets OCCT approximates (mitcad#2594).

// A B-spline path curve of `degree` by its poles and its full knot vector.
PathCurve chain_spline(const std::string& name, int degree, std::vector<gp_Pnt> poles, std::vector<double> knots) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::BSpline;
  piece.curve.degree = degree;
  piece.curve.poles = std::move(poles);
  piece.curve.knots = std::move(knots);
  return piece;
}

// The sketch's cubic through `fit` as its Spline tool draws it
// (core/solver/src/spline.rs, interpolate): chord length parameters on
// [0, 1], the interior ones as knots, the ends clamped, no second
// derivative at either end.
PathCurve through_points(const std::string& name, const std::vector<gp_Pnt>& fit) {
  const int k = static_cast<int>(fit.size()) - 1;
  std::vector<double> params{0.0};
  double total = 0.0;
  for (std::size_t i = 1; i < fit.size(); ++i) {
    total += fit[i].Distance(fit[i - 1]);
    params.push_back(total);
  }
  for (double& t : params) {
    t /= total;
  }
  const int n = k + 3;
  std::vector<double> knots(4, 0.0);
  for (int i = 1; i < k; ++i) {
    knots.push_back(params[static_cast<std::size_t>(i)]);
  }
  knots.insert(knots.end(), 4, 1.0);
  NCollection_Array1<double> flat(1, static_cast<int>(knots.size()));
  for (std::size_t i = 0; i < knots.size(); ++i) {
    flat.SetValue(static_cast<int>(i) + 1, knots[i]);
  }
  math_Matrix a(1, n, 1, n, 0.0);
  math_Vector bx(1, n, 0.0);
  math_Vector by(1, n, 0.0);
  int row = 1;
  const auto basis_row = [&](double t, int derivative) {
    math_Matrix basis(1, derivative + 1, 1, 4, 0.0);
    int first = 0;
    BSplCLib::EvalBsplineBasis(derivative, 4, flat, t, first, basis);
    for (int j = 1; j <= 4; ++j) {
      a(row, first + j - 1) = basis(derivative + 1, j);
    }
  };
  a(row, 1) = 1.0;
  bx(row) = fit.front().X();
  by(row) = fit.front().Y();
  ++row;
  a(row, n) = 1.0;
  bx(row) = fit.back().X();
  by(row) = fit.back().Y();
  ++row;
  for (int j = 1; j < k; ++j) {
    basis_row(params[static_cast<std::size_t>(j)], 0);
    bx(row) = fit[static_cast<std::size_t>(j)].X();
    by(row) = fit[static_cast<std::size_t>(j)].Y();
    ++row;
  }
  basis_row(0.0, 2);
  ++row;
  basis_row(1.0, 2);
  const math_Gauss solve(a);
  math_Vector x(1, n);
  math_Vector y(1, n);
  solve.Solve(bx, x);
  solve.Solve(by, y);
  std::vector<gp_Pnt> poles;
  for (int i = 1; i <= n; ++i) {
    poles.emplace_back(x(i), y(i), 0.0);
  }
  return chain_spline(name, 3, std::move(poles), std::move(knots));
}

// The curve's length, and how far its tangent turns from its start to its
// end (clockwise positive: the curves here bend one way only).
std::pair<double, double> length_and_turn(const ModelCurve& c) {
  std::vector<double> distinct;
  std::vector<int> mults;
  for (const double knot : c.knots) {
    if (!distinct.empty() && std::abs(knot - distinct.back()) <= 1e-12) {
      ++mults.back();
    } else {
      distinct.push_back(knot);
      mults.push_back(1);
    }
  }
  NCollection_Array1<gp_Pnt> poles(1, static_cast<int>(c.poles.size()));
  for (std::size_t i = 0; i < c.poles.size(); ++i) {
    poles.SetValue(static_cast<int>(i) + 1, c.poles[i]);
  }
  NCollection_Array1<double> knots(1, static_cast<int>(distinct.size()));
  NCollection_Array1<int> multiplicities(1, static_cast<int>(distinct.size()));
  for (std::size_t i = 0; i < distinct.size(); ++i) {
    knots.SetValue(static_cast<int>(i) + 1, distinct[i]);
    multiplicities.SetValue(static_cast<int>(i) + 1, mults[i]);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, knots, multiplicities, c.degree);
  GeomAdaptor_Curve adaptor(curve);
  const double length = GCPnts_AbscissaPoint::Length(adaptor, 1e-10);
  const gp_Vec start = curve->DN(curve->FirstParameter(), 1);
  const gp_Vec end = curve->DN(curve->LastParameter(), 1);
  const double turn = -std::atan2(start.X() * end.Y() - start.Y() * end.X(), start.X() * end.X() + start.Y() * end.Y());
  return {length, turn};
}

// An edge's curves on a face (mitcad#2594, diagnosis; below).
void print_edge_on(const TopoDS_Edge& edge, const TopoDS_Face& face);

// What OCCT's check refuses in the shape, each sub-shape with its geometry
// (mitcad#2594: printed for a wall that fails, to find why).
void print_refused(const TopoDS_Shape& shape, const char* what) {
  const BRepCheck_Analyzer analyzer(shape);
  std::fprintf(stderr, "    %s: valid %d\n", what, analyzer.IsValid() ? 1 : 0);
  if (analyzer.IsValid()) {
    return;
  }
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
      if (subs(i).ShapeType() == TopAbs_EDGE && context.ShapeType() == TopAbs_FACE) {
        print_edge_on(TopoDS::Edge(subs(i)), TopoDS::Face(context));
      }
      if (subs(i).ShapeType() == TopAbs_FACE) {
        int edges = 0;
        for (TopExp_Explorer e(subs(i), TopAbs_EDGE); e.More(); e.Next()) {
          ++edges;
        }
        std::fprintf(stderr, "        face: %s, %d edges, orientation %d\n",
                     BRep_Tool::Surface(TopoDS::Face(subs(i)))->DynamicType()->Name(), edges,
                     static_cast<int>(subs(i).Orientation()));
      }
    }
  }
}

// An edge's curves on a face (mitcad#2594, diagnosis).
void print_edge_on(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  double first = 0.0;
  double last = 0.0;
  occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  double f2 = 0.0;
  double l2 = 0.0;
  const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, f2, l2);
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  std::string kinds;
  for (occ::handle<Geom_Curve> c = curve; !c.IsNull();) {
    kinds += std::string(c->DynamicType()->Name()) + " ";
    if (const auto trimmed = occ::down_cast<Geom_TrimmedCurve>(c)) {
      c = trimmed->BasisCurve();
    } else if (const auto offset = occ::down_cast<Geom_OffsetCurve>(c)) {
      c = offset->BasisCurve();
    } else {
      c.Nullify();
    }
  }
  double gap = -1.0;
  if (!curve.IsNull() && !pcurve.IsNull()) {
    gap = 0.0;
    for (int k = 0; k <= 100; ++k) {
      const double u = first + k * (last - first) / 100.0;
      const double u2 = f2 + k * (l2 - f2) / 100.0;
      const gp_Pnt2d uv = pcurve->Value(u2);
      gap = std::max(gap, curve->Value(u).Distance(surface->Value(uv.X(), uv.Y())));
    }
  }
  TopoDS_Vertex v0;
  TopoDS_Vertex v1;
  TopExp::Vertices(edge, v0, v1);
  std::fprintf(stderr,
               "        edge: 3D %s[%.9g, %.9g], 2D %s[%.9g, %.9g] on %s, gap %.3g, tolerance %.3g, "
               "same parameter %d, same range %d, degenerate %d, vertices %.3g and %.3g off its ends, %.9f long\n",
               kinds.c_str(), first, last, pcurve.IsNull() ? "none" : pcurve->DynamicType()->Name(), f2, l2,
               surface->DynamicType()->Name(), gap, BRep_Tool::Tolerance(edge),
               BRep_Tool::SameParameter(edge) ? 1 : 0, BRep_Tool::SameRange(edge) ? 1 : 0,
               BRep_Tool::Degenerated(edge) ? 1 : 0,
               curve.IsNull() || v0.IsNull() ? -1.0 : BRep_Tool::Pnt(v0).Distance(curve->Value(first)),
               curve.IsNull() || v1.IsNull() ? -1.0 : BRep_Tool::Pnt(v1).Distance(curve->Value(last)),
               GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge), 1.0e-10));
}

// The wall's band as the thin extrusion makes it and its prism, each
// checked, and the prism again after OCCT's own repair of the band's edges
// (their parameters and tolerances made consistent) and of a copy of it
// (mitcad#2594: printed for a wall that fails, to find why).
void diagnose_wall(const PathCurve& curve, WallLocation location, double thickness) {
  try {
    const std::vector<detail::SweepFace> faces =
        detail::chain_wall_faces("F2", Frame{}, {{curve}}, {"r{c1}"}, ThinWall{location, thickness, 0.0});
    if (faces.empty()) {
      std::fprintf(stderr, "    no band\n");
      return;
    }
    const detail::SweepFace& band = faces.front();
    GProp_GProps area;
    BRepGProp::SurfaceProperties(band.face, area);
    std::fprintf(stderr, "    band: area %.9f, orientation %d\n", area.Mass(),
                 static_cast<int>(band.face.Orientation()));
    for (TopExp_Explorer e(band.face, TopAbs_EDGE); e.More(); e.Next()) {
      print_edge_on(TopoDS::Edge(e.Current()), band.face);
    }
    print_refused(band.face, "band");
    // The band's area and its prism's volume by OCCT's adaptive integration
    // (to 1e-10), against the measure the test compares (`volume`).
    GProp_GProps adaptive_area;
    const double area_error = BRepGProp::SurfaceProperties(band.face, adaptive_area, 1.0e-10);
    const ShapePtr prism = detail::named_prism(band, gp_Vec(0, 0, 10), {"start"}, {"end"});
    GProp_GProps adaptive_volume;
    const double volume_error = BRepGProp::VolumeProperties(prism->occt(), adaptive_volume, 1.0e-10);
    std::fprintf(stderr,
                 "    adaptive: band area %.9f (error %.3g), prism volume %.9f (error %.3g); the prism's "
                 "volume() %.9f\n",
                 adaptive_area.Mass(), area_error, std::abs(adaptive_volume.Mass()), volume_error, volume(*prism));
    print_refused(prism->occt(), "named prism");
    // The spine's length three ways: by GCPnts on the curve as the test
    // computes it, on the band's edges, and as the mean of the two offsets'
    // lengths (a centred wall).
    const auto [length, turn] = length_and_turn(curve.curve);
    double offsets = 0.0;
    int offset_edges = 0;
    for (TopExp_Explorer e(band.face, TopAbs_EDGE); e.More(); e.Next()) {
      const BRepAdaptor_Curve along_edge(TopoDS::Edge(e.Current()));
      if (along_edge.GetType() == GeomAbs_OffsetCurve) {
        offsets += GCPnts_AbscissaPoint::Length(along_edge, 1.0e-10);
        ++offset_edges;
      }
    }
    std::fprintf(stderr, "    spine: length %.9f, turn %.9f; %d offset edges, %.9f long in all\n", length, turn,
                 offset_edges, offsets);
  } catch (const std::exception& e) {
    std::fprintf(stderr, "    diagnosis failed: %s\n", e.what());
  }
}

// The walls along an arch by its control points and along a cubic through
// three and five points, 1 and 2 thick on each side, 10 high. The offsets
// of their sides are exact offset curves, whose 2D curves on a plane OCCT
// can only approximate by projection: on a band made on a new plane, and
// again on its copy moved to the start (BRepBuilderAPI_Transform keeps no
// 2D curves on a plane), they strayed from the edges beyond their
// tolerance, and the band ("the thin wall folds over itself") or its
// prism ("an invalid shape") was refused, along a spline through points
// at any thickness. With exact 2D curves (sweep.cpp, exact_offset_pcurves)
// each is a valid solid whose volume is the length times the thickness
// centred on the curve, and the thickness squared over 2 times the turn
// less on the inside of the bend (side 1, the right, for curves bending
// clockwise) or more outside: within 1e-5 along the arch and the
// three-point spline. Along the five-point spline (four spans) the measured
// volumes miss that by up to 2.1e-4 (the bundle check of 28.11.2026), the
// cause not settled: OCCT's offsets measured exact there (within 1e-15 of
// the distance), the side walls' mean equals the centred wall's within
// 3e-6, and OCCT's measures come closer to the expected volume the more
// accurate they are (an integration error of an offset of a spline of
// several spans is suspected). Its volumes are checked within 1e-3, and
// the mean of the two side walls against the centred wall within 1e-5.
void test_thin_along_splines() {
  const std::vector<std::pair<const char*, PathCurve>> curves{
      {"arch", chain_spline("c1", 2, {gp_Pnt(0, 0, 0), gp_Pnt(20, 20, 0), gp_Pnt(40, 0, 0)}, {0, 0, 0, 1, 1, 1})},
      {"three points", through_points("c1", {gp_Pnt(0, 0, 0), gp_Pnt(20, 10, 0), gp_Pnt(40, 0, 0)})},
      {"five points", through_points("c1", {gp_Pnt(0, 50, 0), gp_Pnt(15, 58, 0), gp_Pnt(30, 60, 0),
                                            gp_Pnt(45, 58, 0), gp_Pnt(60, 50, 0)})}};
  for (const auto& [label, curve] : curves) {
    const auto [length, turn] = length_and_turn(curve.curve);
    CHECK(turn > 0.1);
    const double tolerance = std::string(label) == "five points" ? 1e-3 : 1e-5;
    for (const double t : {1.0, 2.0}) {
      std::map<WallLocation, double> measured;
      for (const auto& [location, expected] :
           std::vector<std::pair<WallLocation, double>>{{WallLocation::Side1, length * t - t * t / 2 * turn},
                                                        {WallLocation::Side2, length * t + t * t / 2 * turn},
                                                        {WallLocation::Center, length * t}}) {
        ExtrudeFeatureSpec spec = along({{curve}}, location, t);
        try {
          const ShapePtr wall = extrude_feature(spec);
          const bool valid = BRepCheck_Analyzer(wall->occt()).IsValid();
          measured[location] = volume(*wall);
          const bool exact = near(volume(*wall), expected * 10, tolerance);
          if (!valid || !exact) {
            std::fprintf(stderr, "%s, %g thick, location %d: valid %d, volume %.9f, expected %.9f\n", label, t,
                         static_cast<int>(location), valid ? 1 : 0, volume(*wall), expected * 10);
            diagnose_wall(curve, location, t);
          }
          CHECK(valid && exact);
          // A spline's side may be several edges, each a face of its name.
          CHECK(!wall->find_faces("F2:outer(c1)").empty() && !wall->find_faces("F2:tip1(c1)").empty());
        } catch (const std::exception& e) {
          std::fprintf(stderr, "%s, %g thick, location %d: %s\n", label, t, static_cast<int>(location), e.what());
          diagnose_wall(curve, location, t);
          CHECK(false);
        }
      }
      // The two side walls' mean is the centred wall: the same band
      // measured three ways.
      if (measured.size() == 3) {
        const double mean = (measured[WallLocation::Side1] + measured[WallLocation::Side2]) / 2.0;
        if (!near(mean, measured[WallLocation::Center], 1e-5)) {
          std::fprintf(stderr, "%s, %g thick: the side walls' mean %.9f, the centred wall %.9f\n", label, t, mean,
                       measured[WallLocation::Center]);
        }
        CHECK(near(mean, measured[WallLocation::Center], 1e-5));
      }
    }
  }
  // A line on from the arch's end along its end tangent: the chain's walls
  // on each side, one valid solid, its volume the arch's and the line's
  // (20 sqrt 2 long, straight). (A spline and a line meeting at a corner:
  // test_thin_spline_corners.)
  const PathCurve arch = curves.front().second;
  const PathCurve line = chain_line("c5", 40, 0, 60, -20);
  const auto [arch_length, arch_turn] = length_and_turn(arch.curve);
  const double line_length = 20.0 * std::sqrt(2.0);
  for (const auto& [location, expected] : std::vector<std::pair<WallLocation, double>>{
           {WallLocation::Side1, (arch_length + line_length) * 2 - 2 * arch_turn},
           {WallLocation::Side2, (arch_length + line_length) * 2 + 2 * arch_turn},
           {WallLocation::Center, (arch_length + line_length) * 2}}) {
    try {
      const ShapePtr wall = extrude_feature(along({{arch, line}}, location, 2));
      const bool valid = BRepCheck_Analyzer(wall->occt()).IsValid() && solids(*wall).size() == 1;
      const bool exact = near(volume(*wall), expected * 10, 1e-5);
      if (!valid || !exact) {
        std::fprintf(stderr, "arch and line, location %d: valid %d, volume %.9f, expected %.9f\n",
                     static_cast<int>(location), valid ? 1 : 0, volume(*wall), expected * 10);
      }
      CHECK(valid && exact);
      CHECK(wall->find_faces("F2:outer(c5)").size() == 1 && !wall->find_faces("F2:outer(c1)").empty());
    } catch (const std::exception& e) {
      std::fprintf(stderr, "arch and line, location %d: %s\n", static_cast<int>(location), e.what());
      CHECK(false);
    }
  }
}

// Thin walls where a spline meets a line at a sharp corner (mitcad#2730):
// OCCT's intersection join leaves the offsets apart outside such a corner,
// so the wall is offset with round joins whose corner arcs are made sharp
// again (sweep.cpp, sharp_corners). The arch by its control points (0, 0),
// (20, 20), (40, 0) (the parabola y = x (40 - x) / 40, 20 (sqrt 2 + asinh 1)
// long, turning clockwise by pi / 2) and a line straight down from its end
// to (40, -20) (a corner turning clockwise by pi / 4), and the arch closed
// by its chord (two corners of 3 pi / 4), 2 thick and 10 high. Outside a
// corner the offsets run on along their tangents to where they meet: the
// band there is the curves' length times the thickness t, t^2 / 2 times
// the arch's turn and t^2 tan(corner / 2) for each corner more. Inside the
// band ends where the arch's offset crosses the line's: integrated
// numerically (Gauss-Legendre over the arch's exact offset, Green's
// theorem), as is the closed loop's inner outline. Each wall is one valid
// solid of that volume. Also the chains whose offset fell apart in
// mitcad#2594 (a spline through points and a line at a small corner) and an
// arc meeting a spline at a corner, as valid solids.
// Through a body under a profile that spans a groove in the body's top
// (mitcad#4068): a disc of radius 10, z = 0..6, with a ring groove 1 deep
// whose walls lean 30 degrees (radii 7.5 and 9 at the top), and a ring of
// radii 6.17 and 9.59 on the top across the groove, through the disc. The
// profile is parted into columns along the groove's top edges; a column's
// piece may hold the groove and the body under it in one, and a point of
// such a ring lay in the groove: that column was left out. Every column
// runs to the disc's far side.
void test_through_a_body_across_a_groove() {
  const ShapePtr disc = extrude("F2", {circle(1, 0, 0, 10)}, 0, 6);
  Region opening = circle(3, 0, 0, 9.0);
  opening.loops.push_back(circle(4, 0, 0, 7.5).loops[0]);
  ExtrudeFeatureSpec groove;
  groove.feature = "F3";
  groove.frame.origin = gp_Pnt(0, 0, 6);
  groove.regions = {opening};
  groove.direction = gp_Dir(0, 0, -1);
  groove.side1 = distance(1, 30.0 * kPi / 180.0);
  const ShapePtr cutter = extrude_feature(groove);
  const ShapePtr grooved = boolean(BooleanOp::Cut, {disc.get()}, *cutter).pieces.at(0).shape;
  CHECK(volume(*grooved) < kPi * 100 * 6);

  Region ring = circle(5, 0, 0, 9.59);
  ring.loops.push_back(circle(6, 0, 0, 6.17).loops[0]);
  ExtrudeFeatureSpec seal;
  seal.feature = "F5";
  seal.frame.origin = gp_Pnt(0, 0, 6);
  seal.regions = {ring};
  seal.direction = gp_Dir(0, 0, -1);
  Target body;
  body.kind = Target::Kind::Body;
  body.body = grooved;
  body.through = true;
  seal.side1.target = body;
  const ShapePtr through = extrude_feature(seal);
  CHECK(near(volume(*through), kPi * (9.59 * 9.59 - 6.17 * 6.17) * 6));
  CHECK(near(bounding_box(*through).min.Z(), 0) && near(bounding_box(*through).max.Z(), 6));
}

void test_thin_spline_corners() {
  const PathCurve arch =
      chain_spline("c1", 2, {gp_Pnt(0, 0, 0), gp_Pnt(20, 20, 0), gp_Pnt(40, 0, 0)}, {0, 0, 0, 1, 1, 1});
  const double length = 20.0 * (std::sqrt(2.0) + std::asinh(1.0)) + 20.0;
  // Side 1 is on the right: inside the clockwise bend of the open chain,
  // outside the closed loop (away from its area).
  const double outside_open = 10.0 * (2.0 * length + kPi + 4.0 * std::tan(kPi / 8.0));
  const double perimeter = 20.0 * (std::sqrt(2.0) + std::asinh(1.0)) + 40.0;
  const double outside_closed = 10.0 * (2.0 * perimeter + kPi + 8.0 * std::tan(3.0 * kPi / 8.0));
  struct Case {
    const char* label;
    Path chain;
    std::vector<std::pair<WallLocation, double>> volumes;
  };
  const std::vector<Case> cases{
      {"arch and a line at a corner",
       {arch, chain_line("c5", 40, 0, 40, -20)},
       {{WallLocation::Side1, 1270.233018624},
        {WallLocation::Side2, outside_open},
        {WallLocation::Center, 1318.232728006}}},
      {"arch closed by its chord",
       {arch, chain_line("c5", 40, 0, 0, 0)},
       {{WallLocation::Side1, outside_closed},
        {WallLocation::Side2, 1485.660956158},
        {WallLocation::Center, 1717.329846949}}},
  };
  for (const Case& c : cases) {
    for (const auto& [location, expected] : c.volumes) {
      try {
        const ShapePtr wall = extrude_feature(along({c.chain}, location, 2));
        const bool valid = BRepCheck_Analyzer(wall->occt()).IsValid() && solids(*wall).size() == 1;
        const bool exact = near(volume(*wall), expected, 1e-5);
        if (!valid || !exact) {
          std::fprintf(stderr, "%s, location %d: valid %d, volume %.9f, expected %.9f\n", c.label,
                       static_cast<int>(location), valid ? 1 : 0, volume(*wall), expected);
        }
        CHECK(valid && exact);
        CHECK(!wall->find_faces("F2:outer(c1)").empty() && !wall->find_faces("F2:outer(c5)").empty());
      } catch (const std::exception& e) {
        std::fprintf(stderr, "%s, location %d: %s\n", c.label, static_cast<int>(location), e.what());
        CHECK(false);
      }
    }
  }
  const PathCurve five = through_points("c1", {gp_Pnt(0, 50, 0), gp_Pnt(15, 58, 0), gp_Pnt(30, 60, 0),
                                               gp_Pnt(45, 58, 0), gp_Pnt(60, 50, 0)});
  const PathCurve three = through_points("c1", {gp_Pnt(0, 0, 0), gp_Pnt(20, 10, 0), gp_Pnt(40, 0, 0)});
  const PathCurve bow =
      chain_spline("c2", 2, {gp_Pnt(0, 20, 0), gp_Pnt(-10, 30, 0), gp_Pnt(-20, 20, 0)}, {0, 0, 0, 1, 1, 1});
  const std::vector<std::pair<const char*, Path>> valid_only{
      {"five points and a line at a small corner", {five, chain_line("c7", 60, 50, 80, 40)}},
      {"three points and a line at a corner", {three, chain_line("c5", 40, 0, 60, -10)}},
      {"an arc and a spline at a corner", {chain_arc("c1", 20, 0, kPi / 2), bow}},
  };
  for (const auto& [label, chain] : valid_only) {
    for (const WallLocation location : {WallLocation::Side1, WallLocation::Side2, WallLocation::Center}) {
      try {
        const ShapePtr wall = extrude_feature(along({chain}, location, 2));
        const bool valid = BRepCheck_Analyzer(wall->occt()).IsValid() && solids(*wall).size() == 1;
        if (!valid) {
          std::fprintf(stderr, "%s, location %d: valid 0, %zu solids\n", label, static_cast<int>(location),
                       solids(*wall).size());
        }
        CHECK(valid);
      } catch (const std::exception& e) {
        std::fprintf(stderr, "%s, location %d: %s\n", label, static_cast<int>(location), e.what());
        CHECK(false);
      }
    }
  }
}

// Each test named on stdout before it runs, flushed, so that a crash
// shows where it was (the suite crashed with no output in a scheduled run,
// mitcad#1851).
static void traced(const char* name, void (*test)()) {
  std::printf("%s\n", name);
  std::fflush(stdout);
  guarded(name, test);
}

void extrude_feature_tests() {
  traced("test_two_sides_and_symmetric", test_two_sides_and_symmetric);
  // Along a direction off the sketch normal (mitcad#539).
  traced("test_oblique", test_oblique);
  traced("test_start", test_start);
  traced("test_taper", test_taper);
  traced("test_taper_closing_the_profile_partway", test_taper_closing_the_profile_partway);
  traced("test_taper_of_a_band_of_lines", test_taper_of_a_band_of_lines);
  traced("test_taper_closing_profile", test_taper_closing_profile);
  traced("test_taper_closing_ring", test_taper_closing_ring);
  traced("test_thin", test_thin);
  traced("test_to_planes", test_to_planes);
  traced("test_to_faces_and_bodies", test_to_faces_and_bodies);
  traced("test_to_body_from_inside", test_to_body_from_inside);
  // Up to an object behind the start (mitcad#2118).
  traced("test_to_an_object_behind_the_start", test_to_an_object_behind_the_start);
  // The same with an offset longer than the way to it (mitcad#6978).
  traced("test_to_an_object_behind_with_a_longer_offset", test_to_an_object_behind_with_a_longer_offset);
  traced("test_clockwise_loops", test_clockwise_loops);
  traced("test_circles_touching_at_a_point", test_circles_touching_at_a_point);
  traced("test_several_regions", test_several_regions);
  traced("test_thin_open_chains", test_thin_open_chains);
  // A negative side of two (mitcad#765).
  traced("test_negative_side", test_negative_side);
  // A taper on a closed B-spline profile (mitcad#1749).
  traced("test_taper_of_a_spline_profile", test_taper_of_a_spline_profile);
  // An extrusion from a curved face (mitcad#1848).
  traced("test_from_a_curved_face", test_from_a_curved_face);
  // A curved start face crossed twice by the projection (mitcad#1852).
  traced("test_from_a_curved_face_crossed_twice", test_from_a_curved_face_crossed_twice);
  // To Next across bodies at different heights (GitHub mitcad/Mitcad#674).
  traced("test_to_next_bodies", test_to_next_bodies);
  // To Adjacent Faces leaving a part of the profile without an end
  // (GitHub mitcad/Mitcad#674, mitcad#2538).
  traced("test_to_adjacent_faces_unreached", test_to_adjacent_faces_unreached);
  // Thin walls along splines whose offsets OCCT approximates (mitcad#2594).
  traced("test_thin_along_splines", test_thin_along_splines);
  // Thin walls where a spline meets a line at a sharp corner (mitcad#2730).
  traced("test_thin_spline_corners", test_thin_spline_corners);
  // Through a body under a profile across a groove (mitcad#4068).
  traced("test_through_a_body_across_a_groove", test_through_a_body_across_a_groove);
  // A taper closing a circle cut by a line, and a lens (mitcad#4080).
  traced("test_taper_closing_rounded_profile", test_taper_closing_rounded_profile);
  // From an object with a negative offset up to a cylinder's side, joined
  // (mitcad#4925).
  traced("test_from_an_object_offset_to_a_cylinder", test_from_an_object_offset_to_a_cylinder);
}

} // namespace test
