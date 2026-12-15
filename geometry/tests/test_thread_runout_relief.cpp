// SPDX-License-Identifier: MIT
// A modelled thread's run-out past a relief groove (mitcad#4528): the
// grooves ran out a whole pitch past every end that the checks a twentieth
// and a quarter of a pitch past it found clear, and cut into the floor of
// a blind bore or a shaft's shoulder behind a relief wider than a quarter
// of a pitch and narrower than a pitch, with the ends run out and flat
// alike. Now they stop short of that material (run_out_length).
//
// - The reported bore: an M68x1.5 thread in a Ø66.376 bore 7.5 deep into
//   a Ø90 stock 20 high, a Ø68.4 relief at the floor 0.1, 0.2, 0.3, 0.6,
//   0.9 and 1.1 pitches wide. No face of the thread above the floor, the
//   material just above the floor between the crest and the root whole at
//   eight angles, the last turn open into the relief, and the stock less
//   exactly the profile over the threaded length (what the thread took
//   before where the relief is a pitch wide or more, 1.1 pitches, or under
//   a quarter, where the end was not run out).
// - The reported shaft: M10x1.5 on a Ø10 shaft above a Ø20 shoulder at
//   z = 10 with a Ø7.8 relief 0.2, 0.6 and 1.1 pitches wide: no face of the
//   thread below the shoulder's top, the shoulder whole just below it.
// - A thin wall in the relief, a thirtieth of a pitch thick, which the
//   run-out stops short of.
// - A clear end with material beyond the crest past it (a wider bore
//   above the thread, narrower than the major diameter): the grooves run
//   out by the whole pitch into it, as before, and not with flat ends.
// - A modelled taper pipe thread whose small end runs out into a relief
//   with a floor past it: the floor whole, the profile's exact volume.
// - A shell thinner than the thread is deep following an external thread
//   that ends at a relief above a shoulder: the shoulder's inside hollow
//   up to its wall.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/thread.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kTan30 = 0.57735026918962576451;
constexpr double kH = 0.8660254037844386; // H / P
// The thread's feature, its faces named <kThread>:thread(...).
const char* const kThread = "F9";

struct Diameters {
  double major;
  double minor;
  double pitch;
};

// The basic profile of a size (ISO 68-1).
Diameters basic(double d, double pitch) { return {d, d - 1.25 * kH * pitch, d - 0.75 * kH * pitch}; }

// The material of the thread's teeth per millimetre between the minor and
// the major diameters, integrated exactly (as test_thread.cpp's).
double teeth_per_mm(double pitch, const Diameters& d, bool internal) {
  const double rp = d.pitch / 2.0;
  const double a = d.minor / 2.0;
  const double b = d.major / 2.0;
  const double c1 = internal ? 2.0 * kTan30 : -2.0 * kTan30;
  const double c0 = pitch / 2.0 - c1 * rp;
  const auto integral = [&](double r) { return c0 * r * r / 2.0 + c1 * r * r * r / 3.0; };
  return 2.0 * kPi / pitch * (integral(b) - integral(a));
}

// An external thread's section per millimetre: the core and the teeth.
double bolt_per_mm(double pitch, const Diameters& d) {
  return kPi * d.minor * d.minor / 4.0 + teeth_per_mm(pitch, d, false);
}

// What an internal thread takes from a solid per millimetre: everything
// inside the major diameter but the teeth.
double nut_hole_per_mm(double pitch, const Diameters& d) {
  return kPi * d.major * d.major / 4.0 - teeth_per_mm(pitch, d, true);
}

// A cylinder about the Z axis from z0 to z1, its faces <feature>:side0,
// bottom and top.
ShapePtr cylinder(const std::string& feature, double radius, double z0, double z1) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = gp_Pnt(0.0, 0.0, z0);
  spec.a = radius;
  spec.c = z1 - z0;
  return primitive(spec);
}

