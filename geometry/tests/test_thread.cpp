// SPDX-License-Identifier: MIT
// Modelled threads: the volume against the profile's exact one (bolts and
// tapped holes, a class's diameters and the basic ones), where the helix
// starts, ends at shoulders and partial lengths, end chamfers, taper pipe
// threads, names, and the speed on a body of thousands of faces; the
// tools of faces far apart built in parallel and applied together
// (mitcad#843) with the result made face by face; a pitch of one's own,
// multi-start threads and the trapezoidal profile (mitcad#893); a shank
// whose end under a serrated head is uneven (mitcad#901); the run-outs
// into a countersink and along the chamfers of a partial thread's ends
// inside its face (mitcad#1300); the 55-degree Whitworth and ISO 7-1
// profile, straight and tapered (mitcad#3606), and the Whitworth profile
// with its crests and roots rounded (mitcad#4160); the grooves running
// into a thread undercut and short of its corner (mitcad#5242), and no fin
// left between the crest and the undercut's transition (mitcad#5586), nor
// a face reaching beyond the crest there (mitcad#5616).

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <exception>
#include <limits>
#include <memory>
#include <set>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GProp_GProps.hxx>
#include <OSD_Chronometer.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Pln.hxx>

#include "../src/face_join.hpp"
#include "../src/history.hpp"
#include "../src/thread_options.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/hole.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/reference.hpp"
#include "mitcad/geometry/thread.hpp"
#include "test_time_scale.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kTan30 = 0.57735026918962576451;
constexpr double kH = 0.8660254037844386; // H / P
constexpr double kCos30 = 0.8660254037844386;

struct Diameters {
  double major;
  double minor;
  double pitch;
};

// The basic profile of a size (ISO 68-1).
Diameters basic(double d, double pitch) { return {d, d - 1.25 * kH * pitch, d - 0.75 * kH * pitch}; }

// M10x1.5 of class 6g and 6H: the middles of the tolerances, as the
// reference models store them.
constexpr Diameters k6g{9.85, 8.141, 8.928};
constexpr Diameters k6H{10.198, 8.526, 9.116};

ThreadSpec spec_of(const std::string& feature, const std::string& face, double pitch, const Diameters& d) {
  ThreadSpec spec;
  spec.feature = feature;
  spec.faces = {face};
  spec.pitch = pitch;
  spec.major = d.major;
  spec.minor = d.minor;
  spec.pitch_diameter = d.pitch;
  return spec;
}

// The material of the thread per millimetre of its length between the
// minor and major diameters: the teeth (an external thread's narrowing
// outwards from P/2 at the pitch diameter, an internal thread's widening)
// swept round the axis, integrated exactly. A flank clearance moves each
// flank `flank` perpendicular to itself into the tooth: the tooth is
// 2 flank / cos 30 narrower at every radius.
double teeth_per_mm(double pitch, const Diameters& d, bool internal, double flank = 0.0) {
  const double rp = d.pitch / 2.0;
  const double a = d.minor / 2.0;
  const double b = d.major / 2.0;
  // width(r) = c0 + c1 r
  const double c1 = internal ? 2.0 * kTan30 : -2.0 * kTan30;
  const double c0 = pitch / 2.0 - c1 * rp - 2.0 * flank / kCos30;
  const auto integral = [&](double r) { return c0 * r * r / 2.0 + c1 * r * r * r / 3.0; };
  return 2.0 * kPi / pitch * (integral(b) - integral(a));
}

// An external thread's section per millimetre: the core and the teeth.
double bolt_per_mm(double pitch, const Diameters& d, double flank = 0.0) {
  return kPi * d.minor * d.minor / 4.0 + teeth_per_mm(pitch, d, false, flank);
}

// What an internal thread takes from a solid per millimetre: everything
// inside the major diameter but the teeth.
double nut_hole_per_mm(double pitch, const Diameters& d, double flank = 0.0) {
  return kPi * d.major * d.major / 4.0 - teeth_per_mm(pitch, d, true, flank);
}

// A profile moved by a radial clearance away from the material: every
// diameter 2 radial larger inside, smaller outside.
Diameters loosened(const Diameters& d, double radial, bool internal) {
  const double shift = internal ? 2.0 * radial : -2.0 * radial;
  return {d.major + shift, d.minor + shift, d.pitch + shift};
}

// The centre of mass, by the analysis library's integrals (OCCT's own
// integration loses precision on faces that run many turns).
gp_Pnt centre(const Shape& shape) { return mass_properties(shape).center; }

bool inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

void test_bolt() {
  // The reference model's bolt: M10x1.5 6g over a 10 mm rod 20 long,
  // whose stored body has 1264.9244 mm3; the exact profile 1264.9649
  // (the stored flanks are fitted splines).
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 5)}, 0, 20);
  const ThreadSpec spec = spec_of("F3", "F2:side(c1)", 1.5, k6g);
  const ShapePtr bolt = modeled_thread(*rod, spec);
  const double exact = 20 * bolt_per_mm(1.5, k6g);
  CHECK_NEAR_TOL(volume(*bolt), exact, 2e-5);
  CHECK_NEAR_TOL(volume(*bolt), 1264.9244242962456, 1e-4);
  CHECK(!bolt->find_faces("F3:thread(F2:side(c1))").empty());
  CHECK(bolt->find_faces("F2:end(r{c1})").size() == 1);
  CHECK(bolt->find_faces("F2:start(r{c1})").size() == 1);
  CHECK(bolt->find_faces("F2:side(c1)").empty());
  CHECK(near(bounding_box(*bolt).max.Z(), 20, 1e-6));
  CHECK(near(bounding_box(*bolt).max.X(), 4.925, 1e-4));

  // Where the helix starts: at angle 0, on the X axis from the face's low
  // end, the groove spans the first half pitch at the pitch diameter.
  const double rp = k6g.pitch / 2.0;
  CHECK(!inside(*bolt, gp_Pnt(rp, 0, 0.375)));
  CHECK(inside(*bolt, gp_Pnt(rp, 0, 1.125)));
  // A quarter turn on (right-hand) the groove has risen a quarter pitch.
  CHECK(!inside(*bolt, gp_Pnt(0, rp, 0.75)));
  CHECK(inside(*bolt, gp_Pnt(0, rp, 1.5)));

  // Turned by an angle: the same volume, the centre of mass turned with it.
  ThreadSpec turned = spec;
  turned.angle = kPi / 2.0;
  const ShapePtr other = modeled_thread(*rod, turned);
  CHECK_NEAR_TOL(volume(*other), volume(*bolt), 1e-6);
  const gp_Pnt a = centre(*bolt);
  const gp_Pnt b = centre(*other);
  CHECK(std::hypot(a.X(), a.Y()) > 1e-3);
  CHECK(std::abs(b.X() + a.Y()) < 1e-4 && std::abs(b.Y() - a.X()) < 1e-4);

  // A left-hand thread has the same volume; the reference model's centre
  // lies where the right-hand one's does.
  ThreadSpec left = spec;
  left.right_handed = false;
  CHECK_NEAR_TOL(volume(*modeled_thread(*rod, left)), exact, 2e-5);
  CHECK(std::abs(a.X() - (-0.00805680684860739)) < 2e-3 && std::abs(a.Y() - 0.004548209334390836) < 2e-3);
}

void test_bolt_profiles() {
  // The basic profile: crests on the 10 mm face itself.
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 5)}, 0, 12);
  const Diameters m10 = basic(10, 1.5);
  CHECK_NEAR_TOL(volume(*modeled_thread(*rod, spec_of("F3", "F2:side(c1)", 1.5, m10))), 12 * bolt_per_mm(1.5, m10),
                 2e-5);
  // A rod thinner than the major diameter gets its teeth added up to it.
  const ShapePtr thin = extrude("F2", {circle(1, 0, 0, 4.7)}, 0, 12);
  const ShapePtr added = modeled_thread(*thin, spec_of("F3", "F2:side(c1)", 1.5, k6g));
  CHECK_NEAR_TOL(volume(*added), 12 * bolt_per_mm(1.5, k6g), 2e-5);
  CHECK(near(bounding_box(*added).max.X(), 4.925, 1e-4));
  // M6x1 and a Unified 1/4-20 (6.35 mm, 20 threads per inch) basic.
  const ShapePtr m6 = extrude("F2", {circle(1, 0, 0, 3)}, 0, 6);
  CHECK_NEAR_TOL(volume(*modeled_thread(*m6, spec_of("F3", "F2:side(c1)", 1.0, basic(6, 1.0)))),
                 6 * bolt_per_mm(1.0, basic(6, 1.0)), 2e-5);
  const ShapePtr unc = extrude("F2", {circle(1, 0, 0, 3.175)}, 0, 10);
  const double pitch = 25.4 / 20;
  CHECK_NEAR_TOL(volume(*modeled_thread(*unc, spec_of("F3", "F2:side(c1)", pitch, basic(6.35, pitch)))),
                 10 * bolt_per_mm(pitch, basic(6.35, pitch)), 2e-5);
}

void test_shoulder_and_partial() {
  // A bolt: a 10 mm shank 20 long on a 16 mm head. The thread over the
  // shank stops at the head (no groove into it) and runs out at the tip.
  const ShapePtr head = extrude("F1", {circle(1, 0, 0, 8)}, -6, 0);
  const ShapePtr shank = extrude("F2", {circle(2, 0, 0, 5)}, 0, 20);
  const BooleanResult joined = boolean(BooleanOp::Join, {head.get()}, *shank);
  CHECK(joined.pieces.size() == 1);
  const ShapePtr bolt = joined.pieces.at(0).shape;
  const ShapePtr threaded = modeled_thread(*bolt, spec_of("F3", "F2:side(c2)", 1.5, k6g));
  CHECK_NEAR_TOL(volume(*threaded), kPi * 64 * 6 + 20 * bolt_per_mm(1.5, k6g), 2e-5);
  CHECK(near(bounding_box(*threaded).min.Z(), -6, 1e-6));

  // 8 mm of thread 2 mm below the top: the rest of the face stays.
  ThreadSpec partial = spec_of("F3", "F2:side(c2)", 1.5, k6g);
  partial.full_length = false;
  partial.length = 8;
  partial.offset = 2;
  const ShapePtr part = modeled_thread(*bolt, partial);
  CHECK_NEAR_TOL(volume(*part), kPi * 64 * 6 + 12 * kPi * 25 + 8 * bolt_per_mm(1.5, k6g), 2e-5);
  CHECK(!part->find_faces("F2:side(c2)").empty());
  partial.length = 19;
  CHECK(throws_with([&] { modeled_thread(*bolt, partial); }, "does not fit"));
  partial.faces = {"F2:end(r{c2})"};
  CHECK(throws_with([&] { modeled_thread(*bolt, partial); }, "not cylindrical"));
  // Diameters that do not make a profile.
  ThreadSpec wrong = spec_of("F3", "F2:side(c2)", 1.5, {9.85, 8.928, 8.141});
  CHECK(throws_with([&] { modeled_thread(*bolt, wrong); }, "diameters"));
  wrong = spec_of("F3", "F2:side(c2)", 0.5, k6g);
  CHECK(throws_with([&] { modeled_thread(*bolt, wrong); }, "too far apart"));
}

void test_tapped_holes() {
  // M10x1.5 6H through a 20 mm plate: a tap drill bore of 8.5 mm (inside
  // the minor diameter: the crests are cut to it) and a 10 mm bore (outside
  // it: the teeth are added). Both leave the same nut.
  const ShapePtr plate = extrude("F2", {rectangle(1, -15, -15, 30, 30)}, 0, 20);
  const double expected = 30 * 30 * 20 - 20 * nut_hole_per_mm(1.5, k6H);
  for (const double bore : {8.5, 10.0}) {
    const ShapePtr drill = extrude("F3", {circle(5, 0, 0, bore / 2.0)}, -1, 21);
    const BooleanResult drilled = boolean(BooleanOp::Cut, {plate.get()}, *drill);
    CHECK(drilled.pieces.size() == 1);
    const ShapePtr nut = drilled.pieces.at(0).shape;
    const ShapePtr threaded = modeled_thread(*nut, spec_of("F4", "F3:side(c5)", 1.5, k6H));
    CHECK_NEAR_TOL(volume(*threaded), expected, 2e-5);
    CHECK(!threaded->find_faces("F4:thread(F3:side(c5))").empty());
    // The internal thread's tooth spans the first half pitch at angle 0.
    const double rp = k6H.pitch / 2.0;
    CHECK(inside(*threaded, gp_Pnt(rp, 0, 0.375)));
    CHECK(!inside(*threaded, gp_Pnt(rp, 0, 1.125)));
  }

  // The basic M6x1 in a drilled hole through a 6 mm plate: the wall's axis
  // points down, into the material.
  const ShapePtr block = extrude("F2", {rectangle(1, 100, 0, 30, 30)}, 0, 6);
  HoleSpec hole;
  hole.feature = "F4";
  hole.positions = {gp_Ax1(gp_Pnt(115, 15, 6), gp_Dir(0, 0, -1))};
  hole.diameter = basic(6, 1).minor;
  hole.extent = HoleExtent::ThroughAll;
  hole.bodies = {block};
  const BooleanResult drilled = boolean(BooleanOp::Cut, {block.get()}, *hole_tool(hole));
  const ShapePtr nut = drilled.pieces.at(0).shape;
  const ShapePtr in_hole = modeled_thread(*nut, spec_of("F5", "F4:hole0.wall", 1.0, basic(6, 1)));
  CHECK_NEAR_TOL(volume(*in_hole), 30 * 30 * 6 - 6 * nut_hole_per_mm(1.0, basic(6, 1)), 2e-5);

  // A blind hole: the thread stops at the drill point's start.
  const ShapePtr blind_block = extrude("F2", {rectangle(1, 100, 0, 30, 30)}, 0, 20);
  HoleSpec blind = hole;
  blind.positions = {gp_Ax1(gp_Pnt(115, 15, 20), gp_Dir(0, 0, -1))};
  blind.extent = HoleExtent::Distance;
  blind.depth = 12;
  blind.bodies = {blind_block};
  const BooleanResult blind_drilled = boolean(BooleanOp::Cut, {blind_block.get()}, *hole_tool(blind));
  const ShapePtr blind_nut = blind_drilled.pieces.at(0).shape;
  const double before = volume(*blind_nut);
  const ShapePtr blind_threaded = modeled_thread(*blind_nut, spec_of("F5", "F4:hole0.wall", 1.0, basic(6, 1)));
  const double removed = 12 * (nut_hole_per_mm(1.0, basic(6, 1)) - kPi * hole.diameter * hole.diameter / 4.0);
  CHECK_NEAR_TOL(volume(*blind_threaded), before - removed, 2e-5);
}

// Extra clearance on bolts (mitcad#195): the radial one moves the crests
// and roots in, the flank one moves each flank perpendicular to itself;
// the volumes against the exact profile and points either side of the
// moved crests, roots and flanks.
void test_bolt_clearance() {
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 5)}, 0, 12);
  const double rp = k6g.pitch / 2.0;

  // Radial only: 0.2 per side takes 0.4 off every diameter.
  ThreadSpec radial = spec_of("F3", "F2:side(c1)", 1.5, k6g);
  radial.radial_clearance = 0.2;
  const ShapePtr loose = modeled_thread(*rod, radial);
  CHECK_NEAR_TOL(volume(*loose), 12 * bolt_per_mm(1.5, loosened(k6g, 0.2, false)), 2e-5);
  CHECK(near(bounding_box(*loose).max.X(), 4.725, 1e-4));
  CHECK(near(2.0 * bounding_box(*loose).max.X(), k6g.major - 0.4, 1e-4));
  // The crest (the tooth's middle at angle 0 is 1.125 up) and the root (the
  // groove's middle 0.375 up) each 0.2 further in.
  CHECK(inside(*loose, gp_Pnt(4.725 - 0.01, 0, 1.125)));
  CHECK(!inside(*loose, gp_Pnt(4.725 + 0.01, 0, 1.125)));
  const double root = k6g.minor / 2.0 - 0.2;
  CHECK(inside(*loose, gp_Pnt(root - 0.01, 0, 0.375)));
  CHECK(!inside(*loose, gp_Pnt(root + 0.01, 0, 0.375)));

  // Flank only: the crests keep their radius; each flank moves 0.05 / cos 30
  // along the axis, the groove at the pitch diameter spanning
  // [-relief, 0.75 + relief] instead of [0, 0.75], every pitch.
  const double flank = 0.05;
  const double relief = flank / kCos30;
  ThreadSpec thin = spec_of("F3", "F2:side(c1)", 1.5, k6g);
  thin.flank_clearance = flank;
  const ShapePtr relieved = modeled_thread(*rod, thin);
  CHECK_NEAR_TOL(volume(*relieved), 12 * bolt_per_mm(1.5, k6g, flank), 2e-5);
  CHECK(near(bounding_box(*relieved).max.X(), 4.925, 1e-4));
  for (const double turn : {0.0, 1.5, 3.0}) {
    CHECK(!inside(*relieved, gp_Pnt(rp, 0, turn + 0.75 + 0.9 * relief)));
    CHECK(inside(*relieved, gp_Pnt(rp, 0, turn + 0.75 + 1.1 * relief)));
    CHECK(!inside(*relieved, gp_Pnt(rp, 0, turn + 1.5 - 0.9 * relief)));
    CHECK(inside(*relieved, gp_Pnt(rp, 0, turn + 1.5 - 1.1 * relief)));
  }
  // The flank keeps its angle: 0.2 further out it lies 0.2 tan 30 further
  // along, moved by the same relief.
  const double out = rp + 0.2;
  const double edge = 0.75 + 0.2 * kTan30 + relief;
  CHECK(!inside(*relieved, gp_Pnt(out, 0, edge - 0.1 * relief)));
  CHECK(inside(*relieved, gp_Pnt(out, 0, edge + 0.1 * relief)));

  // Both, on a left-hand thread 8 long 2 below the top: the profile is
  // moved in and then relieved, the rest of the face stays.
  ThreadSpec both = spec_of("F3", "F2:side(c1)", 1.5, k6g);
  both.radial_clearance = 0.2;
  both.flank_clearance = flank;
  both.right_handed = false;
  both.full_length = false;
  both.length = 8;
  both.offset = 2;
  const ShapePtr part = modeled_thread(*rod, both);
  CHECK_NEAR_TOL(volume(*part), 4 * kPi * 25 + 8 * bolt_per_mm(1.5, loosened(k6g, 0.2, false), flank), 2e-5);
  CHECK(!part->find_faces("F2:side(c1)").empty());
  CHECK(inside(*part, gp_Pnt(4.99, 0, 1)));
  CHECK(inside(*part, gp_Pnt(4.99, 0, 11)));
  CHECK(!inside(*part, gp_Pnt(4.8, 0, 5.625)));
  CHECK(inside(*part, gp_Pnt(4.725 - 0.01, 0, 5.625)));
  CHECK(!inside(*part, gp_Pnt(4.725 + 0.01, 0, 5.625)));
  const double moved = rp - 0.2;
  CHECK(!inside(*part, gp_Pnt(moved, 0, 5.25 + 0.9 * relief)));
  CHECK(inside(*part, gp_Pnt(moved, 0, 5.25 + 1.1 * relief)));
  // A quarter turn on, the left-hand groove has fallen a quarter pitch
  // (a right-hand one would have risen): the tooth's middle at 5.25.
  CHECK(inside(*part, gp_Pnt(0, moved, 5.25)));
  CHECK(!inside(*part, gp_Pnt(0, moved, 6.0)));

  // Values that leave no thread, and values that are none.
  ThreadSpec wrong = spec_of("F3", "F2:side(c1)", 1.5, k6g);
  wrong.radial_clearance = -0.1;
  CHECK(throws_with([&] { modeled_thread(*rod, wrong); }, "must not be negative"));
  wrong.radial_clearance = 0.0;
  wrong.flank_clearance = std::numeric_limits<double>::quiet_NaN();
  CHECK(throws_with([&] { modeled_thread(*rod, wrong); }, "finite"));
  // The crest of 6g is 0.218 wide: 0.1 per flank takes 0.231 off it.
  wrong.flank_clearance = 0.1;
  CHECK(throws_with([&] { modeled_thread(*rod, wrong); }, "no usable tooth"));
  wrong.flank_clearance = 0.0;
  wrong.radial_clearance = 4.1;
  CHECK(throws_with([&] { modeled_thread(*rod, wrong); }, "no core"));
}

