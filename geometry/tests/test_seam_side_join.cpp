// SPDX-License-Identifier: MIT
// Pieces of one cylinder that meet on its seam joined (mitcad#2930): two
// pie sectors of one circle, from -30 to 0 degrees and from 0 to 30, side
// by side, extruded together. Their arcs' walls are pieces of one cylinder
// whose parameters start at the sketch's x axis, where the two meet: on
// that one surface their common edge had a curve for each of them (at the
// end of the period and at its start), which the merge kept as a seam, and
// the wedge's round side stayed two faces. It is one face, holding both
// pieces' names; the body valid, of the wedge's volume.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace {

using namespace mitcad::geometry;
using test::kPi;

constexpr double kRadius = 20.0;
constexpr double kHeight = 8.0;
constexpr double kHalf = kPi / 6.0;

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

Segment line(const std::string& name, const gp_Pnt2d& a, const gp_Pnt2d& b) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = a;
  s.end = b;
  return s;
}

Segment arc(const std::string& name, double from, double to) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Arc;
  s.center = gp_Pnt2d(0.0, 0.0);
  s.radius = kRadius;
  s.start_angle = from;
  s.end_angle = to;
  return s;
}

gp_Pnt2d at(double angle) { return gp_Pnt2d(kRadius * std::cos(angle), kRadius * std::sin(angle)); }

// The sectors below and above the x axis, sharing the ray along it (c3).
std::vector<Region> sectors() {
  const gp_Pnt2d o(0.0, 0.0);
  Region below;
  below.name = "r{c1[c2,c3],c2[c3,c1],c3[c1,c2]}";
  Loop lb;
  lb.segments.push_back(arc("c1[c2,c3]", -kHalf, 0.0));
  lb.segments.push_back(line("c3[c1,c2]", at(0.0), o));
  lb.segments.push_back(line("c2[c3,c1]", o, at(-kHalf)));
  below.loops.push_back(lb);
  Region above;
  above.name = "r{c1[c3,c4],c3[c4,c1],c4[c1,c3]}";
  Loop la;
  la.segments.push_back(arc("c1[c3,c4]", 0.0, kHalf));
  la.segments.push_back(line("c4[c1,c3]", at(kHalf), o));
  la.segments.push_back(line("c3[c4,c1]", o, at(0.0)));
  above.loops.push_back(la);
  return {below, above};
}

std::vector<int> round_faces(const Shape& body) {
  std::vector<int> faces;
  for (int i = 0; i < body.face_count(); ++i) {
    if (BRepAdaptor_Surface(body.face(i), false).GetType() == GeomAbs_Cylinder) {
      faces.push_back(i);
    }
  }
  return faces;
}

void test_pieces_meeting_on_the_seam_are_one_face() {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions = sectors();
  spec.side1.distance = kHeight;
  const ShapePtr wedge = extrude_feature(spec);
  CHECK(wedge != nullptr);
  if (!wedge) {
    return;
  }
  CHECK(BRepCheck_Analyzer(wedge->occt()).IsValid());
  CHECK_NEAR_TOL(volume(wedge->occt()), 0.5 * (2.0 * kHalf) * kRadius * kRadius * kHeight, 1.0e-9);
  // The round side, the two flat sides, the start and the end.
  CHECK(wedge->face_count() == 5);
  const std::vector<int> round = round_faces(*wedge);
  CHECK(round.size() == 1);
  if (round.size() != 1) {
    std::fprintf(stderr, "  %d faces on the cylinder\n", static_cast<int>(round.size()));
    return;
  }
  for (const char* key : {"c1[c2,c3]", "c1[c3,c4]"}) {
    const std::vector<int> found = wedge->find_faces(face_name("F2", "side", key));
    CHECK(found == round);
    if (found != round) {
      std::fprintf(stderr, "  %s finds %d faces\n", key, static_cast<int>(found.size()));
    }
  }
}

} // namespace

MITCAD_BUNDLED_TEST(seam_side_join) {
  test::guarded("test_pieces_meeting_on_the_seam_are_one_face", test_pieces_meeting_on_the_seam_are_one_face);
  return test::failures == 0 ? 0 : 1;
}