ShapePtr combined(BooleanOp op, const ShapePtr& body, const ShapePtr& tool) {
  const BooleanResult result = boolean(op, {body.get()}, *tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.at(0).shape;
}

// The name of the body's face on the cylinder of `radius` about the Z
// axis.
std::string face_on(const Shape& body, double radius) {
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - radius) < 1e-6 &&
        !body.face_names(f).empty()) {
      return body.face_names(f).front();
    }
  }
  CHECK(false);
  return {};
}

ThreadSpec thread_on(const std::string& face, double pitch, const Diameters& d, bool flat) {
  ThreadSpec spec;
  spec.feature = kThread;
  spec.faces = {face};
  spec.pitch = pitch;
  spec.major = d.major;
  spec.minor = d.minor;
  spec.pitch_diameter = d.pitch;
  spec.flat_ends = flat;
  return spec;
}

bool inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

gp_Pnt polar(double r, double degrees, double z) {
  const double a = degrees * kPi / 180.0;
  return gp_Pnt(r * std::cos(a), r * std::sin(a), z);
}

// How far along Z the thread's faces reach: the lowest and the highest
// point of the faces named <kThread>:thread(...).
struct Reach {
  double low = 1e9;
  double high = -1e9;
  int faces = 0;
};

Reach thread_reach(const Shape& body) {
  const std::string prefix = std::string(kThread) + ":thread(";
  Reach reach;
  for (int f = 0; f < body.face_count(); ++f) {
    const auto& names = body.face_names(f);
    if (std::none_of(names.begin(), names.end(),
                     [&](const std::string& name) { return name.compare(0, prefix.size(), prefix) == 0; })) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::AddOptimal(body.face(f), box, false, false);
    if (box.IsVoid()) {
      continue;
    }
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    reach.low = std::min(reach.low, z0);
    reach.high = std::max(reach.high, z1);
    ++reach.faces;
  }
  return reach;
}

// How many of `count` points round the axis at radius `r` and height `z`
// the body has lost.
int cut_round(const Shape& before, const Shape& after, double r, double z, int count) {
  int cut = 0;
  for (int k = 0; k < count; ++k) {
    const gp_Pnt p = polar(r, 360.0 * k / count, z);
    if (inside(before, p) && !inside(after, p)) {
      ++cut;
    }
  }
  return cut;
}

// The reported bore (GitHub #1581): a Ø90 stock 20 high, a Ø66.376 bore
// from its bottom to z = 7.5, a Ø68.4 relief `widths` pitches wide below
// the floor, M68x1.5 in the bore.
constexpr double kBorePitch = 1.5;
constexpr double kBoreRadius = 66.376 / 2.0;
constexpr double kFloor = 7.5;
constexpr double kReliefRadius = 68.4 / 2.0;

ShapePtr relieved_bore(double width) {
  ShapePtr body = cylinder("F1", 45.0, 0.0, 20.0);
  body = combined(BooleanOp::Cut, body, cylinder("F2", kBoreRadius, -1.0, kFloor));
  return combined(BooleanOp::Cut, body, cylinder("F3", kReliefRadius, kFloor - width, kFloor));
}