// Extra clearance on tapped holes: the radial one moves the crests and
// roots out, the flank one widens the groove.
void test_hole_clearance() {
  const ShapePtr plate = extrude("F2", {rectangle(1, -15, -15, 30, 30)}, 0, 20);
  const ShapePtr drill = extrude("F3", {circle(5, 0, 0, 4.25)}, -1, 21);
  const BooleanResult drilled = boolean(BooleanOp::Cut, {plate.get()}, *drill);
  CHECK(drilled.pieces.size() == 1);
  const ShapePtr nut = drilled.pieces.at(0).shape;
  const double flank = 0.03;
  const double relief = flank / kCos30;
  ThreadSpec spec = spec_of("F4", "F3:side(c5)", 1.5, k6H);
  spec.radial_clearance = 0.2;
  spec.flank_clearance = flank;
  const ShapePtr threaded = modeled_thread(*nut, spec);
  CHECK_NEAR_TOL(volume(*threaded), 30 * 30 * 20 - 20 * nut_hole_per_mm(1.5, loosened(k6H, 0.2, true), flank),
                 2e-5);
  CHECK(!threaded->find_faces("F4:thread(F3:side(c5))").empty());
  // The tooth at the moved pitch diameter spans [relief, 0.75 - relief].
  const double rp = k6H.pitch / 2.0 + 0.2;
  CHECK(inside(*threaded, gp_Pnt(rp, 0, 2.25 - 1.1 * relief)));
  CHECK(!inside(*threaded, gp_Pnt(rp, 0, 2.25 - 0.9 * relief)));
  CHECK(inside(*threaded, gp_Pnt(rp, 0, 1.5 + 1.1 * relief)));
  CHECK(!inside(*threaded, gp_Pnt(rp, 0, 1.5 + 0.9 * relief)));
  // The crest (the minor diameter, at the tooth's middle) and the root (the
  // major one, at the groove's middle) each 0.2 further out.
  const double crest = k6H.minor / 2.0 + 0.2;
  CHECK(inside(*threaded, gp_Pnt(crest + 0.01, 0, 1.875)));
  CHECK(!inside(*threaded, gp_Pnt(crest - 0.01, 0, 1.875)));
  const double root = k6H.major / 2.0 + 0.2;
  CHECK(!inside(*threaded, gp_Pnt(root - 0.01, 0, 2.625)));
  CHECK(inside(*threaded, gp_Pnt(root + 0.01, 0, 2.625)));
  // The crest of 6H is 0.409 wide: 0.17 per flank takes 0.393 off it.
  ThreadSpec wrong = spec_of("F4", "F3:side(c5)", 1.5, k6H);
  wrong.flank_clearance = 0.17;
  CHECK(throws_with([&] { modeled_thread(*nut, wrong); }, "no usable tooth"));

  // The basic M6x1 in a drilled hole through a 6 mm plate (the wall's axis
  // points down, into the material), as a tapped hole makes it.
  const ShapePtr block = extrude("F2", {rectangle(1, 100, 0, 30, 30)}, 0, 6);
  HoleSpec hole;
  hole.feature = "F4";
  hole.positions = {gp_Ax1(gp_Pnt(115, 15, 6), gp_Dir(0, 0, -1))};
  hole.diameter = basic(6, 1).minor;
  hole.extent = HoleExtent::ThroughAll;
  hole.bodies = {block};
  const BooleanResult holed = boolean(BooleanOp::Cut, {block.get()}, *hole_tool(hole));
  ThreadSpec tapped = spec_of("F5", "F4:hole0.wall", 1.0, basic(6, 1));
  tapped.radial_clearance = 0.15;
  tapped.flank_clearance = 0.02;
  const ShapePtr in_hole = modeled_thread(*holed.pieces.at(0).shape, tapped);
  CHECK_NEAR_TOL(volume(*in_hole), 30 * 30 * 6 - 6 * nut_hole_per_mm(1.0, loosened(basic(6, 1), 0.15, true), 0.02),
                 2e-5);
}

// End chamfers (mitcad#304). The material a chamfer takes off a thread is
// exact: at a radius r the cone cuts u(r) deep into the material, and over
// a whole turn the thread's material at that radius is the tooth's width
// over the pitch (the helix sweeps every phase), so the cut is the
// integral of 2 pi r u(r) times that fraction, piecewise a cubic in r
// (Simpson's rule is exact for it).
template <class F>
double integral(const F& f, double a, double b) {
  if (b <= a) {
    return 0.0;
  }
  const int n = 64;
  const double h = (b - a) / n;
  double sum = f(a) + f(b);
  for (int i = 1; i < n; ++i) {
    sum += f(a + i * h) * (i % 2 == 1 ? 4.0 : 2.0);
  }
  return sum * h / 3.0;
}

// The fraction of an external (or internal) thread's material at radius r:
// the core inside the minor diameter (outside the major one), the teeth
// between them, nothing beyond the crest.
double material_fraction(double pitch, const Diameters& d, bool internal, double r) {
  const double a = d.minor / 2.0;
  const double b = d.major / 2.0;
  if (r <= a) {
    return internal ? 0.0 : 1.0;
  }
  if (r >= b) {
    return internal ? 1.0 : 0.0;
  }
  const double c1 = internal ? 2.0 * kTan30 : -2.0 * kTan30;
  const double c0 = pitch / 2.0 - c1 * d.pitch / 2.0;
  return (c0 + c1 * r) / pitch;
}

// What one end chamfer of diameter `diameter` at `angle` to the axis takes
// off a thread (`threaded`) or off a plain face of `radius`.
double chamfer_cut(double pitch, const Diameters& d, bool internal, double diameter, double angle, bool threaded,
                   double radius = 0.0) {
  const double rc = diameter / 2.0;
  const double slope = std::tan(angle);
  const auto fraction = [&](double r) {
    if (threaded) {
      return material_fraction(pitch, d, internal, r);
    }
    return internal ? (r >= radius ? 1.0 : 0.0) : (r <= radius ? 1.0 : 0.0);
  };
  const auto cut = [&](double r) {
    const double u = (internal ? rc - r : r - rc) / slope;
    return 2.0 * kPi * r * u * fraction(r);
  };
  const double a = d.minor / 2.0;
  const double b = d.major / 2.0;
  if (!threaded) {
    return internal ? integral(cut, radius, rc) : integral(cut, rc, radius);
  }
  // Split where the fraction changes its formula.
  if (internal) {
    return integral(cut, a, std::min(b, rc)) + integral(cut, b, rc);
  }
  return integral(cut, rc, a) + integral(cut, std::max(a, rc), b);
}

// The smallest face of a shape.
double smallest_face(const Shape& shape) {
  double smallest = std::numeric_limits<double>::max();
  for (int i = 0; i < shape.face_count(); ++i) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(shape.face(i), props);
    smallest = std::min(smallest, props.Mass());
  }
  return smallest;
}

void test_end_chamfers() {
  const double pitch = 1.25;
  const Diameters m8 = basic(8, pitch);
  const double angle = kPi / 4.0;
  // The model's defaults: a tenth of a pitch inside the minor diameter
  // outside, outside the major diameter inside.
  const double d_ext = m8.minor - pitch / 10.0;
  const double d_int = m8.major + pitch / 10.0;

  // An M8 bolt: a shank 16 long on a 14 mm head, both ends asked for. Only
  // the tip is free: the head's end keeps its full thread.
  const ShapePtr head = extrude("F1", {circle(1, 0, 0, 7)}, -5, 0);
  const ShapePtr shank = extrude("F2", {circle(2, 0, 0, 4)}, 0, 16);
  const BooleanResult joined = boolean(BooleanOp::Join, {head.get()}, *shank);
  CHECK(joined.pieces.size() == 1);
  const ShapePtr bolt = joined.pieces.at(0).shape;
  ThreadSpec spec = spec_of("F3", "F2:side(c2)", pitch, m8);
  spec.chamfer = true;
  spec.chamfer_angle = angle;
  spec.chamfer_diameter = d_ext;
  spec.chamfer_ends = {{true, true}};
  const ShapePtr threaded = modeled_thread(*bolt, spec);
  const double plain = kPi * 49 * 5 + 16 * bolt_per_mm(pitch, m8);
  const double cut = chamfer_cut(pitch, m8, false, d_ext, angle, true);
  CHECK(cut > 1.0);
  CHECK_NEAR_TOL(volume(*threaded), plain - cut, 2e-5);
  const int low = static_cast<int>(threaded->find_faces("F3:thread_chamfer_low(F2:side(c2))").size());
  const int high = static_cast<int>(threaded->find_faces("F3:thread_chamfer_high(F2:side(c2))").size());
  CHECK((low == 0) != (high == 0));
  // The cone runs from the chamfer's diameter at the tip; no groove reaches
  // the tip's plane, and the first turn leaves no sliver.
  CHECK(near(bounding_box(*threaded).max.Z(), 16, 1e-6));
  CHECK(inside(*threaded, gp_Pnt(d_ext / 2.0 - 0.01, 0, 16 - 1e-3)));
  CHECK(!inside(*threaded, gp_Pnt(d_ext / 2.0 + 0.01, 0, 16 - 1e-3)));
  CHECK(smallest_face(*threaded) > 1e-4);
  // The input is left as it was.
  CHECK_NEAR_TOL(volume(*bolt), kPi * 49 * 5 + kPi * 16 * 16, 1e-9);

  // An M8 tapped hole through a plate 12 thick: both mouths countersunk to
  // the default diameter at 45 degrees (a 90-degree countersink).
  const ShapePtr plate = extrude("F2", {rectangle(1, -15, -15, 30, 30)}, 0, 12);
  const ShapePtr drill = extrude("F3", {circle(5, 0, 0, m8.minor / 2.0)}, -1, 13);
  const BooleanResult drilled = boolean(BooleanOp::Cut, {plate.get()}, *drill);
  CHECK(drilled.pieces.size() == 1);
  const ShapePtr nut = drilled.pieces.at(0).shape;
  ThreadSpec tapped = spec_of("F4", "F3:side(c5)", pitch, m8);
  tapped.chamfer = true;
  tapped.chamfer_angle = angle;
  tapped.chamfer_diameter = d_int;
  tapped.chamfer_ends = {{true, true}};
  const ShapePtr countersunk = modeled_thread(*nut, tapped);
  const double sink = chamfer_cut(pitch, m8, true, d_int, angle, true);
  CHECK(sink > 1.0);
  CHECK_NEAR_TOL(volume(*countersunk), 30 * 30 * 12 - 12 * nut_hole_per_mm(pitch, m8) - 2 * sink, 2e-5);
  CHECK(!countersunk->find_faces("F4:thread_chamfer_low(F3:side(c5))").empty());
  CHECK(!countersunk->find_faces("F4:thread_chamfer_high(F3:side(c5))").empty());
  CHECK(!inside(*countersunk, gp_Pnt(d_int / 2.0 - 0.01, 0, 12 - 1e-3)));
  CHECK(inside(*countersunk, gp_Pnt(d_int / 2.0 + 0.01, 0, 12 - 1e-3)));
  CHECK(smallest_face(*countersunk) > 1e-4);
  // Only the end asked for.
  tapped.chamfer_ends = {{true, false}};
  const ShapePtr one = modeled_thread(*nut, tapped);
  CHECK_NEAR_TOL(volume(*one), 30 * 30 * 12 - 12 * nut_hole_per_mm(pitch, m8) - sink, 2e-5);
  CHECK(one->find_faces("F4:thread_chamfer_high(F3:side(c5))").empty());

  // Cosmetic: the same cones on the plain faces, no profile.
  ThreadSpec cosmetic = spec;
  cosmetic.groove = false;
  const ShapePtr chamfered = modeled_thread(*bolt, cosmetic);
  CHECK_NEAR_TOL(volume(*chamfered),
                 kPi * 49 * 5 + kPi * 16 * 16 - chamfer_cut(pitch, m8, false, d_ext, angle, false, 4.0), 1e-6);
  CHECK(chamfered->find_faces("F3:thread(F2:side(c2))").empty());
  CHECK(!chamfered->find_faces("F2:side(c2)").empty());
  ThreadSpec cosmetic_hole = tapped;
  cosmetic_hole.groove = false;
  cosmetic_hole.chamfer_ends = {{true, true}};
  const ShapePtr sunk = modeled_thread(*nut, cosmetic_hole);
  CHECK_NEAR_TOL(volume(*sunk),
                 volume(*nut) - 2 * chamfer_cut(pitch, m8, true, d_int, angle, false, m8.minor / 2.0), 1e-6);

  // A partial thread: an end inside the face gets no chamfer.
  ThreadSpec partial = spec;
  partial.full_length = false;
  partial.length = 8;
  partial.offset = 2;
  const ShapePtr inner = modeled_thread(*bolt, partial);
  CHECK_NEAR_TOL(volume(*inner), kPi * 49 * 5 + 8 * kPi * 16 + 8 * bolt_per_mm(pitch, m8), 2e-5);

  // Sizes that cut nothing, or more than the thread.
  ThreadSpec wrong = spec;
  wrong.chamfer_diameter = 8.5;
  CHECK(throws_with([&] { modeled_thread(*bolt, wrong); }, "must be smaller"));
  wrong = tapped;
  wrong.chamfer_diameter = 6.0;
  CHECK(throws_with([&] { modeled_thread(*nut, wrong); }, "must be larger"));
  wrong = spec;
  wrong.chamfer_angle = 0.02;
  CHECK(throws_with([&] { modeled_thread(*bolt, wrong); }, "deeper than the thread"));
  wrong.chamfer_angle = kPi / 2.0;
  CHECK(throws_with([&] { modeled_thread(*bolt, wrong); }, "between 0 and 90"));
}

// A rod of a radius from 0 to 20 with a 45-degree chamfer `size` wide at
// its top end (`F4:chamfer(E{F2:end(r{c1})|F2:side(c1)})`).
ShapePtr chamfered_rod(double radius, double size) {
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, radius)}, 0, 20);
  ChamferSpec equal;
  equal.distance = size;
  return chamfer("F4", *rod, {"E{F2:end(r{c1})|F2:side(c1)}"}, equal);
}

void test_sized_chamfered_end() {
  // The bodies stored after a modelled thread on a shaft sized to the
  // major diameter keep a chamfer at its free end on the sized face: the
  // cone moves along the radius with the face, its edge with the face
  // stays, and its end circle shrinks by as much (mitcad#335). Sizing the
  // face and moving the cone by the radial step times cos 45 along its
  // normal (as the .f3d import does) gives the thread on a rod made at the
  // major diameter with the same chamfer.
  const double step = (k6g.major - 10.0) / 2.0;
  const std::string cone = "F4:chamfer(E{F2:end(r{c1})|F2:side(c1)})";
  const ShapePtr rod = chamfered_rod(5.0, 1.5);
  CHECK(faces_named(*rod, cone) == 1);
  const ShapePtr sized = offset_faces("F5", *rod, {"F2:side(c1)"}, step);
  const ShapePtr moved = offset_faces("F6", *sized, {cone}, step * std::sqrt(0.5));
  const ThreadSpec spec = spec_of("F7", "F2:side(c1)", 1.5, k6g);
  const ShapePtr threaded = modeled_thread(*moved, spec);
  const ShapePtr made = modeled_thread(*chamfered_rod(k6g.major / 2.0, 1.5), spec);
  CHECK_NEAR_TOL(volume(*threaded), volume(*made), 1e-7);
  // The cone from the crest at 18.5 to a radius of 4.925 - 1.5 at the end.
  const double end = k6g.major / 2.0 - 1.5;
  CHECK(inside(*threaded, gp_Pnt(end - 0.01, 0, 20 - 1e-3)));
  CHECK(!inside(*threaded, gp_Pnt(end + 0.01, 0, 20 - 1e-3)));
  CHECK(near(bounding_box(*threaded).max.Z(), 20, 1e-6));
  // With the face sized alone the cone stays where it was: 1.92 mm3 more,
  // 0.15 % of the bolt, before the grooves ran out into the cone
  // (mitcad#1300), which takes part of the difference.
  const ShapePtr alone = modeled_thread(*sized, spec);
  CHECK(volume(*alone) - volume(*made) > 0.5);
  // The two moves alone give the rod made at the major diameter.
  CHECK_NEAR_TOL(volume(*moved), volume(*chamfered_rod(k6g.major / 2.0, 1.5)), 1e-9);
}

// A plate with a grid of n x n small holes (some thousands of faces for n
// of 56) with a 10 mm shaft 20 long standing on a pad on it.
ShapePtr perforated(int n) {
  TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-100, -100, -10), 200, 200, 10).Shape();
  if (n > 0) {
    BRep_Builder builder;
    TopoDS_Compound holes;
    builder.MakeCompound(holes);
    for (int i = 0; i < n; ++i) {
      for (int j = 0; j < n; ++j) {
        const double x = -95 + 190.0 * (i + 0.5) / n;
        const double y = -95 + 190.0 * (j + 0.5) / n;
        if (std::abs(x) < 15 && std::abs(y) < 15) {
          continue;
        }
        builder.Add(holes, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, -11), gp_Dir(0, 0, 1)), 1.0, 12).Shape());
      }
    }
    plate = BRepAlgoAPI_Cut(plate, holes).Shape();
  }
  const Shape base(plate);
  const ShapePtr pad = extrude("P", {circle(2, 0, 0, 10)}, 0, 4);
  const BooleanResult padded = boolean(BooleanOp::Join, {&base}, *pad);
  CHECK(padded.pieces.size() == 1);
  const ShapePtr shaft = extrude("S", {circle(1, 0, 0, 5)}, 4, 24);
  const BooleanResult joined = boolean(BooleanOp::Join, {padded.pieces.at(0).shape.get()}, *shaft);
  CHECK(joined.pieces.size() == 1);
  return joined.pieces.at(0).shape;
}

// The CPU time this process has used so far, in milliseconds: user and
// system time of all its threads (the thread's tools are built in
// parallel), as OCCT reads it on each platform.
double process_cpu_ms() {
  double user = 0.0;
  double system = 0.0;
  OSD_Chronometer::GetProcessCPU(user, system);
  return 1000.0 * (user + system);
}

// The middle one of three values.
double median_of_three(std::array<double, 3> values) {
  std::sort(values.begin(), values.end());
  return values[1];
}

void test_large_body() {
  // The thread changes the large body exactly as the plain one, in about
  // the same time: only the faces near the thread take part.
  //
  // The measure (mitcad#4718): the large thread must not cost more than
  // about 4 times the small one (plus a constant 2 s for the work every
  // thread does, times MITCAD_TEST_TIME_SCALE for a slower build). Cost
  // is the CPU time the process spends in the thread, not the wall time:
  // a loaded check machine or node stretches the wall time of whichever
  // of the two runs it happens to fall on, and the ratio of two wall
  // times then fails although neither thread did more work. Both threads
  // are built three times, small and large back to back in each round, and
  // the medians are compared, so that a burst of contention (cores shared
  // with other jobs slow down every instruction, which the CPU time sees
  // too) or the first call's warm-up in one round does not decide it. The
  // wall times are printed beside them.
  using Clock = std::chrono::steady_clock;
  const ShapePtr small = perforated(0);
  const ShapePtr large = perforated(56);
  CHECK(large->face_count() > 3000);
  const ThreadSpec spec = spec_of("T", "S:side(c1)", 1.5, k6g);
  std::array<double, 3> small_cpu{};
  std::array<double, 3> large_cpu{};
  std::array<double, 3> small_wall{};
  std::array<double, 3> large_wall{};
  ShapePtr a;
  ShapePtr b;
  for (std::size_t round = 0; round < 3; ++round) {
    const double c0 = process_cpu_ms();
    const auto t0 = Clock::now();
    a = modeled_thread(*small, spec);
    const double c1 = process_cpu_ms();
    const auto t1 = Clock::now();
    b = modeled_thread(*large, spec);
    const double c2 = process_cpu_ms();
    const auto t2 = Clock::now();
    small_cpu[round] = c1 - c0;
    large_cpu[round] = c2 - c1;
    small_wall[round] = std::chrono::duration<double, std::milli>(t1 - t0).count();
    large_wall[round] = std::chrono::duration<double, std::milli>(t2 - t1).count();
  }
  CHECK(a && b);
  CHECK_NEAR_TOL(volume(*small) - volume(*a), volume(*large) - volume(*b), 1e-5);
  CHECK(b->face_count() - large->face_count() == a->face_count() - small->face_count());
  CHECK(!b->find_faces("T:thread(S:side(c1))").empty());
  const double small_ms = median_of_three(small_cpu);
  const double large_ms = median_of_three(large_cpu);
  const double allowance_ms = mitcad::test_time::limit(2000.0);
  std::printf("thread: %d faces in %.0f ms CPU (%.0f ms wall), %d faces in %.0f ms CPU (%.0f ms wall); "
              "medians of 3, limit %.0f ms CPU\n",
              small->face_count(), small_ms, median_of_three(small_wall), large->face_count(), large_ms,
              median_of_three(large_wall), 4.0 * small_ms + allowance_ms);
  CHECK(large_ms < 4.0 * small_ms + allowance_ms);
}
// A piece of a thread, by its number (`#k` after the thread's name), and a
// point on it.
struct NumberedPiece {
  const char* number;
  double x;
  double y;
  double z;
};

// The largest tolerance of the shape's vertices and edges.
double max_tolerance(const Shape& shape) {
  double tolerance = 0.0;
  for (TopExp_Explorer v(shape.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
  }
  for (TopExp_Explorer e(shape.occt(), TopAbs_EDGE); e.More(); e.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
  }
  return tolerance;
}

// The 57 pieces of the M10x1.5 thread on the rod of
// test_pieces_on_screw_surfaces_and_legacy_names, right-hand, by their
// numbers along the axis (mitcad#490), with a point on each.
const std::vector<NumberedPiece> kRightHandPieces = {
    {"#57", 4.283936773, 1.370270339, 0.054420733},
    {"#58", 3.876997309, -1.240105686, 0.399027853},
    {"#59", -4.179411981, -2.605406013, 0.616920758},
    {"#60", 1.016436963, -4.381393724, 0.448906333},
    {"#61", 0.000000000, -4.497750051, 1.105514399},
    {"#62", -0.000000000, -4.070500000, 1.500000000},
    {"#63", -4.925000000, 0.000000000, 1.874999998},
    {"#64", 0.000000000, -4.497750051, 1.894485601},
    {"#65", 0.000000000, -4.497750051, 2.605514399},
    {"#66", -0.000000000, -4.070500000, 3.000000000},
    {"#67", -4.925000000, 0.000000000, 3.374999998},
    {"#68", 0.000000000, -4.497750051, 3.394485601},
    {"#69", -0.000000000, -4.497750051, 4.105514399},
    {"#70", -0.000000000, -4.070500000, 4.500000000},
    {"#71", -4.925000000, 0.000000000, 4.874999998},
    {"#72", -0.000000000, -4.497750051, 4.894485601},
    {"#73", 0.000000000, -4.497750051, 5.605514399},
    {"#74", -0.000000000, -4.070500000, 6.000000000},
    {"#75", -4.925000000, 0.000000000, 6.374999998},
    {"#76", 0.000000000, -4.497750051, 6.394485601},
    {"#77", -0.000000000, -4.497750051, 7.105514399},
    {"#78", -0.000000000, -4.070500000, 7.500000000},
    {"#79", -4.925000000, 0.000000000, 7.874999998},
    {"#80", -0.000000000, -4.497750051, 7.894485601},
    {"#81", 0.000000000, -4.497750051, 8.605514399},
    {"#82", -0.000000000, -4.070500000, 9.000000000},
    {"#83", -4.925000000, 0.000000000, 9.374999998},
    {"#84", 0.000000000, -4.497750051, 9.394485601},
    {"#85", 0.000000000, -4.497750051, 10.105514399},
    {"#86", -0.000000000, -4.070500000, 10.500000000},
    {"#87", -4.925000000, 0.000000000, 10.874999998},
    {"#88", 0.000000000, -4.497750051, 10.894485601},
    {"#89", -0.000000000, -4.497750051, 11.605514399},
    {"#90", -0.000000000, -4.070500000, 12.000000000},
    {"#91", -4.925000000, 0.000000000, 12.374999998},
    {"#92", -0.000000000, -4.497750051, 12.394485601},
    {"#93", 0.000000000, -4.497750051, 13.105514399},
    {"#94", -0.000000000, -4.070500000, 13.500000000},
    {"#95", -4.925000000, 0.000000000, 13.874999998},
    {"#96", 0.000000000, -4.497750051, 13.894485601},
    {"#97", 0.000000000, -4.497750051, 14.605514399},
    {"#98", -0.000000000, -4.070500000, 15.000000000},
    {"#99", -4.925000000, 0.000000000, 15.374999998},
    {"#100", 0.000000000, -4.497750051, 15.394485601},
    {"#101", -0.000000000, -4.497750051, 16.105514399},
    {"#102", -0.000000000, -4.070500000, 16.500000000},
    {"#103", -4.925000000, 0.000000000, 16.874999998},
    {"#104", -0.000000000, -4.497750051, 16.894485601},
    {"#105", -0.000000000, -4.497750051, 17.605514399},
    {"#106", -0.000000000, -4.070500000, 18.000000000},
    {"#107", -4.925000000, 0.000000000, 18.374999998},
    {"#108", -0.000000000, -4.497750051, 18.394485601},
    {"#109", -0.000000000, -4.497750051, 19.105514399},
    {"#110", -0.864535662, -3.977630996, 19.301093665},
    {"#111", -2.316774659, 4.346053403, 19.562737102},
    {"#112", -3.328657291, -3.024862926, 19.695579269},
    {"#113", -3.052319047, 3.423011597, 19.978268946},
};

// The same rod's left-hand thread.
const std::vector<NumberedPiece> kLeftHandPieces = {
    {"#57", -4.490574524, -0.931880037, 0.021731054},
    {"#58", 0.955279491, -4.395133236, 0.304420732},
    {"#59", -4.179412411, 2.605405323, 0.548374005},
    {"#60", 3.012461658, -2.737525344, 0.698906335},
    {"#61", 3.895165804, -2.248875026, 0.894485601},
    {"#62", 3.895165805, -2.248875026, 1.605514398},
    {"#63", -4.925000000, 0.000000000, 1.875000000},
    {"#64", 3.525156406, -2.035250000, 2.000000000},
    {"#65", 3.895165804, -2.248875026, 2.394485601},
    {"#66", 3.895165805, -2.248875026, 3.105514398},
    {"#67", -4.925000000, 0.000000000, 3.375000000},
    {"#68", 3.525156406, -2.035250000, 3.500000000},
    {"#69", 3.895165804, -2.248875026, 3.894485601},
    {"#70", 3.895165805, -2.248875026, 4.605514398},
    {"#71", -4.925000000, 0.000000000, 4.875000000},
    {"#72", 3.525156406, -2.035250000, 5.000000000},
    {"#73", 3.895165804, -2.248875026, 5.394485601},
    {"#74", 3.895165805, -2.248875026, 6.105514398},
    {"#75", -4.925000000, 0.000000000, 6.375000000},
    {"#76", 3.525156406, -2.035250000, 6.500000000},
    {"#77", 3.895165804, -2.248875026, 6.894485601},
    {"#78", 3.895165805, -2.248875026, 7.605514398},
    {"#79", -4.925000000, 0.000000000, 7.875000000},
    {"#80", 3.525156406, -2.035250000, 8.000000000},
    {"#81", 3.895165804, -2.248875026, 8.394485601},
    {"#82", 3.895165805, -2.248875026, 9.105514398},
    {"#83", -4.925000000, 0.000000000, 9.375000000},
    {"#84", 3.525156406, -2.035250000, 9.500000000},
    {"#85", 3.895165804, -2.248875026, 9.894485601},
    {"#86", 3.895165805, -2.248875026, 10.605514398},
    {"#87", -4.925000000, 0.000000000, 10.875000000},
    {"#88", 3.525156406, -2.035250000, 11.000000000},
    {"#89", 3.895165811, -2.248875030, 11.394485606},
    {"#90", 3.895165805, -2.248875026, 12.105514398},
    {"#91", -4.925000000, 0.000000000, 12.375000000},
    {"#92", 3.525156406, -2.035250000, 12.500000000},
    {"#93", 3.895165804, -2.248875026, 12.894485601},
    {"#94", 3.895165805, -2.248875026, 13.605514398},
    {"#95", -4.925000000, 0.000000000, 13.875000000},
    {"#96", 3.525156406, -2.035250000, 14.000000000},
    {"#97", 3.895165804, -2.248875026, 14.394485601},
    {"#98", 3.895165805, -2.248875026, 15.105514398},
    {"#99", -4.925000000, 0.000000000, 15.375000000},
    {"#100", 3.525156406, -2.035250000, 15.500000000},
    {"#101", 3.895165811, -2.248875030, 15.894485606},
    {"#102", 3.895165805, -2.248875026, 16.605514398},
    {"#103", -4.925000000, 0.000000000, 16.875000000},
    {"#104", 3.525156406, -2.035250000, 17.000000000},
    {"#105", 3.895165804, -2.248875026, 17.394485601},
    {"#106", 3.895165805, -2.248875026, 18.105514398},
    {"#107", -4.925000000, 0.000000000, 18.375000000},
    {"#108", 3.525156406, -2.035250000, 18.500000000},
    {"#109", 3.895165804, -2.248875026, 18.894485601},
    {"#110", 4.302616752, -1.310436631, 19.551093667},
    {"#111", -2.316773942, -4.346053785, 19.508079244},
    {"#112", 3.012461682, 2.737525317, 19.600972147},
    {"#113", 0.955279462, 4.395133243, 19.945579267},
};

// A name the pieces had before mitcad#490 (taken from a build of that
// time, on Linux, with a point on the piece), and whether it still names
// that piece: the pieces whose number was the same on every platform keep
// it, the pieces of whole turns, whose numbers the rounding noise of their
// centres on the axis decided, lose it.
struct LegacyPiece {
  const char* number;
  double x;
  double y;
  double z;
  bool kept;
};

void test_pieces_on_screw_surfaces_and_legacy_names() {
  // The thread's pieces, a crest, two flanks and a root a turn, are put on
  // the exact screw surfaces of the groove's section (mitcad#343), each
  // flank's pieces on one surface, where they were sweeps of their own.
  // They are numbered by their places along the axis, from the pieces'
  // count on, the same on every platform (mitcad#490): each number names
  // the piece that holds its point (taken on Linux), and only it. The
  // numbers of the order before that hold where they held on every
  // platform; references to the others find no face, so that they are
  // reported rather than moved to another turn.
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 5)}, 0, 20);
  ThreadSpec spec = spec_of("F3", "F2:side(c1)", 1.5, k6g);
  const std::string thread = "F3:thread(F2:side(c1))";
  const auto distance_to = [](double x, double y, double z, const TopoDS_Shape& face) {
    const TopoDS_Vertex at = BRepBuilderAPI_MakeVertex(gp_Pnt(x, y, z));
    BRepExtrema_DistShapeShape between(at, face);
    return between.IsDone() ? between.Value() : 1.0;
  };
  // (Whether the name finds one face, the one with the point on it.)
  const auto holds = [&](const Shape& threaded, const char* number, double x, double y, double z) {
    const std::vector<int> faces = threaded.find_faces(thread + number);
    if (faces.size() != 1) {
      std::printf("  %s%s names %zu faces\n", thread.c_str(), number, faces.size());
      return false;
    }
    const double distance = distance_to(x, y, z, threaded.face(faces.front()));
    if (distance >= 2e-4) {
      std::printf("  %s%s is %g from its point\n", thread.c_str(), number, distance);
      return false;
    }
    return true;
  };
  const auto check_pieces = [&](const Shape& threaded, const std::vector<NumberedPiece>& pieces,
                                const std::vector<LegacyPiece>& legacy) {
    CHECK(threaded.find_faces(thread).size() == 57);
    CHECK(pieces.size() == 57);
    for (const NumberedPiece& piece : pieces) {
      CHECK(holds(threaded, piece.number, piece.x, piece.y, piece.z));
    }
    for (const LegacyPiece& piece : legacy) {
      if (piece.kept) {
        CHECK(holds(threaded, piece.number, piece.x, piece.y, piece.z));
      } else {
        CHECK(threaded.find_faces(thread + piece.number).empty());
      }
    }
  };
  const ShapePtr bolt = modeled_thread(*rod, spec);
  check_pieces(*bolt, kRightHandPieces,
               {
                   {"#56", 4.006096174, 2.182098960, 0.062583800, true},
                   {"#55", 4.068958467, -0.112013955, 0.346257715, true},
                   {"#54", 2.735840279, -3.488917118, 0.516242316, true},
                   {"#2", -4.854156205, -0.832341600, 0.370152455, true},
                   {"#18", 2.071030938, -4.064627041, 1.181013414, false},
                   {"#19", 1.847968323, -3.626842013, 1.590328100, false},
                   {"#20", 2.012840691, -3.950422251, 1.969984694, false},
                   {"#6", -4.388207132, 2.235903211, 1.789115846, false},
                   {"#33", 2.071030938, -4.064627041, 8.681013414, false},
                   {"#53", 2.012840691, -3.950422251, 18.469984694, false},
                   {"#17", -4.388207132, 2.235903211, 18.289115846, false},
                   {"#5", 2.071030938, -4.064627041, 19.181013414, true},
                   {"#4", 0.908611370, -3.967794710, 19.531570384, true},
                   {"#1", -2.074516276, -3.918385626, 19.741242409, true},
                   {"#3", -0.884984551, 4.844835121, 19.581867354, true},
                   {"#0", -3.750502502, 2.726913306, 19.999999926, true},
               });
  // The faces put on the exact screw surfaces of the section's edges, the
  // per-turn pieces were approximations of: the shape valid, its tolerances
  // no larger, and its volume and area those of the per-turn thread (taken
  // from a build of that time) within 1e-6, as with the clearances and the
  // end chamfers.
  const auto as_before = [](const Shape& threaded, double volume, double area) {
    CHECK(BRepCheck_Analyzer(threaded.occt()).IsValid());
    CHECK(max_tolerance(threaded) <= 5.0e-6 + 1.0e-12);
    const MassProperties properties = mass_properties(threaded);
    CHECK_NEAR_TOL(properties.volume, volume, 1e-6);
    CHECK_NEAR_TOL(properties.area, area, 1e-6);
  };
  as_before(*bolt, 1264.964921282, 1061.486141608);
  ThreadSpec loose = spec;
  loose.radial_clearance = 0.2;
  loose.flank_clearance = 0.05;
  as_before(*modeled_thread(*rod, loose), 1119.469785640, 997.042469442);
  ThreadSpec chamfered = spec;
  chamfered.chamfer = true;
  chamfered.chamfer_angle = kPi / 4.0;
  chamfered.chamfer_diameter = 7.8;
  chamfered.chamfer_ends = {{true, true}};
  as_before(*modeled_thread(*rod, chamfered), 1252.800363702, 1017.873373268);
  spec.right_handed = false;
  check_pieces(*modeled_thread(*rod, spec), kLeftHandPieces,
               {
                   {"#0", -4.361517055, 1.243916527, 0.107568637, true},
                   {"#53", 4.427586400, -0.232039955, 0.744984711, true},
                   {"#54", 3.890516701, -1.197016826, 0.424085815, true},
                   {"#3", 2.424278895, -3.864354288, 0.184755699, true},
                   {"#1", -2.884529314, 3.991881215, 0.555228680, true},
                   {"#20", -4.388207132, 2.235903211, 2.003826227, false},
                   {"#7", 4.427586400, -0.232039955, 2.244984711, false},
                   {"#19", 4.555585836, -0.238748121, 1.456013361, false},
                   {"#52", -4.388207132, 2.235903211, 5.003826227, false},
                   {"#5", -4.388207132, 2.235903211, 11.003826227, false},
                   {"#17", 4.427586496, -0.232039960, 11.244984767, false},
                   {"#55", 4.516306830, 0.642912705, 19.409755738, true},
                   {"#4", -3.528993778, -3.435378860, 19.581867357, true},
                   {"#2", 0.110111675, 4.432295064, 19.863414325, true},
                   {"#56", 2.131486164, 3.467814422, 19.609398484, true},
               });
}

// The bolt's crest edge between z 3 and 5 (a turn's piece of it).
std::string crest_edge_of(const Shape& bolt) {
  for (int i = 0; i < bolt.edge_count(); ++i) {
    BRepAdaptor_Curve c(bolt.edge(i));
    const gp_Pnt m = c.Value(0.5 * (c.FirstParameter() + c.LastParameter()));
    if (std::abs(std::hypot(m.X(), m.Y()) - 4.925) < 1e-4 && c.GetType() == GeomAbs_BSplineCurve && m.Z() > 3 &&
        m.Z() < 5) {
      return bolt.edge_name(i);
    }
  }
  return {};
}

void test_thread_pieces_join_smoothly() {
  // The crest's and the flanks' pieces of a thread joined for a rounding
  // along them: their edges along the thread joined into edges that keep
  // their speed across the joints, as one curve swept at one pace does (a
  // rounding's guide along a curve whose speed jumps at its joints ends off
  // the face at its end, mitcad#343).
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 5)}, 0, 8);
  const ShapePtr bolt = modeled_thread(*rod, spec_of("F3", "F2:side(c1)", 1.5, k6g));
  std::vector<int> pieces;
  for (int i = 0; i < bolt->face_count(); ++i) {
    for (const std::string& name : bolt->face_names(i)) {
      if (name.rfind("F3:thread(", 0) == 0) {
        pieces.push_back(i);
        break;
      }
    }
  }
  const ShapePtr joined = detail::join_surface_pieces(*bolt, pieces);
  CHECK(joined != nullptr);
  CHECK(joined->face_count() < bolt->face_count());
  int long_edges = 0;
  for (int e = 0; e < joined->edge_count(); ++e) {
    BRepAdaptor_Curve c(joined->edge(e));
    if (c.GetType() != GeomAbs_BSplineCurve || GCPnts_AbscissaPoint::Length(c) < 40.0) {
      continue;
    }
    ++long_edges;
    double low = std::numeric_limits<double>::max();
    double high = 0.0;
    for (int k = 0; k <= 400; ++k) {
      gp_Pnt p;
      gp_Vec d;
      c.D1(c.FirstParameter() + (c.LastParameter() - c.FirstParameter()) * k / 400.0, p, d);
      low = std::min(low, d.Magnitude());
      high = std::max(high, d.Magnitude());
    }
    CHECK(high < 1.05 * low);
  }
  CHECK(long_edges > 0);
}

void test_rounding_along_a_thread_keeps_its_pieces() {
  // A rounding along a thread's crest edge: the crest's and the flanks'
  // pieces, a turn each on one surface, are joined for the rounding's walk,
  // and its result split again where they met, so that the body keeps its
  // thread a turn a face and each piece its name, and the rounding is a face
  // a piece of the edge, named after that piece (mitcad#343).
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 5)}, 0, 8);
  const ShapePtr bolt = modeled_thread(*rod, spec_of("F3", "F2:side(c1)", 1.5, k6g));
  const std::string crest_edge = crest_edge_of(*bolt);
  CHECK(!crest_edge.empty());
  FilletSet set;
  set.edges = {crest_edge};
  set.radius = 0.05;
  set.tangent_chain = true;
  const ShapePtr rounded = fillet("F4", *bolt, std::vector<FilletSet>{set});
  CHECK(BRepCheck_Analyzer(rounded->occt()).IsValid());
  for (int i = 0; i < bolt->face_count(); ++i) {
    for (const std::string& name : bolt->face_names(i)) {
      CHECK(rounded->find_faces(name).size() == 1);
    }
  }
  // (No face over more than one piece of the thread. A piece may carry two
  // names, its number and the one it had before mitcad#490.)
  const std::string thread = "F3:thread(F2:side(c1))";
  for (int i = 0; i < rounded->face_count(); ++i) {
    std::set<int> pieces;
    for (const std::string& name : rounded->face_names(i)) {
      if (name.rfind(thread + '#', 0) == 0) {
        for (const int piece : bolt->find_faces(name.substr(0, name.find('#', thread.size() + 1)))) {
          pieces.insert(piece);
        }
      }
    }
    CHECK(pieces.size() <= 1);
  }
  int roundings = 0;
  for (int i = 0; i < rounded->face_count(); ++i) {
    for (const std::string& name : rounded->face_names(i)) {
      roundings += name.rfind("F4:fillet(", 0) == 0 ? 1 : 0;
    }
  }
  CHECK(roundings > 2);
  const double removed = volume(*bolt) - volume(*rounded);
  CHECK(removed > 0.0 && removed < 0.1);
}

} // namespace

// Taper pipe threads (mitcad#733): 1/2-14 NPT, its diameters 1:16 on the
// diameter from where it starts. A cosmetic one in a drilled hole cuts the
// bore's taper from the mouth until it meets the drill; on a shaft it cuts
// what lies outside the cone of its major diameter from the free end. A
// modelled one leaves the profile at the local diameters along the taper.
void test_taper_pipe_threads() {
  constexpr double kInch = 25.4;
  const double pitch = kInch / 14.0;
  const double h = 0.8 * pitch;
  // ASME B1.20.1: E0 = D - (0.05 D + 1.1) P, E1 = E0 + L1 / 16.
  const double e0 = (0.84 - (0.05 * 0.84 + 1.1) / 14.0) * kInch;
  const double e1 = e0 + 0.32 * kInch / 16.0;
  const auto taper_spec = [&](const std::string& face, double start_pitch) {
    ThreadSpec spec = spec_of("F4", face, pitch, {start_pitch + h, start_pitch - h, start_pitch});
    spec.taper = 1.0 / 16.0;
    spec.groove = false;
    return spec;
  };
  const double k = 1.0 / 32.0;

  // A blind bore of the tap drill 25 deep into a block 30 high: the cone
  // narrows from E1 - h at the mouth (z = 30) and meets the bore below.
  const double drill = 17.4752;
  const ShapePtr block = extrude("F2", {rectangle(1, -20, -20, 40, 40)}, 0, 30);
  const ShapePtr bore = extrude("F3", {circle(5, 0, 0, drill / 2.0)}, 5, 31);
  const BooleanResult drilled = boolean(BooleanOp::Cut, {block.get()}, *bore);
  const ShapePtr hole = drilled.pieces.at(0).shape;
  const ShapePtr tapered = modeled_thread(*hole, taper_spec("F3:side(c5)", e1));
  const double a = drill / 2.0;
  const double length = ((e1 - h) / 2.0 - a) / k;
  const double cone = kPi * (a * k * length * length + k * k * length * length * length / 3.0);
  CHECK_NEAR_TOL(volume(*hole) - volume(*tapered), cone, 1e-6);
  CHECK(!tapered->find_faces("F4:thread_taper(F3:side(c5))").empty());
  // At the mouth the bore is E1 - h wide; 10 below it 10/16 narrower.
  CHECK(!inside(*tapered, gp_Pnt((e1 - h) / 2.0 - 0.01, 0, 29.99)));
  CHECK(inside(*tapered, gp_Pnt((e1 - h - 10.0 / 16.0) / 2.0 + 0.01, 0, 20)));
  CHECK(!inside(*tapered, gp_Pnt((e1 - h - 10.0 / 16.0) / 2.0 - 0.01, 0, 20)));
  // A drilled hole, its wall's axis pointing down into the material, with
  // a flat bottom: the mouth is the free end whichever way the axis runs.
  HoleSpec drilling;
  drilling.feature = "F5";
  drilling.positions = {gp_Ax1(gp_Pnt(0, 0, 30), gp_Dir(0, 0, -1))};
  drilling.diameter = drill;
  drilling.flat = true;
  drilling.depth = 25;
  drilling.bodies = {block};
  const ShapePtr hole_down = boolean(BooleanOp::Cut, {block.get()}, *hole_tool(drilling)).pieces.at(0).shape;
  ThreadSpec down = taper_spec("F5:hole0.wall", e1);
  // (Which end it names does not matter where only one end is free.)
  down.taper_high_end = false;
  const ShapePtr tapered_down = modeled_thread(*hole_down, down);
  CHECK_NEAR_TOL(volume(*hole_down) - volume(*tapered_down), cone, 1e-6);

  // A rod of the pipe's outside diameter standing on a plate: its top is
  // the free end, where the major diameter is E0 + h.
  const double d = 0.84 * kInch;
  const ShapePtr plate = extrude("F2", {rectangle(1, -20, -20, 40, 40)}, -5, 0);
  const ShapePtr rod = extrude("F3", {circle(5, 0, 0, d / 2.0)}, 0, 30);
  const ShapePtr pipe = boolean(BooleanOp::Join, {plate.get()}, *rod).pieces.at(0).shape;
  const ShapePtr cut_pipe = modeled_thread(*pipe, taper_spec("F3:side(c5)", e0));
  const double r0 = (e0 + h) / 2.0;
  const double outer = d / 2.0;
  const double run = (outer - r0) / k;
  // The ring outside the cone r0 + k s up to the rod, over `run`.
  const double ring = kPi * (outer * outer * run - (r0 * r0 * run + r0 * k * run * run + k * k * run * run * run / 3.0));
  CHECK_NEAR_TOL(volume(*pipe) - volume(*cut_pipe), ring, 1e-6);
  CHECK(!inside(*cut_pipe, gp_Pnt(r0 + 0.01, 0, 29.99)));
  CHECK(inside(*cut_pipe, gp_Pnt(r0 - 0.01, 0, 29.99)));

  // Modelled in a plate 10 thick with a bore inside the minor cone all
  // the way: what it removes is the nut's hole at the local diameters
  // (the profile per millimetre) less the bore, integrated along the
  // taper.
  const ShapePtr thin = extrude("F2", {rectangle(1, -20, -20, 40, 40)}, 0, 10);
  const ShapePtr small = extrude("F3", {circle(5, 0, 0, 8.0)}, -1, 11);
  const ShapePtr nut = boolean(BooleanOp::Cut, {thin.get()}, *small).pieces.at(0).shape;
  ThreadSpec modelled = taper_spec("F3:side(c5)", e1);
  modelled.groove = true;
  // Both ends are free: it starts at the high end (the top).
  modelled.taper_high_end = true;
  const ShapePtr threaded = modeled_thread(*nut, modelled);
  BRepCheck_Analyzer valid(threaded->occt());
  CHECK(valid.IsValid());
  const double removed = integral(
      [&](double s) {
        const double p = e1 - s / 16.0;
        return nut_hole_per_mm(pitch, {p + h, p - h, p}) - kPi * 8.0 * 8.0;
      },
      0.0, 10.0);
  CHECK_NEAR_TOL(volume(*nut) - volume(*threaded), removed, 1e-3);
  CHECK(!threaded->find_faces("F4:thread(F3:side(c5))").empty());
}