void check_bore(double widths, bool flat) {
  const Diameters m68 = basic(68.0, kBorePitch);
  const double width = widths * kBorePitch;
  const double end = kFloor - width;
  const ShapePtr body = relieved_bore(width);
  const ShapePtr threaded = modeled_thread(*body, thread_on(face_on(*body, kBoreRadius), kBorePitch, m68, flat));
  CHECK(BRepCheck_Analyzer(threaded->occt()).IsValid());
  const Reach reach = thread_reach(*threaded);
  std::printf("bore, relief %.1f P%s: the thread's faces reach z = %.4f (the floor at %.1f)\n", widths,
              flat ? ", flat ends" : "", reach.high, kFloor);
  CHECK(reach.faces > 0);
  // No face of the thread above the floor; nothing of it in the relief
  // either, which lies beyond the grooves' reach: up to the bore's end.
  CHECK(reach.high <= kFloor);
  CHECK(std::abs(reach.high - end) < 1e-3);
  // Just above the floor, between the crest and the root, all round.
  for (int k = 0; k < 8; ++k) {
    for (const double r : {33.4, 33.6, 33.8}) {
      CHECK(inside(*threaded, polar(r, 45.0 * k, kFloor + 0.05)));
    }
  }
  // The last turn opens into the relief: a groove at the bore's end.
  const int opened = cut_round(*body, *threaded, m68.pitch / 2.0, end - 0.02, 16);
  CHECK(opened > 0 && opened < 16);
  // The stock less exactly the profile over the bore's threaded length.
  // (A cut 0.15 mm into the floor, the 0.9-pitch relief's before, took
  // some 13 mm3, five times the tolerance.)
  const double profile = end * (nut_hole_per_mm(kBorePitch, m68) - kPi * kBoreRadius * kBoreRadius);
  CHECK_NEAR_TOL(volume(*threaded), volume(*body) - profile, 2e-5);
}

void test_reported_bore() {
  // (A quarter of a pitch and less: the end was not run out; a pitch and
  // more: the run-out ended in the relief. Both as before.)
  for (const double widths : {0.1, 0.2, 0.3, 0.6, 0.9, 1.1}) {
    check_bore(widths, false);
  }
  for (const double widths : {0.3, 0.6, 0.9}) {
    check_bore(widths, true);
  }
}

// The reported shaft: M10x1.5 on a Ø10 shaft 20 long above a Ø20 shoulder
// whose top is at z = 10, a Ø7.8 relief `widths` pitches wide above it.
void check_shaft(double widths, bool flat) {
  const double pitch = 1.5;
  const Diameters m10 = basic(10.0, pitch);
  const double width = widths * pitch;
  ShapePtr body = cylinder("F1", 10.0, 0.0, 10.0);
  body = combined(BooleanOp::Join, body, cylinder("F2", 3.9, 5.0, 29.0));
  body = combined(BooleanOp::Join, body, cylinder("F3", 5.0, 10.0 + width, 30.0));
  const ShapePtr threaded = modeled_thread(*body, thread_on(face_on(*body, 5.0), pitch, m10, flat));
  CHECK(BRepCheck_Analyzer(threaded->occt()).IsValid());
  const Reach reach = thread_reach(*threaded);
  std::printf("shaft, relief %.1f P%s: the thread's faces reach down to z = %.4f (the shoulder at 10)\n",
              widths, flat ? ", flat ends" : "", reach.low);
  CHECK(reach.faces > 0);
  CHECK(reach.low >= 10.0);
  CHECK(std::abs(reach.low - (10.0 + width)) < 1e-3);
  // Just below the shoulder's top, between the root and the crest.
  for (int k = 0; k < 8; ++k) {
    for (const double r : {4.3, 4.6, 4.9}) {
      CHECK(inside(*threaded, polar(r, 45.0 * k, 9.95)));
    }
  }
  // The shaft less exactly the profile over its threaded length (the top's
  // run-out cuts nothing, nor the one into the relief, inside the root).
  const double profile = (20.0 - width) * (kPi * 25.0 - bolt_per_mm(pitch, m10));
  CHECK_NEAR_TOL(volume(*threaded), volume(*body) - profile, 2e-5);
}

void test_reported_shaft() {
  for (const double widths : {0.2, 0.6, 1.1}) {
    check_shaft(widths, false);
    check_shaft(widths, true);
  }
}