// The material of a thread per millimetre as teeth_per_mm, for flanks at
// an angle to the radius whose tangent is `tan` (tan 15 degrees for the
// trapezoidal profile, mitcad#893): the tooth P/2 wide at the pitch
// diameter, narrowing outwards (an external thread) by 2 tan per unit of
// radius.
double flanked_teeth_per_mm(double pitch, const Diameters& d, bool internal, double tan) {
  const double rp = d.pitch / 2.0;
  const double a = d.minor / 2.0;
  const double b = d.major / 2.0;
  const double c1 = internal ? 2.0 * tan : -2.0 * tan;
  const double c0 = pitch / 2.0 - c1 * rp;
  const auto integral = [&](double r) { return c0 * r * r / 2.0 + c1 * r * r * r / 3.0; };
  return 2.0 * kPi / pitch * (integral(b) - integral(a));
}

double flanked_bolt_per_mm(double pitch, const Diameters& d, double tan) {
  return kPi * d.minor * d.minor / 4.0 + flanked_teeth_per_mm(pitch, d, false, tan);
}

double flanked_nut_hole_per_mm(double pitch, const Diameters& d, double tan) {
  return kPi * d.major * d.major / 4.0 - flanked_teeth_per_mm(pitch, d, true, tan);
}

// A point at the radius `r`, at the angle `theta` about the Z axis from the
// X axis, `z` up.
gp_Pnt at_angle(double r, double theta, double z) { return gp_Pnt(r * std::cos(theta), r * std::sin(theta), z); }

// A pitch of one's own (mitcad#893): 12 x 3, coarser than any ISO metric
// thread of 12 mm, on the basic 60-degree profile. The volume against the
// exact profile, and the groove where the helix puts it: at angle 0 over
// the first half pitch, a quarter turn on risen a quarter pitch.
void test_custom_pitch() {
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 6)}, 0, 18);
  const Diameters d = basic(12, 3);
  const ShapePtr bolt = modeled_thread(*rod, spec_of("F3", "F2:side(c1)", 3, d));
  CHECK_NEAR_TOL(volume(*bolt), 18 * bolt_per_mm(3, d), 2e-5);
  CHECK(BRepCheck_Analyzer(bolt->occt()).IsValid());
  CHECK(!bolt->find_faces("F3:thread(F2:side(c1))").empty());
  const double rp = d.pitch / 2.0;
  for (const double turn : {3.0, 6.0, 9.0}) {
    // The groove's middle and the tooth's at angle 0, then a quarter turn
    // on.
    CHECK(!inside(*bolt, gp_Pnt(rp, 0, turn + 0.75)));
    CHECK(inside(*bolt, gp_Pnt(rp, 0, turn + 2.25)));
    CHECK(!inside(*bolt, gp_Pnt(0, rp, turn + 1.5)));
    CHECK(inside(*bolt, gp_Pnt(0, rp, turn + 3.0)));
  }
  // The root at the minor diameter, the crest at the major one.
  CHECK(inside(*bolt, gp_Pnt(d.minor / 2.0 - 0.02, 0, 6.75)));
  CHECK(!inside(*bolt, gp_Pnt(d.minor / 2.0 + 0.02, 0, 6.75)));
  CHECK(inside(*bolt, gp_Pnt(5.98, 0, 8.25)));
}

// A two-start thread (mitcad#893): two grooves half a turn apart, each on
// a helix of lead 2 P. Its profile in every section through the axis is
// the single-start thread's of the same pitch, so it has the same volume;
// its helices rise a lead, 3 mm, a turn: a quarter turn on the groove has
// risen half a pitch, half a turn on a whole pitch (where a single-start
// thread's has risen half a pitch). Left-handed, it falls instead.
void test_multi_start_threads() {
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 5)}, 0, 12);
  const Diameters d = basic(10, 1.5);
  ThreadSpec two = spec_of("F3", "F2:side(c1)", 1.5, d);
  two.starts = 2;
  const ShapePtr bolt = modeled_thread(*rod, two);
  CHECK_NEAR_TOL(volume(*bolt), 12 * bolt_per_mm(1.5, d), 2e-5);
  CHECK(BRepCheck_Analyzer(bolt->occt()).IsValid());
  CHECK(!bolt->find_faces("F3:thread(F2:side(c1))").empty());
  const double rp = d.pitch / 2.0;
  for (const double z : {3.0, 4.5, 6.0}) {
    // At angle 0 a groove over [0, P/2] of every pitch.
    CHECK(!inside(*bolt, at_angle(rp, 0.0, z + 0.375)));
    CHECK(inside(*bolt, at_angle(rp, 0.0, z + 1.125)));
    // A quarter turn on, risen a quarter lead: half a pitch.
    CHECK(!inside(*bolt, at_angle(rp, kPi / 2.0, z + 1.125)));
    CHECK(inside(*bolt, at_angle(rp, kPi / 2.0, z + 0.375)));
    // Half a turn on, risen a whole pitch: where it was at angle 0 (a
    // single-start thread's groove would be half a pitch higher).
    CHECK(!inside(*bolt, at_angle(rp, kPi, z + 0.375)));
    CHECK(inside(*bolt, at_angle(rp, kPi, z + 1.125)));
    // An eighth of a turn on, risen a quarter pitch.
    CHECK(!inside(*bolt, at_angle(rp, kPi / 4.0, z + 0.75)));
    CHECK(inside(*bolt, at_angle(rp, kPi / 4.0, z)));
  }
  // The same thread single-start differs half a turn on.
  const ShapePtr single = modeled_thread(*rod, spec_of("F3", "F2:side(c1)", 1.5, d));
  CHECK_NEAR_TOL(volume(*single), volume(*bolt), 1e-6);
  CHECK(inside(*single, at_angle(rp, kPi, 4.5 + 0.375)));
  CHECK(!inside(*single, at_angle(rp, kPi, 4.5 + 1.125)));

  // Left-handed: an eighth of a turn on the groove has fallen a quarter
  // pitch.
  ThreadSpec left = two;
  left.right_handed = false;
  const ShapePtr left_bolt = modeled_thread(*rod, left);
  CHECK_NEAR_TOL(volume(*left_bolt), 12 * bolt_per_mm(1.5, d), 2e-5);
  CHECK(!inside(*left_bolt, at_angle(rp, kPi / 4.0, 4.5)));
  CHECK(inside(*left_bolt, at_angle(rp, kPi / 4.0, 4.5 + 0.75)));

  // Three starts in a nut: the same hole as a single-start thread's, its
  // tooth at angle 0 over the first half pitch, a third of a turn on risen
  // a pitch (the next start's).
  const ShapePtr plate = extrude("F2", {rectangle(1, -15, -15, 30, 30)}, 0, 12);
  const ShapePtr drill = extrude("F3", {circle(5, 0, 0, 4.25)}, -1, 13);
  const ShapePtr nut = boolean(BooleanOp::Cut, {plate.get()}, *drill).pieces.at(0).shape;
  ThreadSpec three = spec_of("F4", "F3:side(c5)", 1.5, k6H);
  three.starts = 3;
  const ShapePtr threaded = modeled_thread(*nut, three);
  CHECK_NEAR_TOL(volume(*threaded), 30 * 30 * 12 - 12 * nut_hole_per_mm(1.5, k6H), 2e-5);
  const double hole_rp = k6H.pitch / 2.0;
  CHECK(inside(*threaded, at_angle(hole_rp, 0.0, 4.5 + 0.375)));
  CHECK(!inside(*threaded, at_angle(hole_rp, 0.0, 4.5 + 1.125)));
  // A sixth of a turn on, risen half a pitch (a lead of 4.5 a turn).
  CHECK(inside(*threaded, at_angle(hole_rp, kPi / 3.0, 4.5 + 1.125)));
  CHECK(!inside(*threaded, at_angle(hole_rp, kPi / 3.0, 4.5 + 0.375)));

  // Starts that are none.
  ThreadSpec wrong = two;
  wrong.starts = 0;
  CHECK(throws_with([&] { modeled_thread(*rod, wrong); }, "number of starts"));
  wrong.starts = 65;
  CHECK(throws_with([&] { modeled_thread(*rod, wrong); }, "number of starts"));
}

// The trapezoidal profile of ISO 2901 (mitcad#893): flanks at 15 degrees
// to the radius, flat crests and roots, Tr10x2's design profile (the
// external thread's root d3 = 7.5 with the crest clearance 0.25, the
// internal one's D4 = 10.5, both pitch diameters 9). The volumes against
// the exact profile; the depth and the flank angle at points either side
// of the root and of the flanks (a 60-degree flank 0.4 above the pitch
// diameter lies 0.124 nearer the tooth's middle than a 15-degree one);
// Tr10x4(P2), two starts.
void test_trapezoidal_threads() {
  const double flank = 15.0 * kPi / 180.0;
  const double tan15 = std::tan(flank);
  const Diameters outside{10.0, 7.5, 9.0};
  const Diameters inside_thread{10.5, 8.0, 9.0};
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 5)}, 0, 12);
  ThreadSpec tr = spec_of("F3", "F2:side(c1)", 2.0, outside);
  tr.flank_angle = flank;
  const ShapePtr screw = modeled_thread(*rod, tr);
  CHECK_NEAR_TOL(volume(*screw), 12 * flanked_bolt_per_mm(2.0, outside, tan15), 2e-5);
  CHECK(BRepCheck_Analyzer(screw->occt()).IsValid());
  CHECK(!screw->find_faces("F3:thread(F2:side(c1))").empty());
  // The 60-degree profile of the same diameters has less material.
  CHECK(std::abs(flanked_bolt_per_mm(2.0, outside, tan15) - flanked_bolt_per_mm(2.0, outside, kTan30)) > 0.5);
  for (const double z : {4.0, 6.0}) {
    // At angle 0 the groove's middle at a quarter pitch, the tooth's at
    // three quarters; the root at 3.75.
    CHECK(inside(*screw, gp_Pnt(3.74, 0, z + 0.5)));
    CHECK(!inside(*screw, gp_Pnt(3.76, 0, z + 0.5)));
    // 0.4 above the pitch radius the tooth is 2 (0.5 - 0.4 tan 15) =
    // 0.786 wide (a 60-degree one 0.538); 0.4 below it 1.214 (1.462).
    const double above = 0.5 - 0.4 * tan15;
    CHECK(inside(*screw, gp_Pnt(4.9, 0, z + 1.5 + above - 0.02)));
    CHECK(!inside(*screw, gp_Pnt(4.9, 0, z + 1.5 + above + 0.02)));
    CHECK(inside(*screw, gp_Pnt(4.9, 0, z + 1.5 - above + 0.02)));
    CHECK(!inside(*screw, gp_Pnt(4.9, 0, z + 1.5 - above - 0.02)));
    const double below = 0.5 + 0.4 * tan15;
    CHECK(inside(*screw, gp_Pnt(4.1, 0, z + 1.5 + below - 0.02)));
    CHECK(!inside(*screw, gp_Pnt(4.1, 0, z + 1.5 + below + 0.02)));
    // The crest's flat, 0.366 P wide, on the major diameter.
    CHECK(inside(*screw, gp_Pnt(4.98, 0, z + 1.5 + 0.3)));
  }

  // In a nut: an 8 mm bore (the minor diameter) through a plate 12 thick.
  const ShapePtr plate = extrude("F2", {rectangle(1, -15, -15, 30, 30)}, 0, 12);
  const ShapePtr drill = extrude("F3", {circle(5, 0, 0, 4.0)}, -1, 13);
  const ShapePtr nut = boolean(BooleanOp::Cut, {plate.get()}, *drill).pieces.at(0).shape;
  ThreadSpec tapped = spec_of("F4", "F3:side(c5)", 2.0, inside_thread);
  tapped.flank_angle = flank;
  const ShapePtr threaded = modeled_thread(*nut, tapped);
  CHECK_NEAR_TOL(volume(*threaded), 30 * 30 * 12 - 12 * flanked_nut_hole_per_mm(2.0, inside_thread, tan15), 2e-5);
  CHECK(BRepCheck_Analyzer(threaded->occt()).IsValid());
  // Its tooth over the first half pitch at angle 0, its root at 5.25.
  CHECK(inside(*threaded, gp_Pnt(4.5, 0, 6.5)));
  CHECK(!inside(*threaded, gp_Pnt(4.5, 0, 7.5)));
  CHECK(!inside(*threaded, gp_Pnt(5.24, 0, 7.5)));
  CHECK(inside(*threaded, gp_Pnt(5.26, 0, 7.5)));

  // Tr10x4(P2): two starts, the same profile and volume; half a turn on
  // the groove has risen a whole pitch (a single-start one's half a
  // pitch).
  ThreadSpec two = tr;
  two.starts = 2;
  const ShapePtr lead_screw = modeled_thread(*rod, two);
  CHECK_NEAR_TOL(volume(*lead_screw), 12 * flanked_bolt_per_mm(2.0, outside, tan15), 2e-5);
  CHECK(BRepCheck_Analyzer(lead_screw->occt()).IsValid());
  for (const double z : {4.0, 6.0}) {
    CHECK(!inside(*lead_screw, at_angle(4.5, kPi, z + 0.5)));
    CHECK(inside(*lead_screw, at_angle(4.5, kPi, z + 1.5)));
    CHECK(!inside(*screw, at_angle(4.5, kPi, z + 1.5)));
    CHECK(inside(*screw, at_angle(4.5, kPi, z + 0.5)));
    // A quarter turn on, risen a quarter lead: half a pitch.
    CHECK(!inside(*lead_screw, at_angle(4.5, kPi / 2.0, z + 1.5)));
    CHECK(inside(*lead_screw, at_angle(4.5, kPi / 2.0, z + 0.5)));
  }

  // Flank angles that are none.
  ThreadSpec wrong = tr;
  wrong.flank_angle = 0.0;
  CHECK(throws_with([&] { modeled_thread(*rod, wrong); }, "flank angle"));
  wrong.flank_angle = 50.0 * kPi / 180.0;
  CHECK(throws_with([&] { modeled_thread(*rod, wrong); }, "flank angle"));
}

// A straight run of a section's edges in the half plane of an axial
// section: its radius and height at its ends, the lower end first.
struct SectionRun {
  double r0;
  double z0;
  double r1;
  double z1;

  double slope() const { return (r1 - r0) / (z1 - z0); }
};

// The straight runs of the section of `shape` in the half plane at the
// angle `theta` about the Z axis that lie between the heights `low` and
// `high` and are not across the axis (crests, roots and flanks): each edge
// whose middle lies on its chord, the edges that go on in one line joined.
std::vector<SectionRun> section_runs(const Shape& shape, double theta, double low, double high) {
  const gp_Dir out(std::cos(theta), std::sin(theta), 0.0);
  const gp_Dir across(-std::sin(theta), std::cos(theta), 0.0);
  BRepAlgoAPI_Section section(shape.occt(), gp_Pln(gp_Pnt(0, 0, 0), across), false);
  section.Build();
  std::vector<SectionRun> runs;
  if (!section.IsDone()) {
    return runs;
  }
  const auto radial = [&](const gp_Pnt& p) { return p.X() * out.X() + p.Y() * out.Y(); };
  for (TopExp_Explorer e(section.Shape(), TopAbs_EDGE); e.More(); e.Next()) {
    const BRepAdaptor_Curve c(TopoDS::Edge(e.Current()));
    gp_Pnt a = c.Value(c.FirstParameter());
    gp_Pnt b = c.Value(c.LastParameter());
    const gp_Pnt m = c.Value(0.5 * (c.FirstParameter() + c.LastParameter()));
    if (radial(a) <= 0.0 || radial(b) <= 0.0) {
      continue;
    }
    if (a.Z() > b.Z()) {
      std::swap(a, b);
    }
    const double dz = b.Z() - a.Z();
    if (dz < 1.0e-4) {
      continue;
    }
    const double along = (m.Z() - a.Z()) / dz;
    if (std::abs(radial(a) + along * (radial(b) - radial(a)) - radial(m)) > 1.0e-6) {
      continue;
    }
    runs.push_back({radial(a), a.Z(), radial(b), b.Z()});
  }
  std::sort(runs.begin(), runs.end(), [](const SectionRun& x, const SectionRun& y) { return x.z0 < y.z0; });
  std::vector<SectionRun> joined;
  for (const SectionRun& run : runs) {
    bool on = false;
    for (SectionRun& j : joined) {
      if (std::abs(j.z1 - run.z0) < 1.0e-6 && std::abs(j.r1 - run.r0) < 1.0e-6 &&
          std::abs(j.slope() - run.slope()) < 1.0e-6) {
        j.r1 = run.r1;
        j.z1 = run.z1;
        on = true;
        break;
      }
    }
    if (!on) {
      joined.push_back(run);
    }
  }
  std::vector<SectionRun> inside_heights;
  for (const SectionRun& run : joined) {
    if (run.z0 > low && run.z1 < high) {
      inside_heights.push_back(run);
    }
  }
  return inside_heights;
}

// The widths along the axis of the runs of `runs` on the line of radius
// `r(z)` = `at_zero` + `slope` z (within 1e-5).
std::vector<double> flats_on(const std::vector<SectionRun>& runs, double at_zero, double slope) {
  std::vector<double> widths;
  for (const SectionRun& run : runs) {
    if (std::abs(run.r0 - (at_zero + slope * run.z0)) < 1.0e-5 &&
        std::abs(run.r1 - (at_zero + slope * run.z1)) < 1.0e-5) {
      widths.push_back(run.z1 - run.z0);
    }
  }
  return widths;
}

// Whether there are at least `count` widths, each `width` within `tolerance`.
bool all_near(const std::vector<double>& widths, std::size_t count, double width, double tolerance) {
  if (widths.size() < count) {
    std::fprintf(stderr, "  %zu flats, wanted %zu or more\n", widths.size(), count);
    return false;
  }
  bool near = true;
  for (const double w : widths) {
    if (std::abs(w - width) > tolerance) {
      std::fprintf(stderr, "  a flat %.9f wide, wanted %.9f\n", w, width);
      near = false;
    }
  }
  return near;
}