void test_thin_wall_in_the_relief() {
  // The bore with a relief 0.9 pitches wide, and in it, 0.4 pitches past
  // the bore's end, a ring a thirtieth of a pitch thick from radius 33 out
  // into the relief's wall: the run-out stops short of it, which points a
  // twentieth of a pitch apart could miss.
  const Diameters m68 = basic(68.0, kBorePitch);
  const double end = kFloor - 0.9 * kBorePitch;
  const double ring_low = end + 0.4 * kBorePitch;
  const double ring_high = ring_low + kBorePitch / 30.0;
  ShapePtr body = relieved_bore(0.9 * kBorePitch);
  body = combined(BooleanOp::Join, body, cylinder("F4", 34.5, ring_low, ring_high));
  body = combined(BooleanOp::Cut, body, cylinder("F5", 33.0, ring_low - 0.1, ring_high + 0.1));
  const ShapePtr threaded = modeled_thread(*body, thread_on(face_on(*body, kBoreRadius), kBorePitch, m68, false));
  CHECK(BRepCheck_Analyzer(threaded->occt()).IsValid());
  const double middle = 0.5 * (ring_low + ring_high);
  for (int k = 0; k < 16; ++k) {
    for (const double r : {33.3, 33.6, 33.9}) {
      CHECK(inside(*threaded, polar(r, 22.5 * k, middle)));
    }
  }
  CHECK(thread_reach(*threaded).high <= ring_low);
}

void test_clear_end_runs_out_a_pitch() {
  // The bore threaded up to z = 6.6, a Ø67.6 bore above it through the
  // stock's top: past the end, nothing within the crest, and the wider
  // bore's wall between its radius 33.8 and the major radius 34. The
  // grooves run out a whole pitch into that wall (to z = 8.1), as before;
  // with flat ends, not at all.
  const Diameters m68 = basic(68.0, kBorePitch);
  const double end = 6.6;
  ShapePtr body = cylinder("F1", 45.0, 0.0, 20.0);
  body = combined(BooleanOp::Cut, body, cylinder("F2", kBoreRadius, -1.0, end));
  body = combined(BooleanOp::Cut, body, cylinder("F3", 33.8, end, 21.0));
  const std::string face = face_on(*body, kBoreRadius);
  const ShapePtr run = modeled_thread(*body, thread_on(face, kBorePitch, m68, false));
  const ShapePtr flat = modeled_thread(*body, thread_on(face, kBorePitch, m68, true));
  CHECK(BRepCheck_Analyzer(run->occt()).IsValid());
  CHECK(BRepCheck_Analyzer(flat->occt()).IsValid());
  // 0.9 pitches past the end, in the wall beyond the crest: cut where a
  // groove passes; 1.2 pitches past it, not at all.
  CHECK(cut_round(*body, *run, 33.95, end + 0.9 * kBorePitch, 16) > 0);
  CHECK(cut_round(*body, *run, 33.95, end + 1.2 * kBorePitch, 16) == 0);
  CHECK(cut_round(*body, *flat, 33.95, end + 0.9 * kBorePitch, 16) == 0);
  CHECK(thread_reach(*run).high > end + 0.9 * kBorePitch);
}