// The Whitworth and ISO 7-1 threads (mitcad#3606): the 55-degree profile,
// flanks at 27.5 degrees to the radius, h = 0.640327 P deep between the
// major and minor diameters, half a pitch wide at the pitch diameter, so
// that its flat crests and roots are P/6 wide (the standard's truncation;
// the standard rounds them). 3/4-12 BSF on a shaft of its major diameter
// and in a plate bored to its minor one: valid solids, the volumes of the
// exact profile, and the crests and roots in an axial section P/6 wide
// within 1e-6 mm. R 1/2 tapered 1:16 on a shaft: a valid solid, its roots
// P/6 wide along the axis; its crests lie on the cone of the major
// diameter, where the flanks of grooves a pitch apart, the next one k P
// further out (k the cone's growth per length), leave them P (1/6 - e^2) /
// (1 - e^2) wide, e = k tan 27.5 (4e-4 mm narrower than P/6); both within
// 1e-5 mm, the taper's helix and grooves being swept to 1e-6.
void test_whitworth_threads() {
  const double flank = 27.5 * kPi / 180.0;
  const double tan55 = std::tan(flank);
  const double pitch = 25.4 / 12.0;
  const double h = 0.640327 * pitch;
  const Diameters bsf{19.05, 19.05 - 2.0 * h, 19.05 - h};
  // P/2 - h tan 27.5: P/6 (h is rounded to six digits: 3.4e-7 mm off).
  const double flat = pitch / 2.0 - h * tan55;
  CHECK(std::abs(flat - pitch / 6.0) < 1.0e-6);
  CHECK(std::abs(flat - 0.3528) < 1.0e-4);
  const double theta = 1.0;

  // On a shaft of the major diameter, 12 long.
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, bsf.major / 2.0)}, 0, 12);
  ThreadSpec bolt = spec_of("F3", "F2:side(c1)", pitch, bsf);
  bolt.flank_angle = flank;
  const ShapePtr screw = modeled_thread(*rod, bolt);
  CHECK(BRepCheck_Analyzer(screw->occt()).IsValid());
  CHECK(!screw->find_faces("F3:thread(F2:side(c1))").empty());
  const double exact = 12 * flanked_bolt_per_mm(pitch, bsf, tan55);
  CHECK_NEAR_TOL(volume(*screw), exact, 2e-5);
  // The 60-degree profile of the same diameters has less material: with
  // the diameters fixed, the flank angle only moves material across the
  // pitch diameter, so the teeth differ by their curvature alone (37.0305
  // against 36.9606 mm2 per mm, 0.84 mm3 over the 12 mm), still more than
  // ten times what the volume's tolerance above allows (0.06 mm3).
  const double sixty = 12 * flanked_bolt_per_mm(pitch, bsf, kTan30);
  CHECK(exact - sixty > 10.0 * 2e-5 * exact);
  const std::vector<SectionRun> outside = section_runs(*screw, theta, 2.0, 10.0);
  CHECK(all_near(flats_on(outside, bsf.major / 2.0, 0.0), 2, flat, 1.0e-6));
  CHECK(all_near(flats_on(outside, bsf.minor / 2.0, 0.0), 2, flat, 1.0e-6));

  // In a plate 12 thick bored to the minor diameter (a ring's inner face,
  // the reported case).
  const ShapePtr plate = extrude("F2", {rectangle(1, -20, -20, 40, 40)}, 0, 12);
  const ShapePtr drill = extrude("F3", {circle(5, 0, 0, bsf.minor / 2.0)}, -1, 13);
  const ShapePtr ring = boolean(BooleanOp::Cut, {plate.get()}, *drill).pieces.at(0).shape;
  ThreadSpec tapped = spec_of("F4", "F3:side(c5)", pitch, bsf);
  tapped.flank_angle = flank;
  const ShapePtr nut = modeled_thread(*ring, tapped);
  CHECK(BRepCheck_Analyzer(nut->occt()).IsValid());
  CHECK(!nut->find_faces("F4:thread(F3:side(c5))").empty());
  CHECK_NEAR_TOL(volume(*nut), 40 * 40 * 12 - 12 * flanked_nut_hole_per_mm(pitch, bsf, tan55), 2e-5);
  const std::vector<SectionRun> inner = section_runs(*nut, theta, 2.0, 10.0);
  CHECK(all_near(flats_on(inner, bsf.minor / 2.0, 0.0), 2, flat, 1.0e-6));
  CHECK(all_near(flats_on(inner, bsf.major / 2.0, 0.0), 2, flat, 1.0e-6));

  // R 1/2 (14 threads per inch) on a shaft of 22 standing on a plate: its
  // top is the free end, where it starts at its diameters there (the
  // gauge diameter less the gauge length's taper, 8.2 / 16), growing down
  // by 1/32 on the radius per length.
  const double p14 = 25.4 / 14.0;
  const double h14 = 0.640327 * p14;
  const double start = 20.955 - h14 - 8.2 / 16.0;
  const ShapePtr base = extrude("F2", {rectangle(1, -20, -20, 40, 40)}, -5, 0);
  const ShapePtr shaft = extrude("F3", {circle(5, 0, 0, 11.0)}, 0, 15);
  const ShapePtr pipe = boolean(BooleanOp::Join, {base.get()}, *shaft).pieces.at(0).shape;
  ThreadSpec r = spec_of("F4", "F3:side(c5)", p14, {start + h14, start - h14, start});
  r.flank_angle = flank;
  r.taper = 1.0 / 16.0;
  r.taper_high_end = true;
  const ShapePtr threaded = modeled_thread(*pipe, r);
  CHECK(BRepCheck_Analyzer(threaded->occt()).IsValid());
  CHECK(!threaded->find_faces("F4:thread(F3:side(c5))").empty());
  const double k = -1.0 / 32.0;
  const std::vector<SectionRun> tapered = section_runs(*threaded, theta, 3.0, 12.0);
  // The roots: along the axis, each at the minor cone where its groove is.
  std::vector<double> roots;
  for (const SectionRun& run : tapered) {
    const double middle = 0.5 * (run.z0 + run.z1);
    if (std::abs(run.r1 - run.r0) < 1.0e-6 &&
        std::abs(run.r0 - ((start - h14) / 2.0 + k * (middle - 15.0))) < 1.0e-3) {
      roots.push_back(run.z1 - run.z0);
    }
  }
  CHECK(all_near(roots, 3, p14 / 2.0 - h14 * tan55, 1.0e-5));
  // The crests: on the major cone.
  const double e = k * tan55;
  const double crest = (0.75 * p14 - 0.5 * h14 * tan55 + e * p14) / (1.0 + e) -
                       (0.25 * p14 + 0.5 * h14 * tan55) / (1.0 - e);
  CHECK(std::abs(crest - p14 * (1.0 / 6.0 - e * e) / (1.0 - e * e)) < 1.0e-6);
  CHECK(all_near(flats_on(tapered, (start + h14) / 2.0 - k * 15.0, k), 3, crest, 1.0e-5));
}

// The rounded Whitworth profile (mitcad#4160) of a pitch and diameters,
// flanks at 27.5 degrees to the radius, its arcs of radius 0.137329 P: the
// tooth's width at the depth y from the crest's line (each crest one arc
// tangent to both flanks touching the crest diameter, each root two arcs
// touching the root diameter with a flat 2 f wide between them), and the
// teeth per millimetre of thread, integrated numerically over the arcs and
// the flanks (Simpson's rule, far finer than the volumes' tolerance).
struct Rounded {
  double pitch = 0.0;
  double rho = 0.0;
  double depth = 0.0;
  double flat = 0.0;
  double tan_f = 0.0;
  double cos_f = 0.0;
  double sin_f = 0.0;

  Rounded(double p, const Diameters& d)
      : pitch(p), rho(0.137329 * p), depth((d.major - d.minor) / 2.0), tan_f(std::tan(27.5 * kPi / 180.0)),
        cos_f(std::cos(27.5 * kPi / 180.0)), sin_f(std::sin(27.5 * kPi / 180.0)) {
    flat = pitch / 2.0 + 2.0 * rho * tan_f - depth * tan_f - 2.0 * rho / cos_f;
    // (As the geometry takes it: the basic profile's arcs meet.)
    if (flat <= 1.0e-6) {
      flat = 0.0;
    }
  }

  // The groove's half-width at the depth y.
  double groove_half(double y) const {
    const double crest_y = rho - rho * sin_f;
    const double root_y = depth - rho + rho * sin_f;
    if (y <= crest_y) {
      return pitch / 2.0 - std::sqrt(std::max(0.0, rho * rho - (rho - y) * (rho - y)));
    }
    if (y <= root_y) {
      return pitch / 2.0 + rho * tan_f - rho / cos_f - y * tan_f;
    }
    const double below = y - (depth - rho);
    return flat + std::sqrt(std::max(0.0, rho * rho - below * below));
  }

  // The teeth's material per millimetre, the crest's line at `crest`
  // (radius), the root at `crest` + `towards_root` depth.
  double teeth_per_mm(double crest, double towards_root) const {
    const double crest_y = rho - rho * sin_f;
    const double root_y = depth - rho + rho * sin_f;
    double total = 0.0;
    const std::array<double, 4> at{0.0, crest_y, root_y, depth};
    for (std::size_t k = 0; k + 1 < at.size(); ++k) {
      constexpr int kSteps = 4000;
      const double h = (at[k + 1] - at[k]) / kSteps;
      const auto f = [&](double y) { return (crest + towards_root * y) * (pitch - 2.0 * groove_half(y)); };
      double sum = f(at[k]) + f(at[k + 1]);
      for (int i = 1; i < kSteps; ++i) {
        sum += f(at[k] + i * h) * (i % 2 == 1 ? 4.0 : 2.0);
      }
      total += sum * h / 3.0;
    }
    return 2.0 * kPi / pitch * total;
  }
};

// Rounded Whitworth threads (mitcad#4160), the profile the bodies stored
// in files keep: G 1 (11 threads per inch) of the diameters a design file
// gives it (33.069, 30.291 and 31.68 mm: shallower than the basic profile,
// so a flat 0.0933 mm wide lies between each root's arcs) on a shaft wider
// than the major diameter, and on one of exactly the major diameter (the
// crests' tops touch the face), both 13 long with free ends: valid
// solids, the volume of the exact profile, the root's flats 2 f wide in an
// axial section and no flat at the crest. The basic G 1 profile in a plate
// bored to its minor diameter (an internal thread, the roots' arcs
// meeting): a valid solid of the exact volume. A taper, several starts or
// extra clearance are refused in words.
void test_rounded_whitworth_threads() {
  const double flank = 27.5 * kPi / 180.0;
  const double pitch = 25.4 / 11.0;
  const Diameters g1{33.069, 30.291, 31.68};
  const Rounded profile(pitch, g1);
  CHECK(std::abs(2.0 * profile.flat - 0.0933) < 1.0e-4);
  const double theta = 1.0;
  for (const double radius : {16.725, g1.major / 2.0}) {
    const ShapePtr rod = extrude("F2", {circle(1, 0, 0, radius)}, 0, 13);
    ThreadSpec bolt = spec_of("F3", "F2:side(c1)", pitch, g1);
    bolt.flank_angle = flank;
    bolt.rounding = 0.137329 * pitch;
    const ShapePtr screw = modeled_thread(*rod, bolt);
    CHECK(BRepCheck_Analyzer(screw->occt()).IsValid());
    CHECK(!screw->find_faces("F3:thread(F2:side(c1))").empty());
    const double exact = 13 * (kPi * g1.minor * g1.minor / 4.0 + profile.teeth_per_mm(g1.major / 2.0, -1.0));
    CHECK_NEAR_TOL(volume(*screw), exact, 2e-5);
    const std::vector<SectionRun> runs = section_runs(*screw, theta, 2.0, 11.0);
    CHECK(all_near(flats_on(runs, g1.minor / 2.0, 0.0), 2, 2.0 * profile.flat, 1.0e-5));
    CHECK(flats_on(runs, g1.major / 2.0, 0.0).empty());
  }

  // The basic profile (h = 0.640327 P) in a plate bored to its minor
  // diameter.
  const double h = 0.640327 * pitch;
  const Diameters basic_g1{33.249, 33.249 - 2.0 * h, 33.249 - h};
  const Rounded inner(pitch, basic_g1);
  CHECK(std::abs(inner.flat) < 1.0e-5);
  const ShapePtr plate = extrude("F2", {rectangle(1, -25, -25, 50, 50)}, 0, 13);
  const ShapePtr drill = extrude("F3", {circle(5, 0, 0, basic_g1.minor / 2.0)}, -1, 14);
  const ShapePtr ring = boolean(BooleanOp::Cut, {plate.get()}, *drill).pieces.at(0).shape;
  ThreadSpec tapped = spec_of("F4", "F3:side(c5)", pitch, basic_g1);
  tapped.flank_angle = flank;
  tapped.rounding = 0.137329 * pitch;
  const ShapePtr nut = modeled_thread(*ring, tapped);
  CHECK(BRepCheck_Analyzer(nut->occt()).IsValid());
  CHECK(!nut->find_faces("F4:thread(F3:side(c5))").empty());
  const double hole = kPi * basic_g1.major * basic_g1.major / 4.0 - inner.teeth_per_mm(basic_g1.minor / 2.0, 1.0);
  CHECK_NEAR_TOL(volume(*nut), 50 * 50 * 13 - 13 * hole, 2e-5);

  // Refused in words.
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 16.725)}, 0, 13);
  const auto refused = [&](ThreadSpec spec, const std::string& words) {
    try {
      modeled_thread(*rod, spec);
    } catch (const std::exception& e) {
      return std::string(e.what()).find(words) != std::string::npos;
    }
    return false;
  };
  ThreadSpec rounded = spec_of("F3", "F2:side(c1)", pitch, g1);
  rounded.flank_angle = flank;
  rounded.rounding = 0.137329 * pitch;
  ThreadSpec starts = rounded;
  starts.starts = 2;
  CHECK(refused(starts, "several starts"));
  ThreadSpec loose = rounded;
  loose.radial_clearance = 0.1;
  CHECK(refused(loose, "no extra clearance"));
  ThreadSpec tapered = rounded;
  tapered.taper = 1.0 / 16.0;
  CHECK(refused(tapered, "taper pipe thread"));
}

namespace {

// The faces' names of a shape: each face's sorted and joined, all of them
// sorted (the faces' order in the shape aside).
std::vector<std::string> name_lists(const Shape& shape) {
  std::vector<std::string> lists;
  for (int i = 0; i < shape.face_count(); ++i) {
    NameList names = shape.face_names(i);
    std::sort(names.begin(), names.end());
    std::string joined;
    for (const std::string& name : names) {
      joined += name + ";";
    }
    lists.push_back(joined);
  }
  std::sort(lists.begin(), lists.end());
  return lists;
}

// Whether two threads' results are the same: the volume, the faces and
// their names.
bool same_result(const Shape& a, const Shape& b) {
  return near(volume(a), volume(b), 1e-6) && a.face_count() == b.face_count() && name_lists(a) == name_lists(b);
}

// A boss of radius `radius` standing on `body` at (x, y) from z 0 to
// `height`, its side named <feature>:side(c<curve>).
ShapePtr with_boss(const ShapePtr& body, const std::string& feature, int curve, double x, double y, double radius,
                   double height) {
  const ShapePtr boss = extrude(feature, {circle(curve, x, y, radius)}, 0, height);
  const BooleanResult joined = boolean(BooleanOp::Join, {body.get()}, *boss);
  CHECK(joined.pieces.size() == 1);
  return joined.pieces.at(0).shape;
}

// A block with ports as threaded designs have them (mitcad#843): four
// M45x3 bosses (one thinner than the major diameter: its teeth are added)
// for one thread feature, an M48x5 boss and an M48x5 bore through the
// block (wider than the minor diameter) for a feature each, and a strip
// of small holes away from them, so that the block has the 200 faces the
// local booleans need.
ShapePtr ported_block() {
  TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-150, -100, -20), 300, 200, 20).Shape();
  BRep_Builder builder;
  TopoDS_Compound holes;
  builder.MakeCompound(holes);
  for (int i = 0; i < 25; ++i) {
    for (int j = 0; j < 9; ++j) {
      const gp_Pnt at(-140 + 11.5 * i, -95 + 2.5 * j, -21);
      builder.Add(holes, BRepPrimAPI_MakeCylinder(gp_Ax2(at, gp_Dir(0, 0, 1)), 1.0, 22).Shape());
    }
  }
  plate = BRepAlgoAPI_Cut(plate, holes).Shape();
  ShapePtr block = std::make_shared<Shape>(plate);
  const double xs[] = {-100, -40, 20, 80};
  for (int k = 0; k < 4; ++k) {
    const std::string feature = "B" + std::to_string(k + 1);
    block = with_boss(block, feature, k + 1, xs[k], 30, k == 3 ? 22.3 : 22.5, 12);
  }
  block = with_boss(block, "B5", 5, -100, -35, 24, 15);
  const ShapePtr drill = extrude("H", {circle(6, 40, -35, 21.5)}, -21, 1);
  const BooleanResult drilled = boolean(BooleanOp::Cut, {block.get()}, *drill);
  CHECK(drilled.pieces.size() == 1);
  return drilled.pieces.at(0).shape;
}

// A thread on the faces with 45-degree chamfers of the given diameter at
// every free end.
ThreadSpec chamfered(const std::string& feature, const std::vector<std::string>& faces, double size, double pitch,
                     double chamfer) {
  ThreadSpec spec = spec_of(feature, faces.front(), pitch, basic(size, pitch));
  spec.faces = faces;
  spec.chamfer = true;
  spec.chamfer_angle = kPi / 4.0;
  spec.chamfer_diameter = chamfer;
  spec.chamfer_ends.assign(faces.size(), {true, true});
  return spec;
}

double ms_since(std::chrono::steady_clock::time_point start) {
  return std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - start).count();
}

void test_thread_tools_in_parallel() {
  // The threads of the ported block made face by face (as before
  // mitcad#843), planned with the tools built one after another, and
  // planned with them built on all cores: the same results, feature after
  // feature. The four bosses' tools go into one boolean per stage. The
  // times are printed (MITCAD_BOOLEAN_TRACE adds each face's and phase's).
  const ShapePtr block = ported_block();
  CHECK(block->face_count() >= 200);
  const std::vector<ThreadSpec> specs = {
      chamfered("T1", {"B1:side(c1)", "B2:side(c2)", "B3:side(c3)", "B4:side(c4)"}, 45, 3, 41),
      chamfered("T2", {"B5:side(c5)"}, 48, 5, 43),
      chamfered("T3", {"H:side(c6)"}, 48, 5, 50),
  };
  struct Mode {
    const char* name;
    detail::ThreadOptions options;
  };
  const Mode modes[] = {
      {"face by face", {false, false, false}},
      {"planned on one thread", {true, false, true}},
      {"planned in parallel", {true, true, true}},
  };
  constexpr std::size_t kModes = sizeof modes / sizeof modes[0];
  std::vector<ShapePtr> results(kModes, block);
  const detail::ThreadCounts before = detail::thread_counts();
  for (const ThreadSpec& spec : specs) {
    std::string line = "thread tools: " + spec.feature + " (" + std::to_string(spec.faces.size()) + " faces):";
    for (std::size_t m = 0; m < kModes; ++m) {
      // (Every boss's tools cut: the alike ones placed without a boolean,
      // mitcad#6079, are test_thread_alike's.)
      detail::ThreadOptions options = modes[m].options;
      options.placed = false;
      const detail::ThreadOptionsScope scope(options);
      const auto start = std::chrono::steady_clock::now();
      results[m] = modeled_thread(*results[m], spec);
      char took[96];
      std::snprintf(took, sizeof took, " %s %.0f ms", modes[m].name, ms_since(start));
      line += took;
    }
    std::printf("%s\n", line.c_str());
    for (std::size_t m = 1; m < kModes; ++m) {
      CHECK(same_result(*results[m], *results[0]));
      CHECK_NEAR(volume(*results[m]), volume(*results[0]));
      CHECK(results[m]->face_count() == results[0]->face_count());
    }
    // (A boss's free end is the low or the high one along its face's axis.)
    for (const std::string& face : spec.faces) {
      const Shape& result = *results.back();
      CHECK(!result.find_faces(face_name(spec.feature, "thread", face)).empty());
      CHECK(!result.find_faces(face_name(spec.feature, "thread_chamfer_low", face)).empty() ||
            !result.find_faces(face_name(spec.feature, "thread_chamfer_high", face)).empty());
    }
  }
  const ShapePtr& last = results.back();
  CHECK(!last->find_faces("T3:thread_chamfer_low(H:side(c6))").empty());
  CHECK(BRepCheck_Analyzer(last->occt()).IsValid());
  // Both planned runs put all six faces ahead and merged the four bosses'
  // stages (chamfers, beyond the crest, grooves; one band).
  const detail::ThreadCounts after = detail::thread_counts();
  std::printf("thread tools: %zu faces ahead, %zu in order, %zu merged booleans of %zu tools\n",
              after.planned_faces - before.planned_faces, after.ordered_faces - before.ordered_faces,
              after.merged_booleans - before.merged_booleans, after.merged_tools - before.merged_tools);
  CHECK(after.planned_faces - before.planned_faces == 12);
  CHECK(after.ordered_faces == before.ordered_faces);
  CHECK(after.merged_booleans - before.merged_booleans >= 2);
}

void test_thread_faces_close_together_in_order() {
  // Two bosses so close that their threads' reaches meet are threaded one
  // after the other, a third far from them ahead: the same result as face
  // by face.
  ShapePtr body = extrude("P", {rectangle(1, -20, -20, 70, 40)}, -10, 0);
  body = with_boss(body, "A", 2, 0, 0, 5, 10);
  body = with_boss(body, "B", 3, 7.5, 7.5, 5, 10);
  body = with_boss(body, "C", 4, 35, 0, 5, 10);
  const ThreadSpec spec = chamfered("T", {"A:side(c2)", "B:side(c3)", "C:side(c4)"}, 10, 1.5, 9);
  ShapePtr in_order;
  {
    const detail::ThreadOptionsScope scope({false, false, false});
    in_order = modeled_thread(*body, spec);
  }
  const detail::ThreadCounts before = detail::thread_counts();
  ShapePtr planned;
  {
    const detail::ThreadOptionsScope scope({true, true, true});
    planned = modeled_thread(*body, spec);
  }
  const detail::ThreadCounts after = detail::thread_counts();
  CHECK(after.planned_faces - before.planned_faces == 1);
  CHECK(after.ordered_faces - before.ordered_faces == 2);
  CHECK(same_result(*planned, *in_order));
  CHECK_NEAR(volume(*planned), volume(*in_order));
  CHECK(BRepCheck_Analyzer(planned->occt()).IsValid());
}

// A screw shaped as the parts library's self-forming screws (mitcad#901):
// a shank of radius `radius` from 0 into a head of radius `head` (named S,
// its side S:side(c1)) whose underside is serrated as the supplier's
// solids are: `teeth` planar ramps round the axis, each falling from a
// radial step, where it lies level at `length` from the axis to the rim,
// to `depth` lower at the rim by the step before it. The shank's side ends
// against the ramps: its top edge is a sawtooth from `length - depth *
// radius / head` up to `length`, and the steps' top edges lie level at
// `length`, the shank's highest point.
ShapePtr serrated_screw(double radius, double length, double head, int teeth, double depth) {
  const double low = length - depth;
  TopoDS_Shape cap = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, low), gp_Dir(0, 0, 1)), head, 4.0).Shape();
  const double reach = 1.5 * head;
  for (int k = 0; k < teeth; ++k) {
    const double a = 2.0 * kPi * k / teeth;
    const double b = 2.0 * kPi * (k + 1) / teeth;
    // The tooth's sector, out past the rim, from below the head up through
    // the ramp.
    const gp_Pnt centre(0, 0, low - 1.0);
    BRepBuilderAPI_MakePolygon sector(centre, gp_Pnt(reach * std::cos(a), reach * std::sin(a), low - 1.0),
                                      gp_Pnt(reach * std::cos(b), reach * std::sin(b), low - 1.0), true);
    const TopoDS_Shape prism =
        BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(sector.Wire(), true).Face(), gp_Vec(0, 0, depth + 2.0)).Shape();
    // What lies below the ramp's plane: through the step's radial line at
    // `length`, and `depth` lower at the rim by the step before.
    const gp_Pnt axis(0, 0, length);
    const gp_Pnt on_step(head * std::cos(b), head * std::sin(b), length);
    const gp_Pnt at_rim(head * std::cos(a), head * std::sin(a), low);
    gp_Dir normal(gp_Vec(axis, on_step).Crossed(gp_Vec(axis, at_rim)));
    if (normal.Z() < 0.0) {
      normal.Reverse();
    }
    const TopoDS_Face plane = BRepBuilderAPI_MakeFace(gp_Pln(axis, normal)).Face();
    const TopoDS_Shape below = BRepPrimAPI_MakeHalfSpace(plane, centre).Solid();
    cap = BRepAlgoAPI_Cut(cap, BRepAlgoAPI_Common(prism, below).Shape()).Shape();
  }
  const Shape head_shape(cap);
  const ShapePtr shank = extrude("S", {circle(1, 0, 0, radius)}, 0, length + 1.0);
  const BooleanResult joined = boolean(BooleanOp::Join, {&head_shape}, *shank);
  CHECK(joined.pieces.size() == 1);
  return joined.pieces.at(0).shape;
}

void test_thread_under_a_serrated_head() {
  // The parts library's self-forming screws (mitcad#901): S7x25 (M7 as its
  // stand-in) and S12x30 (M12), their shanks under heads serrated as the
  // supplier's: 24 ramps 0.2 mm deep at the rim. The shank's top end is
  // uneven, so the grooves stop a hundredth of a pitch short of its lowest
  // point. Up to its highest point they would cut into the head where the
  // ramps lie lower, and their end would lie on the steps' level top edges,
  // which left the shell open ("the thread produced an invalid shape").
  struct Case {
    double d;
    double pitch;
    double length;
    double head;
  };
  const Case cases[] = {{7, 1.0, 25, 8.85}, {12, 1.75, 30, 9.8}};
  const int teeth = 24;
  const double step = 2.0 * kPi / teeth;
  for (const Case& c : cases) {
    const double radius = c.d / 2.0;
    const double depth = 0.2;
    const ShapePtr screw = serrated_screw(radius, c.length, c.head, teeth, depth);
    // The ramp's height at a radius, at `f` of a tooth after its low side.
    const auto ramp = [&](double r, double f) {
      return c.length - depth * r / c.head * std::sin((1.0 - f) * step) / std::sin(step);
    };
    const double lowest = ramp(radius, 0.0);
    const Diameters size = basic(c.d, c.pitch);
    ShapePtr threaded;
    try {
      threaded = modeled_thread(*screw, spec_of("T", "S:side(c1)", c.pitch, size));
    } catch (const std::exception& error) {
      std::fprintf(stderr, "M%g under a serrated head: %s\n", c.d, error.what());
    }
    CHECK(threaded != nullptr);
    if (!threaded) {
      continue;
    }
    CHECK(BRepCheck_Analyzer(threaded->occt()).IsValid());
    CHECK(!threaded->find_faces("T:thread(S:side(c1))").empty());
    // The thread from the tip to just under the shank's lowest point at the
    // head: the shank's section less the bolt's.
    const double removed = volume(*screw) - volume(*threaded);
    const double per_mm = kPi * radius * radius - bolt_per_mm(c.pitch, size);
    CHECK(removed > per_mm * (lowest - 0.02 * c.pitch));
    CHECK(removed < per_mm * lowest);
    // A groove and a tooth at the pitch diameter halfway up, on the X axis
    // (the groove spans the first half pitch from the tip there).
    const double rp = size.pitch / 2.0;
    const double middle = std::floor(0.5 * lowest / c.pitch) * c.pitch;
    CHECK(!inside(*threaded, gp_Pnt(rp, 0, middle + 0.25 * c.pitch)));
    CHECK(inside(*threaded, gp_Pnt(rp, 0, middle + 0.75 * c.pitch)));
    // The head is whole: over the threaded radii, between the ramps low
    // in each tooth and the steps' level, the material stays.
    for (int k = 0; k < teeth; k += 2) {
      const double angle = step * (k + 0.2);
      for (const double r : {size.minor / 2.0 + 0.05, rp, radius - 0.05}) {
        const gp_Pnt point(r * std::cos(angle), r * std::sin(angle), 0.5 * (ramp(r, 0.2) + c.length));
        CHECK(inside(*screw, point));
        CHECK(inside(*threaded, point));
      }
    }
  }
}

// The pieces of a thread counted from each end of its face (mitcad#1231):
// a part of a rod's face, 2 from its high end, 8, 9.5 and 12 long (other
// piece counts). Each piece's first name, which its edges are named after,
// is its place from the nearer end, `F3:low_thread(F2:side(c1))#k` or
// `F3:high_thread(…)#k`; its number along the thread (mitcad#490) stays
// as another name. The edges where the thread meets the plain face at
// either end keep their names whatever the count.
void test_thread_pieces_counted_from_their_ends() {
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 5)}, 0, 20);
  const std::string low = "F3:low_thread(F2:side(c1))#";
  const std::string high = "F3:high_thread(F2:side(c1))#";
  for (const double length : {8.0, 9.5, 12.0}) {
    ThreadSpec spec = spec_of("F3", "F2:side(c1)", 1.5, k6g);
    spec.full_length = false;
    spec.length = length;
    spec.offset = 2;
    const ShapePtr bolt = modeled_thread(*rod, spec);
    const int count = static_cast<int>(bolt->find_faces("F3:thread(F2:side(c1))").size());
    CHECK(count > 20);
    // Each piece's first name from the nearer end, each place once.
    int named = 0;
    double low_z = 0.0;
    double high_z = 0.0;
    double lowest = 100.0;
    double highest = -100.0;
    for (int i = 0; i < bolt->face_count(); ++i) {
      const NameList& names = bolt->face_names(i);
      if (!face_matches(names, "F3:thread(F2:side(c1))")) {
        continue;
      }
      const std::string& first = names.front();
      const bool from_low = first.rfind(low, 0) == 0;
      CHECK(from_low || first.rfind(high, 0) == 0);
      const int place = std::stoi(first.substr(first.find('#') + 1));
      CHECK(2 * place <= count);
      ++named;
      GProp_GProps properties;
      BRepGProp::SurfaceProperties(bolt->face(i), properties);
      const double z = properties.CentreOfMass().Z();
      lowest = std::min(lowest, z);
      highest = std::max(highest, z);
      if (first == low + "0") {
        low_z = z;
      }
      if (first == high + "0") {
        high_z = z;
      }
    }
    CHECK(named == count);
    CHECK(bolt->find_faces(low + "0").size() == 1);
    CHECK(bolt->find_faces(high + "0").size() == 1);
    // The end pieces at the ends: the face's cylinder's axis points down
    // here, so its high end, from which the part is measured, is the rod's
    // base, and the high end's piece lies 2 above it.
    CHECK(near(high_z, 2.0, 1e-6) && near(high_z, lowest, 1e-6));
    CHECK(near(low_z, 2.0 + length, 1e-6) && near(low_z, highest, 1e-6));
    // The edges with the plain face at both ends, by the same names.
    CHECK(!bolt->find_edges("E{F2:side(c1)|" + high + "0}").empty());
    CHECK(!bolt->find_edges("E{F2:side(c1)|" + low + "0}").empty());
  }
}

// The point at radius `r` from the Z axis, `degrees` about it from X, at
// height `z`.
gp_Pnt polar(double r, double degrees, double z) {
  const double a = degrees * kPi / 180.0;
  return gp_Pnt(r * std::cos(a), r * std::sin(a), z);
}

// The angle about the Z axis (degrees, 0 to 360) where the groove of a
// right-hand internal thread of `pitch` at angle 0, threaded from z = 0,
// has its middle at the pitch diameter at height `z`: it lies 3/4 pitch up
// at angle 0 and rises a pitch a turn.
double internal_groove_at(double pitch, double z) {
  const double turns = (z - 0.75 * pitch) / pitch;
  return 360.0 * (turns - std::floor(turns));
}

void test_thread_runs_out_into_a_countersink() {
  // (mitcad#1300) A Ø41 bore over z 0 … 15 through a plate 25 thick, a
  // 90-degree countersink above it (the cone from radius 20.5 at z = 15 to
  // 30.5 at the top), M45x3 internal over the whole bore. Past the bore's
  // top the cone lies beyond the crest (radius 20.876) everywhere: the
  // grooves run out into it by a pitch instead of stopping at z = 15 and
  // leaving the cone's material between radius 20.5 and the major radius
  // 22.5 over z 15 … 17 as a flat, unthreaded lip.
  const double pitch = 3.0;
  const Diameters m45 = basic(45, pitch);
  const ShapePtr plate = extrude("F2", {rectangle(1, -50, -50, 100, 100)}, 0, 25);
  HoleSpec sink;
  sink.feature = "F3";
  sink.positions = {gp_Ax1(gp_Pnt(0, 0, 25), gp_Dir(0, 0, -1))};
  sink.type = HoleType::Countersink;
  sink.diameter = 41;
  sink.countersink_diameter = 61;
  sink.countersink_angle = kPi / 2.0;
  sink.extent = HoleExtent::ThroughAll;
  sink.bodies = {plate};
  const BooleanResult drilled = boolean(BooleanOp::Cut, {plate.get()}, *hole_tool(sink));
  CHECK(drilled.pieces.size() == 1);
  const ShapePtr nut = drilled.pieces.at(0).shape;
  const ThreadSpec spec = spec_of("F4", "F3:hole0.wall", pitch, m45);
  const ShapePtr threaded = modeled_thread(*nut, spec);
  CHECK(BRepCheck_Analyzer(threaded->occt()).IsValid());
  // Where the grooves pass above the bore's top, in the cone's material
  // (the cone at radius 21 at z = 15.5, 22 at z = 16.5), nothing is left.
  const gp_Pnt lip_low = polar(21.3, internal_groove_at(pitch, 15.5), 15.5);
  const gp_Pnt lip_high = polar(22.2, internal_groove_at(pitch, 16.5), 16.5);
  CHECK(inside(*nut, lip_low) && inside(*nut, lip_high));
  CHECK(!inside(*threaded, lip_low));
  CHECK(!inside(*threaded, lip_high));
  // The tooth at the bore's top between them stays.
  CHECK(inside(*threaded, polar(21.3, internal_groove_at(pitch, 16.5), 15.0)));
  // Within the bore, the thread as before: a groove and a tooth halfway.
  CHECK(!inside(*threaded, polar(21.3, internal_groove_at(pitch, 7.5), 7.5)));
  CHECK(inside(*threaded, polar(21.3, internal_groove_at(pitch, 7.5), 9.0)));

  // The ends as cut before (an import that keeps them, `flat_ends`): the
  // grooves stop at z = 15, the lip stays, and the bore loses exactly the
  // profile over its 15 mm.
  ThreadSpec flat = spec;
  flat.flat_ends = true;
  const ShapePtr lipped = modeled_thread(*nut, flat);
  CHECK(inside(*lipped, lip_low));
  CHECK(inside(*lipped, lip_high));
  const double bore = kPi * 20.5 * 20.5;
  CHECK_NEAR_TOL(volume(*lipped), volume(*nut) - 15 * (nut_hole_per_mm(pitch, m45) - bore), 2e-5);
  // The run-out takes the grooves' share of the lip's ring.
  CHECK(volume(*lipped) - volume(*threaded) > 20.0);

  // Chamfer Ends asked for both ends: only the plate's bottom, the free
  // mouth, is countersunk; the cone at the top is its chamfer already, and
  // the grooves still run out into it.
  ThreadSpec chamfered = spec;
  chamfered.chamfer = true;
  chamfered.chamfer_angle = kPi / 4.0;
  chamfered.chamfer_diameter = m45.major + pitch / 10.0;
  chamfered.chamfer_ends = {{true, true}};
  const ShapePtr sunk = modeled_thread(*nut, chamfered);
  const bool low = !sunk->find_faces("F4:thread_chamfer_low(F3:hole0.wall)").empty();
  const bool high = !sunk->find_faces("F4:thread_chamfer_high(F3:hole0.wall)").empty();
  CHECK(low != high);
  CHECK(!inside(*sunk, lip_low));
  CHECK(!inside(*sunk, lip_high));
  CHECK(!inside(*sunk, polar(m45.major / 2.0 + 0.1, 0, 1e-3)));

  // A blind bore with a flat floor: its material lies past the bore's end
  // inside the crest, so the grooves stop at the floor as before. The
  // same bore 15 deep from the top of a block 25 high: exactly the profile
  // over the 15 mm, with flat ends or without.
  const ShapePtr block = extrude("F2", {rectangle(1, -50, -50, 100, 100)}, 0, 25);
  HoleSpec blind;
  blind.feature = "F3";
  blind.positions = {gp_Ax1(gp_Pnt(0, 0, 25), gp_Dir(0, 0, -1))};
  blind.diameter = 41;
  blind.flat = true;
  blind.extent = HoleExtent::Distance;
  blind.depth = 15;
  blind.bodies = {block};
  const BooleanResult bored = boolean(BooleanOp::Cut, {block.get()}, *hole_tool(blind));
  CHECK(bored.pieces.size() == 1);
  const ShapePtr cup = bored.pieces.at(0).shape;
  const ShapePtr floored = modeled_thread(*cup, spec);
  CHECK_NEAR_TOL(volume(*floored), volume(*cup) - 15 * (nut_hole_per_mm(pitch, m45) - bore), 2e-5);
  CHECK_NEAR_TOL(volume(*floored), volume(*modeled_thread(*cup, flat)), 1e-9);
  // The floor is whole under the grooves.
  CHECK(inside(*floored, polar(21.3, internal_groove_at(pitch, 9.5), 9.5)));
}

void test_thread_ends_at_a_short_cone() {
  // (mitcad#4160, mitcad#4195) A rod of a G 1 thread's major diameter 20
  // long whose top ends in a 45-degree chamfer 0.22 mm long, a tenth of the
  // pitch: past the threaded face's end the body goes on only in that cone,
  // inside the crest, where the grooves would reach. With flat ends (as the
  // .f3d import cuts them) the end is not free: the grooves stop at the
  // face's end (z = 19.78) and the cone stays whole. Without, the cone
  // opens away from the thread past the crest and the grooves run out into
  // it, taking their share of its material.
  const double flank = 27.5 * kPi / 180.0;
  const double pitch = 25.4 / 11.0;
  const Diameters g1{33.069, 30.291, 31.68};
  const ShapePtr rod = chamfered_rod(g1.major / 2.0, 0.22);
  ThreadSpec spec = spec_of("F5", "F2:side(c1)", pitch, g1);
  spec.flank_angle = flank;
  ThreadSpec flat = spec;
  flat.flat_ends = true;
  const ShapePtr stopped = modeled_thread(*rod, flat);
  const ShapePtr run = modeled_thread(*rod, spec);
  CHECK(BRepCheck_Analyzer(stopped->occt()).IsValid());
  CHECK(BRepCheck_Analyzer(run->occt()).IsValid());
  // In the cone (radius 16.41 at z = 19.9), between the minor radius
  // 15.15 and the major 16.53, all round.
  int cut_stopped = 0;
  int cut_run = 0;
  for (int k = 0; k < 16; ++k) {
    const gp_Pnt in_cone = polar(16.0, 22.5 * k, 19.9);
    CHECK(inside(*rod, in_cone));
    cut_stopped += inside(*stopped, in_cone) ? 0 : 1;
    cut_run += inside(*run, in_cone) ? 0 : 1;
  }
  CHECK(cut_stopped == 0);
  CHECK(cut_run > 0);
  // The run-out takes the grooves' share of the cone's 0.22 mm: some
  // 13 mm3.
  CHECK(volume(*stopped) - volume(*run) > 5.0);
  // Within the face, the thread either way: a groove somewhere round at
  // half its length.
  int cut_middle = 0;
  for (int k = 0; k < 16; ++k) {
    cut_middle += inside(*stopped, polar(16.0, 22.5 * k, 10.0)) ? 0 : 1;
  }
  CHECK(cut_middle > 0);
}

void test_thread_runs_out_along_its_chamfers() {
  // (mitcad#1300) A partial thread with Chamfer Ends: at an end inside its
  // face the chamfer is the run-out. M45x3 10 long in the middle of a Ø41
  // bore 15 deep (z 2.5 … 12.5): past each end the grooves go on inside
  // the 45-degree cone that narrows from the major radius 22.5 at the end
  // to the bore's 20.5, 2 mm further, and so does the cut of the bore to
  // the minor radius 20.876 (a chamfer of that step).
  const double pitch = 3.0;
  const Diameters m45 = basic(45, pitch);
  const ShapePtr plate = extrude("F2", {rectangle(1, -50, -50, 100, 100)}, 0, 15);
  const ShapePtr drill = extrude("F3", {circle(5, 0, 0, 20.5)}, -1, 16);
  const BooleanResult drilled = boolean(BooleanOp::Cut, {plate.get()}, *drill);
  CHECK(drilled.pieces.size() == 1);
  const ShapePtr nut = drilled.pieces.at(0).shape;
  ThreadSpec spec = spec_of("F4", "F3:side(c5)", pitch, m45);
  spec.full_length = false;
  spec.length = 10;
  spec.offset = 2.5;
  spec.chamfer = true;
  spec.chamfer_angle = kPi / 4.0;
  spec.chamfer_diameter = m45.major + pitch / 10.0;
  spec.chamfer_ends = {{true, true, true, true}};
  const ShapePtr threaded = modeled_thread(*nut, spec);
  CHECK(BRepCheck_Analyzer(threaded->occt()).IsValid());
  // Neither end is free: no chamfer's cone of its own.
  CHECK(threaded->find_faces("F4:thread_chamfer_low(F3:side(c5))").empty());
  CHECK(threaded->find_faces("F4:thread_chamfer_high(F3:side(c5))").empty());
  // Half a millimetre past each end the cone is at radius 22: the groove
  // is cut inside it, the material outside it stays.
  for (const double z : {2.0, 13.0}) {
    const double groove = internal_groove_at(pitch, z);
    CHECK(inside(*nut, polar(21.3, groove, z)));
    CHECK(!inside(*threaded, polar(21.3, groove, z)));
    CHECK(inside(*threaded, polar(22.2, groove, z)));
  }
  // The step from the bore to the minor radius: cut inside the cone (at
  // radius 21 a millimetre and a half past the end), the bore untouched
  // where the cone has passed it (radius 20.3, 2.2 past).
  for (const double z : {1.0, 14.0}) {
    CHECK(!inside(*threaded, polar(20.7, 0, z)));
  }
  for (const double z : {0.3, 14.7}) {
    CHECK(inside(*threaded, polar(20.7, 0, z)));
  }

  // Without the run-outs the ends stay flat, as before: the bore's
  // material past them is whole.
  ThreadSpec plain = spec;
  plain.chamfer_ends = {{true, true}};
  const ShapePtr flat = modeled_thread(*nut, plain);
  for (const double z : {2.0, 13.0}) {
    CHECK(inside(*flat, polar(21.3, internal_groove_at(pitch, z), z)));
  }
  CHECK(inside(*flat, polar(20.7, 0, 1.0)));
  const double bore = kPi * 20.5 * 20.5;
  CHECK_NEAR_TOL(volume(*flat), volume(*nut) - 10 * (nut_hole_per_mm(pitch, m45) - bore), 2e-5);
  CHECK(volume(*flat) - volume(*threaded) > 5.0);
  // `flat_ends` keeps them flat too.
  ThreadSpec kept = spec;
  kept.flat_ends = true;
  CHECK_NEAR_TOL(volume(*modeled_thread(*nut, kept)), volume(*flat), 1e-9);

  // An external thread: M10x1.5 8 long on a 10 mm rod 20 long (z 6 … 14).
  // Past each end the grooves go on outside the cone that widens from the
  // minor radius at the end to the rod's 5: half a millimetre past, at
  // radius 4.688, a groove's material at 4.85 is cut, at 4.5 it stays.
  const Diameters m10 = basic(10, 1.5);
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 5)}, 0, 20);
  ThreadSpec shaft = spec_of("F3", "F2:side(c1)", 1.5, m10);
  shaft.full_length = false;
  shaft.length = 8;
  shaft.offset = 6;
  shaft.chamfer = true;
  shaft.chamfer_angle = kPi / 4.0;
  shaft.chamfer_diameter = m10.minor - 0.15;
  shaft.chamfer_ends = {{true, true, true, true}};
  const ShapePtr bolt = modeled_thread(*rod, shaft);
  CHECK(BRepCheck_Analyzer(bolt->occt()).IsValid());
  // The groove of a right-hand external thread at angle 0 lies a quarter
  // pitch up at angle 0: its middle at z is a quarter turn earlier than an
  // internal one's.
  for (const double z : {5.5, 14.5}) {
    const double turns = (z - 0.25 * 1.5) / 1.5;
    const double groove = 360.0 * (turns - std::floor(turns));
    CHECK(!inside(*bolt, polar(4.85, groove, z)));
    CHECK(inside(*bolt, polar(4.5, groove, z)));
  }
  ThreadSpec square = shaft;
  square.chamfer_ends = {{true, true}};
  const ShapePtr squared = modeled_thread(*rod, square);
  CHECK_NEAR_TOL(volume(*squared), 12 * kPi * 25 + 8 * bolt_per_mm(1.5, m10), 2e-5);
  CHECK(volume(*squared) - volume(*bolt) > 1.0);
}