void test_taper_pipe_thread_into_a_relief() {
  // A modelled 1/2-14 taper pipe thread (as test_thread.cpp's) in a Ø16
  // bore through a stock from z = 0 to 10 (its large end at the top), a
  // Ø24 relief 0.5 deep below the stock's bottom (0.28 pitches) and a
  // floor at z = -0.5: the small end is free by the checks a twentieth and
  // a quarter of a pitch past it, and its crest cone and grooves ran out a
  // pitch, 1.3 mm into the floor. They now stop short of it.
  constexpr double kInch = 25.4;
  const double pitch = kInch / 14.0;
  const double h = 0.8 * pitch;
  const double e0 = (0.84 - (0.05 * 0.84 + 1.1) / 14.0) * kInch;
  const double e1 = e0 + 0.32 * kInch / 16.0;
  ShapePtr body = cylinder("F1", 20.0, -5.0, 10.0);
  body = combined(BooleanOp::Cut, body, cylinder("F2", 8.0, -0.5, 11.0));
  body = combined(BooleanOp::Cut, body, cylinder("F3", 12.0, -0.5, 0.0));
  ThreadSpec spec = thread_on(face_on(*body, 8.0), pitch, {e1 + h, e1 - h, e1}, false);
  spec.taper = 1.0 / 16.0;
  spec.taper_high_end = true;
  const ShapePtr threaded = modeled_thread(*body, spec);
  CHECK(BRepCheck_Analyzer(threaded->occt()).IsValid());
  // Just below the floor's top, from inside the crest's cone to the root's.
  for (int k = 0; k < 8; ++k) {
    for (const double r : {8.5, 9.2, 9.8}) {
      CHECK(inside(*threaded, polar(r, 45.0 * k, -0.55)));
    }
  }
  CHECK(thread_reach(*threaded).low >= -0.5);
  // What it removes: the nut's hole at the local diameters less the bore,
  // along the taper from the top.
  constexpr int kSteps = 2000;
  double removed = 0.0;
  for (int i = 0; i < kSteps; ++i) {
    const double s = 10.0 * (i + 0.5) / kSteps;
    const double p = e1 - s / 16.0;
    removed += (nut_hole_per_mm(pitch, {p + h, p - h, p}) - kPi * 64.0) * 10.0 / kSteps;
  }
  CHECK_NEAR_TOL(volume(*body) - volume(*threaded), removed, 1e-3);
}

void test_shell_following_a_thread_at_a_relief() {
  // M1x0.25 on a Ø1 shaft from z = 1.15 to 3 above a Ø0.7 relief 0.6
  // pitches wide on a Ø2 shoulder from z = 0 to 1, shelled 0.1 inside: the
  // wall follows the thread, and the shoulder's inside is hollow up to its
  // top's wall, where the grooves (and the wall following them) would have
  // run out a pitch into it.
  const double pitch = 0.25;
  const double wall = 0.1;
  const Diameters m1 = basic(1.0, pitch);
  ShapePtr plain = cylinder("F1", 1.0, 0.0, 1.0);
  plain = combined(BooleanOp::Join, plain, cylinder("F2", 0.35, 0.5, 2.9));
  plain = combined(BooleanOp::Join, plain, cylinder("F3", 0.5, 1.0 + 0.6 * pitch, 3.0));
  ThreadSpec spec = thread_on(face_on(*plain, 0.5), pitch, m1, false);
  spec.feature = "T";
  const ShapePtr threaded = modeled_thread(*plain, spec);
  ShellSpec shell_spec;
  shell_spec.inside = wall;
  const ShapePtr hollow_plain = shell("S", *plain, shell_spec);
  const ShapePtr result = threaded_shell("S", *threaded, *plain, *hollow_plain, spec, wall);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(result->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  for (int k = 0; k < 8; ++k) {
    // The shoulder's inside, below its top's wall.
    CHECK(!inside(*result, polar(0.6, 45.0 * k, 0.85)));
    // Its top's wall.
    CHECK(inside(*result, polar(0.6, 45.0 * k, 0.95)));
    // Hollow out to its side's wall (radius 0.9), past the thread's crest,
    // pitch and wall (0.85), where the void was cut off before
    // (mitcad#4769), and that wall.
    CHECK(!inside(*result, polar(0.875, 45.0 * k, 0.5)));
    CHECK(inside(*result, polar(0.95, 45.0 * k, 0.5)));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(thread_runout_relief) {
  test::guarded("test_reported_bore", test::test_reported_bore);
  test::guarded("test_reported_shaft", test::test_reported_shaft);
  test::guarded("test_thin_wall_in_the_relief", test::test_thin_wall_in_the_relief);
  test::guarded("test_clear_end_runs_out_a_pitch", test::test_clear_end_runs_out_a_pitch);
  test::guarded("test_taper_pipe_thread_into_a_relief", test::test_taper_pipe_thread_into_a_relief);
  test::guarded("test_shell_following_a_thread_at_a_relief", test::test_shell_following_a_thread_at_a_relief);
  if (test::failures == 0) {
    std::puts("test_thread_runout_relief: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