// Whether modeled_thread refuses the spec on the body with an invalid
// argument.
bool refused(const Shape& body, const ThreadSpec& spec) {
  try {
    (void)modeled_thread(body, spec);
  } catch (const std::invalid_argument&) {
    return true;
  }
  return false;
}

void test_thread_fades_out() {
  // (mitcad#3136) A partial thread's fade: past the end of its part the
  // grooves taper out to the face over the fade's length along the axis,
  // inside the cone from the root at the end to the face. M45x3 8 long in
  // a Ø41 bore 15 deep (z 5 … 13), fading past its end at z 5: the cone
  // narrows from the major radius 22.5 there to the bore's 20.5 at z 5 -
  // length. The part and the fade's end are given along the axis of the
  // face's cylinder, which may point either way along Z (a hole's wall's
  // points down): z 5 is its low end when it points up, its high end when
  // it points down.
  const double pitch = 3.0;
  const Diameters m45 = basic(45, pitch);
  const ShapePtr plate = extrude("F2", {rectangle(1, -50, -50, 100, 100)}, 0, 15);
  const ShapePtr drill = extrude("F3", {circle(5, 0, 0, 20.5)}, -1, 16);
  const BooleanResult drilled = boolean(BooleanOp::Cut, {plate.get()}, *drill);
  CHECK(drilled.pieces.size() == 1);
  const ShapePtr nut = drilled.pieces.at(0).shape;
  const CylinderFace bore = face_cylinder(*nut, "F3:side(c5)");
  CHECK(near(bore.length, 15.0) && bore.internal);
  const bool bore_down = bore.axis.Direction().Z() < 0.0;
  ThreadSpec spec = spec_of("F4", "F3:side(c5)", pitch, m45);
  spec.full_length = false;
  spec.length = 8;
  // From the cylinder's high end: z 0 (down) or z 15 (up), to z 5 … 13.
  spec.offset = bore_down ? 5 : 2;
  spec.fade_ends = {{!bore_down, bore_down}};
  // A fade 2 long: the cone at radius 21.5 a millimetre past the end, past
  // the bore 2 past it.
  spec.fade_length = 2;
  const ShapePtr short_fade = modeled_thread(*nut, spec);
  CHECK(BRepCheck_Analyzer(short_fade->occt()).IsValid());
  CHECK(!short_fade->find_faces("F4:thread(F3:side(c5))").empty());
  // A fade 4 long: the cone at radius 22 a millimetre past the end, 21.4
  // at 2.2 past it.
  spec.fade_length = 4;
  const ShapePtr long_fade = modeled_thread(*nut, spec);
  CHECK(BRepCheck_Analyzer(long_fade->occt()).IsValid());
  const double past1 = internal_groove_at(pitch, 4.0);
  // A millimetre past the end the groove is cut inside the cone and stays
  // outside it: deeper along the longer fade.
  CHECK(inside(*nut, polar(21.3, past1, 4.0)));
  CHECK(!inside(*short_fade, polar(21.3, past1, 4.0)));
  CHECK(!inside(*long_fade, polar(21.3, past1, 4.0)));
  CHECK(inside(*short_fade, polar(21.7, past1, 4.0)));
  CHECK(!inside(*long_fade, polar(21.7, past1, 4.0)));
  CHECK(inside(*long_fade, polar(22.2, past1, 4.0)));
  // 2.2 past the end the short fade has ended (the step from the bore to
  // the minor radius is whole); the long one still cuts it.
  CHECK(inside(*short_fade, polar(20.7, 0, 2.8)));
  CHECK(!inside(*long_fade, polar(20.7, 0, 2.8)));
  // The other end stays flat: the groove's material past it is whole.
  CHECK(inside(*long_fade, polar(21.3, internal_groove_at(pitch, 13.5), 13.5)));
  CHECK(volume(*nut) - volume(*long_fade) > volume(*nut) - volume(*short_fade));
  // A fade must lie on the face: 6 long it would run past the bore's end
  // (5 past the thread); a thread over the whole face cannot fade.
  spec.fade_length = 6;
  CHECK(refused(*nut, spec));
  ThreadSpec whole = spec;
  whole.full_length = true;
  whole.fade_length = 2;
  CHECK(refused(*nut, whole));

  // An external thread: M10x1.5 8 long on a 10 mm rod 20 long (z 6 … 14),
  // fading past its end at z 14 over 2.5 pitches (3.75): the cone widens
  // from the minor radius 4.188 at z 14 to the rod's 5 at z 17.75. (z 14 is
  // the part's high end along the cylinder's axis when it points up, its
  // low end when it points down; the part lies 6 from either end.)
  const Diameters m10 = basic(10, 1.5);
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 5)}, 0, 20);
  const CylinderFace side = face_cylinder(*rod, "F2:side(c1)");
  CHECK(near(side.length, 20.0) && !side.internal);
  const bool rod_down = side.axis.Direction().Z() < 0.0;
  ThreadSpec shaft = spec_of("F3", "F2:side(c1)", 1.5, m10);
  shaft.full_length = false;
  shaft.length = 8;
  shaft.offset = 6;
  shaft.fade_ends = {{rod_down, !rod_down}};
  shaft.fade_length = 3.75;
  const ShapePtr bolt = modeled_thread(*rod, shaft);
  CHECK(BRepCheck_Analyzer(bolt->occt()).IsValid());
  const auto groove = [](double z) {
    const double turns = (z - 0.25 * 1.5) / 1.5;
    return 360.0 * (turns - std::floor(turns));
  };
  // A millimetre past the end (the cone at 4.405) a groove's material at
  // 4.85 is cut, the core at 4.3 stays; past the fade (z 18.5) the rod is
  // whole; the low end stays flat.
  CHECK(!inside(*bolt, polar(4.85, groove(15.0), 15.0)));
  CHECK(inside(*bolt, polar(4.3, groove(15.0), 15.0)));
  CHECK(inside(*bolt, polar(4.85, groove(18.5), 18.5)));
  CHECK(inside(*bolt, polar(4.85, groove(5.5), 5.5)));
}

// A thread undercut of ISO 4755's or IS 1369-3's row (mitcad#3137) on a
// spec: `width`, the bottom's `diameter`, the corner's `radius`, at 30
// degrees, at the ends (low, high) along the axis of the face's cylinder.
void set_undercut(ThreadSpec& spec, double width, double diameter, double radius, bool low, bool high) {
  spec.undercut_width = width;
  spec.undercut_diameter = diameter;
  spec.undercut_radius = radius;
  spec.undercut_angle = kPi / 6.0;
  spec.undercut_ends = {{low, high}};
}

void test_thread_undercuts() {
  // (mitcad#3137) An M6x1 external thread on a 6 mm shank 20 long (z 0 …
  // 20) under a 12 mm head (z -6 … 0), over the whole shank, with ISO
  // 4755's undercut for pitch 1 at the shoulder: 3 wide (g2), 4.4 across
  // (dg = d - 1.6), r 0.6. The groove takes z 0 … 3: from the face at z 3
  // along the 30-degree transition down to radius 2.2 at z 1.614, the
  // bottom to z 0.6, the corner's arc (centre z 0.6, radius 2.8) up to the
  // shoulder at radius 2.8.
  const ShapePtr head = extrude("F1", {circle(1, 0, 0, 6)}, -6, 0);
  const ShapePtr shank = extrude("F2", {circle(2, 0, 0, 3)}, 0, 20);
  const BooleanResult joined = boolean(BooleanOp::Join, {head.get()}, *shank);
  CHECK(joined.pieces.size() == 1);
  const ShapePtr screw = joined.pieces.at(0).shape;
  const Diameters m6 = basic(6, 1.0);
  // The ends are those along the axis of the face's cylinder, which may
  // point either way: the shoulder (z 0) is its low end where it points
  // up.
  const bool up = face_cylinder(*screw, "F2:side(c2)").axis.Direction().Z() > 0.0;
  // A cosmetic thread: the groove alone, its width and diameter within
  // 0.01 mm at four angles.
  ThreadSpec cosmetic = spec_of("F3", "F2:side(c2)", 1.0, m6);
  cosmetic.groove = false;
  set_undercut(cosmetic, 3.0, 4.4, 0.6, up, !up);
  const ShapePtr grooved = modeled_thread(*screw, cosmetic);
  CHECK(BRepCheck_Analyzer(grooved->occt()).IsValid());
  CHECK(!grooved->find_faces("F3:thread_undercut(F2:side(c2))").empty());
  for (const double a : {0.0, 90.0, 180.0, 270.0}) {
    // The bottom at radius 2.2.
    CHECK(inside(*grooved, polar(2.19, a, 1.0)));
    CHECK(!inside(*grooved, polar(2.21, a, 1.0)));
    // The transition meets the face 3 from the shoulder.
    CHECK(inside(*grooved, polar(2.995, a, 3.01)));
    CHECK(!inside(*grooved, polar(2.995, a, 2.99)));
    // The corner rounded by 0.6 (the arc at radius 2.468 at z 0.1), the
    // shoulder whole.
    CHECK(inside(*grooved, polar(2.43, a, 0.1)));
    CHECK(!inside(*grooved, polar(2.51, a, 0.1)));
    CHECK(inside(*grooved, polar(2.9, a, -0.01)));
  }
  // The groove's volume (Pappus): the ring between radii 2.2 and 3 over
  // z 0 … 3 (39.207), less the transition's triangle (0.554 mm2 at radius
  // 2.467: 8.590) and the corner's fillet (0.0773 mm2 at radius 2.334:
  // 1.133).
  CHECK_NEAR_TOL(volume(*screw) - volume(*grooved), 29.484, 1e-3);

  // The modelled thread runs into the groove: the same bottom, the core
  // whole under the thread, the body valid.
  ThreadSpec modelled = spec_of("F3", "F2:side(c2)", 1.0, m6);
  set_undercut(modelled, 3.0, 4.4, 0.6, up, !up);
  const ShapePtr threaded = modeled_thread(*screw, modelled);
  CHECK(BRepCheck_Analyzer(threaded->occt()).IsValid());
  CHECK(!threaded->find_faces("F3:thread(F2:side(c2))").empty());
  CHECK(!threaded->find_faces("F3:thread_undercut(F2:side(c2))").empty());
  for (const double a : {0.0, 120.0, 240.0}) {
    CHECK(inside(*threaded, polar(2.19, a, 1.0)));
    CHECK(!inside(*threaded, polar(2.21, a, 1.0)));
    CHECK(inside(*threaded, polar(2.3, a, 8.0)));
  }
  // Without the undercut the thread is as it was: no groove's faces.
  const ShapePtr plain = modeled_thread(*screw, spec_of("F3", "F2:side(c2)", 1.0, m6));
  CHECK(plain->find_faces("F3:thread_undercut(F2:side(c2))").empty());
  CHECK(volume(*plain) > volume(*threaded));

  // A groove that does not fit is refused: wider than a thread over the
  // whole face, past the face's end beyond a partial thread's end, or too
  // narrow for its transition and radius.
  ThreadSpec wide = cosmetic;
  wide.undercut_width = 20.0;
  CHECK(refused(*screw, wide));
  ThreadSpec partial = cosmetic;
  partial.full_length = false;
  partial.length = 10;
  partial.offset = 0;
  // (Measured from the top: the high end where the axis points up.)
  partial.high_end = up;
  partial.undercut_width = 11.0;
  CHECK(refused(*screw, partial));
  // (Past the end of a partial thread 10 long from the top: z 7 … 10.)
  partial.undercut_width = 3.0;
  const ShapePtr past = modeled_thread(*screw, partial);
  CHECK(BRepCheck_Analyzer(past->occt()).IsValid());
  CHECK(!inside(*past, polar(2.21, 0, 8.0)));
  CHECK(inside(*past, polar(2.9, 0, 6.9)));
  ThreadSpec narrow = cosmetic;
  narrow.undercut_width = 1.5;
  CHECK(refused(*screw, narrow));

  // An M10x1.5 tapped hole: a blind bore of the minor diameter 8.376
  // (z 0 … 20 in a plate 25 thick), threaded 10 from its mouth, with IS
  // 1369-3's form C recess for pitch 1.5 past the thread: 7.8 wide (g2),
  // 10.5 across (dg = d + 0.5), r 0.8. The recess takes z 10 … 17.8: from
  // the bore at z 10 out along the transition to radius 5.25 at z 11.84,
  // the bottom to z 17, the corner's arc down to radius 4.45 at z 17.8.
  const Diameters m10 = basic(10, 1.5);
  const double bore = m10.minor / 2.0;
  const ShapePtr plate = extrude("F2", {rectangle(1, -15, -15, 30, 30)}, 0, 25);
  const ShapePtr drill = extrude("F3", {circle(5, 0, 0, bore)}, -1, 20);
  const BooleanResult drilled = boolean(BooleanOp::Cut, {plate.get()}, *drill);
  CHECK(drilled.pieces.size() == 1);
  const ShapePtr block = drilled.pieces.at(0).shape;
  // The mouth (z 0) is the bore's low end where its cylinder's axis points
  // up, the recess at the other end.
  const bool bore_up = face_cylinder(*block, "F3:side(c5)").axis.Direction().Z() > 0.0;
  ThreadSpec tapped = spec_of("F4", "F3:side(c5)", 1.5, m10);
  tapped.groove = false;
  tapped.full_length = false;
  tapped.length = 10;
  tapped.offset = 0;
  tapped.high_end = !bore_up;
  set_undercut(tapped, 7.8, 10.5, 0.8, !bore_up, bore_up);
  const ShapePtr recessed = modeled_thread(*block, tapped);
  CHECK(BRepCheck_Analyzer(recessed->occt()).IsValid());
  CHECK(!recessed->find_faces("F4:thread_undercut(F3:side(c5))").empty());
  for (const double a : {0.0, 90.0, 180.0, 270.0}) {
    // The bottom at radius 5.25.
    CHECK(!inside(*recessed, polar(5.24, a, 14.0)));
    CHECK(inside(*recessed, polar(5.26, a, 14.0)));
    // Its far end 17.8 from the mouth, the transition starting at the
    // thread's end, 10 from it.
    CHECK(!inside(*recessed, polar(4.3, a, 17.79)));
    CHECK(inside(*recessed, polar(4.3, a, 17.81)));
    CHECK(inside(*recessed, polar(bore + 0.004, a, 9.99)));
    CHECK(!inside(*recessed, polar(bore + 0.004, a, 10.01)));
  }
  // Modelled, the recess past the thread's grooves; form D's 5.6 wide.
  ThreadSpec tapped_modelled = tapped;
  tapped_modelled.groove = true;
  tapped_modelled.undercut_width = 5.6;
  const ShapePtr nut = modeled_thread(*block, tapped_modelled);
  CHECK(BRepCheck_Analyzer(nut->occt()).IsValid());
  CHECK(!nut->find_faces("F4:thread(F3:side(c5))").empty());
  CHECK(!inside(*nut, polar(5.24, 0, 13.0)));
  CHECK(!inside(*nut, polar(4.3, 0, 15.59)));
  CHECK(inside(*nut, polar(4.3, 0, 15.61)));
  // Past the bore's end (10 left past the thread) a recess 11 wide is
  // refused.
  tapped.undercut_width = 11.0;
  CHECK(refused(*block, tapped));
}

// The lowest and the highest Z of the faces of `shape` named `name`
// (mitcad#5242); false where it has none.
bool z_span(const Shape& shape, const std::string& name, double& low, double& high) {
  Bnd_Box box;
  for (const int i : shape.find_faces(name)) {
    BRepBndLib::AddOptimal(shape.face(i), box, false, false);
  }
  if (box.IsVoid()) {
    return false;
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  box.Get(x0, y0, low, x1, y1, high);
  return true;
}

// How many of the faces of `shape` named `name` are planes square to the Z
// axis (mitcad#5242): a groove's flat end.
int flat_ends_named(const Shape& shape, const std::string& name) {
  int count = 0;
  for (const int i : shape.find_faces(name)) {
    const BRepAdaptor_Surface surface(shape.face(i));
    if (surface.GetType() == GeomAbs_Plane &&
        surface.Plane().Axis().Direction().IsParallel(gp_Dir(0.0, 0.0, 1.0), 1e-6)) {
      ++count;
    }
  }
  return count;
}

// Whether the point at radius `r` and height `z` lies in the body at every
// tenth of a turn's 36 angles (whole), or in none of the grooves there.
bool whole_ring(const Shape& shape, double r, double z) {
  for (int k = 0; k < 36; ++k) {
    if (!inside(shape, polar(r, 10.0 * k, z))) {
      return false;
    }
  }
  return true;
}

void test_thread_undercuts_take_the_grooves() {
  // (mitcad#5242) A modelled thread's grooves meet its undercut: past an
  // end inside the face they run into the transition, a tenth of a pitch
  // past where it reaches the root, with no flat wall left at the
  // thread's end; they never reach the corner's radius or the shoulder or
  // floor beyond it. `undercut_flat_ends` keeps them as cut before.
  //
  // The M6x1 screw of test_thread_undercuts: a 6 mm shank (z 0 … 20)
  // under a 12 mm head, the root at radius 2.459, ISO 4755's groove (3
  // wide, 4.4 across, r 0.6) at an end.
  const ShapePtr head = extrude("F1", {circle(1, 0, 0, 6)}, -6, 0);
  const ShapePtr shank = extrude("F2", {circle(2, 0, 0, 3)}, 0, 20);
  const BooleanResult joined = boolean(BooleanOp::Join, {head.get()}, *shank);
  CHECK(joined.pieces.size() == 1);
  const ShapePtr screw = joined.pieces.at(0).shape;
  const Diameters m6 = basic(6, 1.0);
  const std::string thread_faces = "F3:thread(F2:side(c2))";
  const bool up = face_cylinder(*screw, "F2:side(c2)").axis.Direction().Z() > 0.0;
  double low = 0.0;
  double high = 0.0;

  // The reporter's first case: a thread 10 long from the top (z 10 … 20),
  // the groove past its end (z 7 … 10; the transition from the crest at z
  // 10 reaches the root at z 9.062).
  ThreadSpec partial = spec_of("F3", "F2:side(c2)", 1.0, m6);
  partial.full_length = false;
  partial.length = 10;
  partial.offset = 0;
  partial.high_end = up;
  set_undercut(partial, 3.0, 4.4, 0.6, up, !up);
  const ShapePtr runs_in = modeled_thread(*screw, partial);
  CHECK(BRepCheck_Analyzer(runs_in->occt()).IsValid());
  CHECK(!runs_in->find_faces(thread_faces).empty());
  ThreadSpec partial_flat = partial;
  partial_flat.undercut_flat_ends = true;
  const ShapePtr stops = modeled_thread(*screw, partial_flat);
  CHECK(BRepCheck_Analyzer(stops->occt()).IsValid());
  // 0.2 below the thread's end, between the root and the transition (at
  // radius 2.885 there): cut by the grooves now, whole all round before
  // (the flat wall the report shows).
  CHECK(!whole_ring(*runs_in, 2.7, 9.8));
  CHECK(whole_ring(*stops, 2.7, 9.8));
  // No groove ends flat: the free top runs out, the other end into the
  // transition.
  CHECK(flat_ends_named(*runs_in, thread_faces) == 0);
  // The grooves take at most the ring between the root and the
  // transition over its 0.938 along the axis (4.21 mm3), about half of it.
  CHECK(volume(*stops) - volume(*runs_in) > 0.3);
  CHECK(volume(*stops) - volume(*runs_in) < 4.3);
  // The groove's bottom and corner as the undercut cuts them.
  CHECK(!inside(*runs_in, polar(2.21, 0, 8.0)));
  CHECK(whole_ring(*runs_in, 2.19, 8.0));
  CHECK(whole_ring(*runs_in, 2.5, 7.05));

  // The reporter's second case: the thread over the whole shank up to the
  // head, the groove the shank's last 3 (z 0 … 3), its corner's arc
  // (centre z 0.6, radius 2.8) at radius 2.56 at z 0.05, above the root:
  // whole now, the grooves ending before the arc; cut by them before.
  ThreadSpec whole = spec_of("F3", "F2:side(c2)", 1.0, m6);
  set_undercut(whole, 3.0, 4.4, 0.6, up, !up);
  const ShapePtr shouldered = modeled_thread(*screw, whole);
  CHECK(BRepCheck_Analyzer(shouldered->occt()).IsValid());
  ThreadSpec whole_flat = whole;
  whole_flat.undercut_flat_ends = true;
  const ShapePtr into_corner = modeled_thread(*screw, whole_flat);
  CHECK(whole_ring(*shouldered, 2.5, 0.05));
  CHECK(!whole_ring(*into_corner, 2.5, 0.05));
  CHECK(whole_ring(*shouldered, 2.9, -0.01));
  // No face of the thread below where the transition reaches the root
  // (z 2.062): none in the corner (z 0 … 0.6).
  CHECK(z_span(*shouldered, thread_faces, low, high));
  CHECK(low > 1.5);
  CHECK(z_span(*into_corner, thread_faces, low, high));
  CHECK(low < 0.6);
  // Only the corner's grooves differ (about 0.24 mm3 of ring).
  CHECK(volume(*shouldered) - volume(*into_corner) > 1e-3);
  CHECK(volume(*shouldered) - volume(*into_corner) < 0.5);

  // Both ends of a thread inside the face: an M6x1 thread 8 long on a rod
  // (z 6 … 14), a groove past each end (z 3 … 6 and 14 … 17). Both run
  // in; the corners at z 3 and 17 stay whole.
  const ShapePtr rod = extrude("F2", {circle(1, 0, 0, 3)}, 0, 20);
  ThreadSpec middle = spec_of("F3", "F2:side(c1)", 1.0, m6);
  middle.full_length = false;
  middle.length = 8;
  middle.offset = 6;
  set_undercut(middle, 3.0, 4.4, 0.6, true, true);
  const ShapePtr both = modeled_thread(*rod, middle);
  CHECK(BRepCheck_Analyzer(both->occt()).IsValid());
  CHECK(!whole_ring(*both, 2.7, 5.8));
  CHECK(!whole_ring(*both, 2.7, 14.2));
  CHECK(whole_ring(*both, 2.5, 3.05));
  CHECK(whole_ring(*both, 2.5, 16.95));
  CHECK(flat_ends_named(*both, "F3:thread(F2:side(c1))") == 0);

  // A tapped hole (the M10x1.5 bore of test_thread_undercuts, z 0 … 20
  // in a plate, the root at radius 5): a thread 10 deep from the mouth
  // with form D's recess past it (z 10 … 15.6, 10.5 across, r 0.8). The
  // transition from the bore at z 10 reaches the root at z 11.41.
  const Diameters m10 = basic(10, 1.5);
  const double bore = m10.minor / 2.0;
  const ShapePtr plate = extrude("F2", {rectangle(1, -15, -15, 30, 30)}, 0, 25);
  const ShapePtr drill = extrude("F3", {circle(5, 0, 0, bore)}, -1, 20);
  const BooleanResult drilled = boolean(BooleanOp::Cut, {plate.get()}, *drill);
  CHECK(drilled.pieces.size() == 1);
  const ShapePtr block = drilled.pieces.at(0).shape;
  const std::string hole_thread = "F4:thread(F3:side(c5))";
  const bool bore_up = face_cylinder(*block, "F3:side(c5)").axis.Direction().Z() > 0.0;
  ThreadSpec tapped = spec_of("F4", "F3:side(c5)", 1.5, m10);
  tapped.full_length = false;
  tapped.length = 10;
  tapped.offset = 0;
  tapped.high_end = !bore_up;
  set_undercut(tapped, 5.6, 10.5, 0.8, !bore_up, bore_up);
  const ShapePtr nut = modeled_thread(*block, tapped);
  CHECK(BRepCheck_Analyzer(nut->occt()).IsValid());
  ThreadSpec tapped_flat = tapped;
  tapped_flat.undercut_flat_ends = true;
  const ShapePtr nut_flat = modeled_thread(*block, tapped_flat);
  // 0.2 past the thread's end, between the transition (radius 4.30) and
  // the root: cut now, whole before.
  CHECK(!whole_ring(*nut, 4.7, 10.2));
  CHECK(whole_ring(*nut_flat, 4.7, 10.2));
  CHECK(flat_ends_named(*nut, hole_thread) == 0);
  CHECK(volume(*nut_flat) - volume(*nut) > 0.3);
  // The recess's far end and corner as before.
  CHECK(!inside(*nut, polar(4.3, 0, 15.59)));
  CHECK(whole_ring(*nut, 4.3, 15.61));

  // The thread over the whole wall down to the floor (z 20), form C's
  // recess the wall's last 7.8 (z 12.2 … 20), its corner's arc (centre z
  // 19.2, radius 4.45) at radius 4.837 at z 19.9: the ring out to the root
  // there whole now, the grooves ending before the arc; cut before.
  ThreadSpec full = spec_of("F4", "F3:side(c5)", 1.5, m10);
  set_undercut(full, 7.8, 10.5, 0.8, !bore_up, bore_up);
  const ShapePtr floored = modeled_thread(*block, full);
  CHECK(BRepCheck_Analyzer(floored->occt()).IsValid());
  ThreadSpec full_flat = full;
  full_flat.undercut_flat_ends = true;
  const ShapePtr floored_flat = modeled_thread(*block, full_flat);
  CHECK(whole_ring(*floored, 4.93, 19.9));
  CHECK(!whole_ring(*floored_flat, 4.93, 19.9));
  CHECK(whole_ring(*floored, 4.0, 20.01));
  CHECK(z_span(*floored, hole_thread, low, high));
  CHECK(high < 19.0);
  CHECK(volume(*floored) - volume(*floored_flat) > 1e-3);
}

// How many solids `shape` holds (mitcad#5586).
int solids_of(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer e(shape.occt(), TopAbs_SOLID); e.More(); e.Next()) {
    ++count;
  }
  return count;
}

// The volume of `shape` beyond the radius `r` from the Z axis between the
// heights `z0` and `z1` (mitcad#5586): outside it, or inside it with
// `inward`.
double volume_beyond(const Shape& shape, double r, bool inward, double z0, double z1) {
  const gp_Ax2 frame(gp_Pnt(0.0, 0.0, z0), gp_Dir(0.0, 0.0, 1.0));
  TopoDS_Shape zone = BRepPrimAPI_MakeCylinder(frame, r, z1 - z0).Shape();
  if (!inward) {
    BRepAlgoAPI_Cut ring(BRepPrimAPI_MakeCylinder(frame, r + 50.0, z1 - z0).Shape(), zone);
    CHECK(ring.IsDone() && !ring.HasErrors());
    zone = ring.Shape();
  }
  BRepAlgoAPI_Common common(shape.occt(), zone);
  CHECK(common.IsDone() && !common.HasErrors());
  GProp_GProps props;
  BRepGProp::VolumeProperties(common.Shape(), props);
  return props.Mass();
}

// How far the faces of `shape` whose heights overlap `z0` … `z1` by more
// than `overlap` reach beyond the radius `r` from the Z axis (mitcad#5616):
// the furthest outside it, or inside it with `inward`; negative where none
// reaches it, minus infinity where no face lies there. Read on the faces'
// edges at 33 points each: the faces at a thread's undercut are coaxial
// cylinders, cones and tori, planes square to the axis (no one of them
// round the axis there) and the grooves' helical flanks, across each of
// which the radius changes monotonically, so that a face's points
// furthest from the crest lie on its edges.
double faces_reach_beyond(const Shape& shape, double r, bool inward, double z0, double z1, double overlap) {
  double reach = -std::numeric_limits<double>::infinity();
  for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(f.Current(), box, false, false);
    if (box.IsVoid()) {
      continue;
    }
    double x0 = 0.0;
    double y0 = 0.0;
    double low = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double high = 0.0;
    box.Get(x0, y0, low, x1, y1, high);
    if (high < z0 + overlap || low > z1 - overlap) {
      continue;
    }
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      const double first = curve.FirstParameter();
      const double last = curve.LastParameter();
      for (int k = 0; k <= 32; ++k) {
        const gp_Pnt p = curve.Value(first + (last - first) * k / 32.0);
        const double radius = std::hypot(p.X(), p.Y());
        reach = std::max(reach, inward ? r - radius : radius - r);
      }
    }
  }
  return reach;
}

// Whether no point at radius `r` and height `z` lies in the body, at every
// tenth of a turn's 36 angles (mitcad#5586).
bool empty_ring(const Shape& shape, double r, double z) {
  for (int k = 0; k < 36; ++k) {
    if (inside(shape, polar(r, 10.0 * k, z))) {
      return false;
    }
  }
  return true;
}

// One thread with an undercut (mitcad#5586), along Z: its crest's radius
// and pitch, the undercut's near end (where its transition leaves the
// material), far end and corner's radius, how far the face lies beyond the
// crest (0 on it), and whether the thread ends inside the face (the
// undercut past its end) or reaches the face's end (the undercut the
// face's last width). With the volume of the thread's teeth over its
// length, for the share of a fin's volume a failure prints (mitcad#5616).
struct UndercutCase {
  std::string name;
  bool internal = false;
  double crest = 0.0;
  double pitch = 0.0;
  double near_end = 0.0;
  double far_end = 0.0;
  double radius = 0.0;
  double beyond = 0.0;
  bool part_end = false;
  double teeth = 0.0;
};

// Whether the thread of `c` leaves no sliver at its undercut's transition
// (mitcad#5586): one valid solid; nothing of it beyond the crest (outside
// an external thread's, inside an internal one's) from a pitch and a half
// inside the thread to where the corner's arc starts; no face there that
// reaches beyond the crest either (mitcad#5616, below); where the face
// lies beyond the crest, no point of the ring between the crest and the
// transition past the thread's end (the fin the report shows); where the
// thread ends inside the face no face of the thread ends flat (the cut
// beyond the crest stopped at the thread's end); and none of the
// thread's faces reaches the corner's arc. A failure prints the volume
// beyond the crest there, also as a share of the teeth's volume, and how
// far the faces there reach beyond it.
//
// The faces (mitcad#5616): a fin's faces are 0.03 to 0.1 of a pitch wide,
// and so are the legitimate tail pieces where the last turn of the
// grooves runs out into the transition, so a face's width does not tell
// them apart. Where they lie does: the tail pieces lie on or inside the
// crest (the cut beyond the crest, the grooves and the transition bound
// them), while a fin stands beyond it, its flanks and its top reaching out
// to the face. So no face whose heights overlap the zone by more than a
// hundredth of a pitch may reach beyond the crest by more than the volume
// check's margin. This also catches a fin whose volume lies under the
// volume check's limit (a millionth of a cubic millimetre) but whose faces
// are still there.
void check_no_fin(const Shape& result, const std::string& faces, const UndercutCase& c) {
  const int before = failures;
  CHECK(BRepCheck_Analyzer(result.occt()).IsValid());
  CHECK(solids_of(result) == 1);
  const double along = c.far_end > c.near_end ? 1.0 : -1.0;
  const double from = c.near_end - along * 1.5 * c.pitch;
  const double to = c.far_end - along * c.radius;
  const double off = 2e-3 * c.pitch;
  const double limit = c.internal ? c.crest - off : c.crest + off;
  const double fin = volume_beyond(result, limit, c.internal, std::min(from, to), std::max(from, to));
  CHECK(fin < 1e-6);
  const double reach = faces_reach_beyond(result, limit, c.internal, std::min(from, to), std::max(from, to),
                                          0.01 * c.pitch);
  CHECK(reach <= 0.0);
  if (c.beyond > 0.0) {
    const double z = c.near_end + along * 0.5 * c.beyond / kTan30;
    CHECK(empty_ring(result, c.internal ? c.crest - 0.25 * c.beyond : c.crest + 0.25 * c.beyond, z));
  }
  if (c.part_end) {
    CHECK(flat_ends_named(result, faces) == 0);
  }
  double low = 0.0;
  double high = 0.0;
  CHECK(z_span(result, faces, low, high));
  if (along < 0.0) {
    CHECK(low > c.far_end + c.radius);
  } else {
    CHECK(high < c.far_end - c.radius);
  }
  if (failures != before) {
    std::printf("  (in the case %s: %.6f mm3 beyond the crest, %.4f %% of the thread's teeth; its faces there reach "
                "%.4f mm beyond the crest)\n",
                c.name.c_str(), fin, c.teeth > 0.0 ? 100.0 * fin / c.teeth : 0.0, std::max(0.0, reach + off));
  }
}

void test_thread_undercuts_leave_no_fin() {
  // (mitcad#5586) A modelled thread with an undercut leaves no fin at the
  // transition. Where the face lies beyond the thread's crest (a shaft
  // drawn at the nominal diameter under a thread of a tolerance class, a
  // bore at the basic minor diameter under a 6H thread), what lies beyond
  // the crest was cut away only up to the thread's end inside the face:
  // the ring between the crest and the 30-degree transition past it stayed,
  // and the grooves cut it into a thin helical fin above the first turn's
  // crest. ISO metric M6x1, M12x1.75 and M20x2.5 with the tables' undercuts
  // (ISO 4755 on a shaft, IS 1369-3's forms C and D in a blind hole), the
  // thread up to the shoulder or the floor and ending inside the face, the
  // face on the crest and beyond it by about the middle of the 6g or 6H
  // tolerance. (Before the fix the cut beyond the crest stopped short only
  // in the six cases with the face beyond the crest and the thread ending
  // inside it, mitcad#5616: where
  // the thread reaches the shoulder or the floor, the cut beyond the crest
  // already ran to the grooves' end, past where the transition reaches the
  // root. Run without the fix, mitcad#5648: those six fail and the other
  // eighteen pass; each of the six fails the volume, face, ring and flat-end
  // checks, its fin 0.006 to 0.11 mm3, 0.010 to 0.022 % of the teeth, its
  // faces reaching out to the face, 0.058, 0.083 and 0.105 mm beyond the
  // crest.)
  struct Size {
    double d;
    double pitch;
    // ISO 4755: d - dg, g2, r; IS 1369-3: dg - d, g2 of forms C and D, r.
    double external_offset;
    double external_width;
    double external_radius;
    double internal_offset;
    double internal_width_c;
    double internal_width_d;
    double internal_radius;
    // The face beyond the crest: 6g's major, 6H's minor diameter, the
    // middles of the tolerances, as radii from the basic ones.
    double beyond;
  };
  const std::array<Size, 3> sizes{{
      {6.0, 1.0, 1.6, 3.0, 0.6, 0.5, 5.2, 3.7, 0.6, 0.058},
      {12.0, 1.75, 2.6, 5.25, 1.0, 0.5, 9.1, 6.4, 1.0, 0.083},
      {20.0, 2.5, 3.6, 7.5, 1.2, 0.5, 13.0, 9.3, 1.2, 0.105},
  }};
  for (const Size& s : sizes) {
    char designation[32];
    std::snprintf(designation, sizeof designation, "M%gx%g", s.d, s.pitch);
    const std::string size = designation;
    const Diameters plain = basic(s.d, s.pitch);
    for (const bool beyond : {false, true}) {
      // A shaft of the nominal diameter under a head, its shoulder at z 0.
      const double length = 2.0 * s.external_width + 8.0 * s.pitch;
      const ShapePtr head = extrude("F1", {circle(1, 0, 0, s.d / 2.0 + 3.0)}, -5, 0);
      const ShapePtr shank = extrude("F2", {circle(2, 0, 0, s.d / 2.0)}, 0, length);
      const BooleanResult joined = boolean(BooleanOp::Join, {head.get()}, *shank);
      CHECK(joined.pieces.size() == 1);
      const ShapePtr screw = joined.pieces.at(0).shape;
      const bool up = face_cylinder(*screw, "F2:side(c2)").axis.Direction().Z() > 0.0;
      const Diameters bolt = beyond ? loosened(plain, s.beyond, false) : plain;
      const double groove = s.d - s.external_offset;
      for (const bool part_end : {false, true}) {
        ThreadSpec spec = spec_of("F3", "F2:side(c2)", s.pitch, bolt);
        set_undercut(spec, s.external_width, groove, s.external_radius, up, !up);
        // Ending inside the face: the top half from the top, the undercut
        // past its end.
        double near_end = s.external_width;
        if (part_end) {
          spec.full_length = false;
          spec.length = length / 2.0;
          spec.offset = 0.0;
          spec.high_end = up;
          near_end = length / 2.0;
        }
        UndercutCase c;
        c.name = size + (beyond ? " shaft beyond the crest" : " shaft on the crest") +
                 (part_end ? ", the thread ending inside the face" : ", the thread up to the shoulder");
        c.crest = bolt.major / 2.0;
        c.pitch = s.pitch;
        c.near_end = near_end;
        c.far_end = near_end - s.external_width;
        c.radius = s.external_radius;
        c.beyond = beyond ? s.d / 2.0 - c.crest : 0.0;
        c.part_end = part_end;
        c.teeth = teeth_per_mm(s.pitch, bolt, false) * (length - near_end);
        check_no_fin(*modeled_thread(*screw, spec), "F3:thread(F2:side(c2))", c);
      }

      // A blind bore of the basic minor diameter from the mouth at z 0 to
      // the floor, form C's recess where the thread reaches the floor,
      // form D's past a thread ending inside the wall.
      const double depth = 2.0 * s.internal_width_c + 4.0 * s.pitch;
      const ShapePtr plate =
          extrude("F2", {rectangle(1, -2.0 * s.d, -2.0 * s.d, 4.0 * s.d, 4.0 * s.d)}, 0, depth + 5.0);
      const ShapePtr drill = extrude("F3", {circle(5, 0, 0, plain.minor / 2.0)}, -1, depth);
      const BooleanResult drilled = boolean(BooleanOp::Cut, {plate.get()}, *drill);
      CHECK(drilled.pieces.size() == 1);
      const ShapePtr block = drilled.pieces.at(0).shape;
      const bool bore_up = face_cylinder(*block, "F3:side(c5)").axis.Direction().Z() > 0.0;
      const Diameters nut = beyond ? loosened(plain, s.beyond, true) : plain;
      const double recess = s.d + s.internal_offset;
      for (const bool part_end : {false, true}) {
        ThreadSpec spec = spec_of("F4", "F3:side(c5)", s.pitch, nut);
        const double width = part_end ? s.internal_width_d : s.internal_width_c;
        set_undercut(spec, width, recess, s.internal_radius, !bore_up, bore_up);
        double near_end = depth - width;
        if (part_end) {
          spec.full_length = false;
          spec.length = depth - width - s.pitch;
          spec.offset = 0.0;
          spec.high_end = !bore_up;
          near_end = spec.length;
        }
        UndercutCase c;
        c.name = size + (beyond ? " hole beyond the crest" : " hole on the crest") +
                 (part_end ? ", the thread ending inside the wall" : ", the thread down to the floor");
        c.internal = true;
        c.crest = nut.minor / 2.0;
        c.pitch = s.pitch;
        c.near_end = near_end;
        c.far_end = near_end + width;
        c.radius = s.internal_radius;
        c.beyond = beyond ? c.crest - plain.minor / 2.0 : 0.0;
        c.part_end = part_end;
        c.teeth = teeth_per_mm(s.pitch, nut, true) * near_end;
        check_no_fin(*modeled_thread(*block, spec), "F4:thread(F3:side(c5))", c);
      }
    }
  }
}

} // namespace

// The suite's parts thread.1-thread.3 (test_main.cpp), each a ctest of its
// own so that they run beside each other (mitcad#870). Every test is in
// exactly one part; the slow ones (the large body, the taper pipe threads,
// the rounding along a thread, the parallel tools) are in different parts.
// guarded() prints the time of each test of a second or more, for moving a
// line when the parts drift apart.
void thread_tests_1() {
  guarded("test_bolt", test_bolt);
  guarded("test_bolt_profiles", test_bolt_profiles);
  guarded("test_shoulder_and_partial", test_shoulder_and_partial);
  guarded("test_large_body", test_large_body);
  guarded("test_thread_pieces_join_smoothly", test_thread_pieces_join_smoothly);
  guarded("test_custom_pitch", test_custom_pitch);
  guarded("test_thread_runs_out_into_a_countersink", test_thread_runs_out_into_a_countersink);
  guarded("test_thread_ends_at_a_short_cone", test_thread_ends_at_a_short_cone);
  guarded("test_whitworth_threads", test_whitworth_threads);
}

void thread_tests_2() {
  guarded("test_taper_pipe_threads", test_taper_pipe_threads);
  guarded("test_tapped_holes", test_tapped_holes);
  guarded("test_sized_chamfered_end", test_sized_chamfered_end);
  guarded("test_rounding_along_a_thread_keeps_its_pieces", test_rounding_along_a_thread_keeps_its_pieces);
  guarded("test_thread_faces_close_together_in_order", test_thread_faces_close_together_in_order);
  guarded("test_multi_start_threads", test_multi_start_threads);
  guarded("test_thread_under_a_serrated_head", test_thread_under_a_serrated_head);
  guarded("test_thread_undercuts_take_the_grooves", test_thread_undercuts_take_the_grooves);
}

void thread_tests_3() {
  guarded("test_bolt_clearance", test_bolt_clearance);
  guarded("test_hole_clearance", test_hole_clearance);
  guarded("test_end_chamfers", test_end_chamfers);
  guarded("test_pieces_on_screw_surfaces_and_legacy_names", test_pieces_on_screw_surfaces_and_legacy_names);
  guarded("test_thread_tools_in_parallel", test_thread_tools_in_parallel);
  guarded("test_trapezoidal_threads", test_trapezoidal_threads);
  guarded("test_thread_pieces_counted_from_their_ends", test_thread_pieces_counted_from_their_ends);
  guarded("test_thread_runs_out_along_its_chamfers", test_thread_runs_out_along_its_chamfers);
  guarded("test_thread_fades_out", test_thread_fades_out);
  guarded("test_thread_undercuts", test_thread_undercuts);
  guarded("test_rounded_whitworth_threads", test_rounded_whitworth_threads);
  guarded("test_thread_undercuts_leave_no_fin", test_thread_undercuts_leave_no_fin);
}

} // namespace test
