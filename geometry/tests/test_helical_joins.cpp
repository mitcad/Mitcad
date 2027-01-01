// SPDX-License-Identifier: MIT
// The merge of a spiral stair's slabs and treads (mitcad#400): OCCT's face
// merge of a ring of cylinder pieces cut through from one end to the other,
// with the port's patch 0680. And a flat ring joined to each end of a
// rectangular-wire spring of the ring's own radii (mitcad#7894), also one
// with flat ends (mitcad#7961).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <BOPAlgo_PaveFiller.hxx>
#include <BOPDS_DS.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/query.hpp"
#include "bundled_test.hpp"

namespace {

using namespace mitcad::geometry;
using test::kPi;

// The stair: the slabs inside its inner cylinder, the treads between the
// cylinders, each tread a step of 4.5 degrees and 170 mm above the one
// before, 250 mm thick as the slabs.
constexpr double kInner = 5100.0;
constexpr double kOuter = 6050.0;
constexpr double kStep = kPi / 40.0;
constexpr double kRise = 170.0;
constexpr double kThickness = 250.0;

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  int n = 0;
  for (TopExp_Explorer ex(shape, type); ex.More(); ex.Next()) {
    ++n;
  }
  return n;
}

// The faces of the shape on a cylinder of the radius.
int faces_on_cylinder(const TopoDS_Shape& shape, double radius) {
  int n = 0;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(ex.Current()));
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - radius) < 1e-6) {
      ++n;
    }
  }
  return n;
}

TopoDS_Shape fused(const std::vector<TopoDS_Shape>& shapes) {
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> arguments;
  NCollection_List<TopoDS_Shape> tools;
  arguments.Append(shapes.front());
  for (std::size_t i = 1; i < shapes.size(); ++i) {
    tools.Append(shapes[i]);
  }
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.SetRunParallel(true);
  fuse.Build();
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  return fuse.Shape();
}

// OCCT's shapes, without Mitcad's: a slab whose rim is four quarters (a
// sketch's circle split by its lines), and a tread revolved over a step.
TopoDS_Shape quarter_slab(double z) {
  std::vector<TopoDS_Shape> quarters;
  for (int k = 0; k < 4; ++k) {
    gp_Ax2 axes(gp_Pnt(0, 0, z), gp_Dir(0, 0, 1), gp_Dir(std::cos(k * kPi / 2.0), std::sin(k * kPi / 2.0), 0));
    quarters.push_back(BRepPrimAPI_MakeCylinder(axes, kInner, kThickness, kPi / 2.0).Shape());
  }
  return fused(quarters);
}

TopoDS_Shape revolved_tread(double angle, double z) {
  const gp_Dir out(std::cos(angle), std::sin(angle), 0);
  const auto at = [&](double radius, double height) {
    return gp_Pnt(out.X() * radius, out.Y() * radius, height);
  };
  BRepBuilderAPI_MakePolygon section(at(kInner, z), at(kOuter, z), at(kOuter, z + kThickness),
                                     at(kInner, z + kThickness), true);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(section.Wire(), true).Face();
  return BRepPrimAPI_MakeRevol(face, gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), kStep).Shape();
}

// OCCT's face merge after the union, as the booleans run it.
TopoDS_Shape merged(const TopoDS_Shape& shape) {
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, false);
  unify.SetSafeInputMode(true);
  unify.Build();
  return unify.Shape();
}

void test_merge_of_a_ring_cut_through_from_end_to_end() {
  // Two slabs (z -80 to 170 and 90 to 340) and the first two treads on
  // their rim: the first from the bottom of the rim, the second up to its
  // top, one step on. The treads' inner sides cut the slabs' rim through
  // from end to end; what is left of it reaches from the second tread round
  // to the first, the whole period, without winding round the cylinder. A
  // third tread half a turn on, within the rim's height, is a hole in it.
  // Port patch 0680: the merge built the rim's pieces into a face with
  // seams it used once, left pieces under it and was invalid; the rim is
  // now one face without a seam (mitcad#400).
  const std::vector<TopoDS_Shape> parts{quarter_slab(-80.0), quarter_slab(-80.0 + kRise),
                                        revolved_tread(0.0, -80.0), revolved_tread(kStep, -80.0 + kRise),
                                        revolved_tread(kPi, 0.0)};
  const TopoDS_Shape stair = fused(parts);
  CHECK(BRepCheck_Analyzer(stair).IsValid());
  CHECK(faces_on_cylinder(stair, kInner) > 10);
  const TopoDS_Shape result = merged(stair);
  CHECK(BRepCheck_Analyzer(result).IsValid());
  CHECK(count(result, TopAbs_SOLID) == 1);
  CHECK(faces_on_cylinder(result, kInner) == 1);
  CHECK_NEAR_TOL(volume(result), volume(stair), 1e-9);
}

// A flat ring between two radii, from the height `z` up.
ShapePtr flat_ring(const char* feature, double inner, double outer, double z, double height) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = {circle_region(0, 0, outer)};
  spec.regions.front().loops.push_back(circle_region(0, 0, inner).loops.front());
  spec.start = z;
  spec.end = z + height;
  return extrude(spec);
}

// The traces of the sweep's sides ("sweep-trace:" lines on the standard
// error) on or off.
void trace_sweep(bool on) {
#ifdef _MSC_VER
  _putenv_s("MITCAD_SWEEP_TRACE", on ? "1" : "");
#else
  if (on) {
    setenv("MITCAD_SWEEP_TRACE", "1", 1);
  } else {
    unsetenv("MITCAD_SWEEP_TRACE");
  }
#endif
}

// The faces of a spring about z on the standard error, for a check that
// fails: each one's kind of surface, its continuity and how far from the
// axis it lies.
void print_faces(const Shape& shape) {
  for (int i = 0; i < shape.face_count(); ++i) {
    const TopoDS_Face& face = shape.face(i);
    const BRepAdaptor_Surface surface(face);
    double nearest = 1e100;
    double farthest = 0.0;
    constexpr int kGrid = 60;
    for (int a = 0; a <= kGrid; ++a) {
      for (int b = 0; b <= kGrid; ++b) {
        const double u = surface.FirstUParameter() +
                         (surface.LastUParameter() - surface.FirstUParameter()) * a / kGrid;
        const double v = surface.FirstVParameter() +
                         (surface.LastVParameter() - surface.FirstVParameter()) * b / kGrid;
        const gp_Pnt p = surface.Value(u, v);
        nearest = std::min(nearest, std::hypot(p.X(), p.Y()));
        farthest = std::max(farthest, std::hypot(p.X(), p.Y()));
      }
    }
    const auto& names = shape.face_names(i);
    std::fprintf(stderr, "  %s: surface kind %d, continuity %d %d, from the axis %.9f to %.9f\n",
                 names.empty() ? "-" : names.front().c_str(), static_cast<int>(surface.GetType()),
                 static_cast<int>(surface.UContinuity()), static_cast<int>(surface.VContinuity()), nearest, farthest);
  }
}

// A spring of rectangular wire, 2.2 x 6.5 mm between the radii 2.6 and 4.8,
// and a flat ring of those radii and the wire's height joined to its start
// and to its end, each half the wire's height beyond it, as a ground
// spring's ends are drawn. The wire's sides along the axis lie on the ring's
// cylinders: swept, they were B-splines weaving about them by up to 1e-6 mm,
// more than the faces' tolerance, and the join was refused (mitcad#7894);
// they are those cylinders now, one face each over all the turns. OCCT then
// lost its way at the cylinders' seam, up the turns beyond the ring (port
// patch 7894): the join stretched a corner by millimetres. The same for a wide
// spring of a flat wire that rises little in a turn (W-292), of which OCCT
// found no section on two of the four cylinders where the ramp ends with the
// wire.
void test_rings_on_the_ends_of_a_spring() {
  struct Spring {
    double in;
    double out;
    double height; // of the wire and of the rings
    double pitch;
    int turns;
  };
  for (const Spring& spring : {Spring{2.6, 4.8, 6.5, 12.695652173913043, 3},
                               Spring{2.6, 4.8, 6.5, 12.695652173913043, 23}, Spring{30.0, 50.0, 2.0, 5.0, 3}}) {
    const double in = spring.in;
    const double out = spring.out;
    const double height = spring.height;
    const double squares = out * out - in * in;
    const auto ring = [&](const char* feature, double z) { return flat_ring(feature, in, out, z, height); };
    // The wire within a ring's height: it leaves the ring as it rises, from
    // half its height to none, so its height there falls evenly with the turn.
    const double common = squares / 2.0 * (height / 2.0) * (height / 2.0) / 2.0 * 2.0 * kPi / spring.pitch;
    const double added = kPi * squares * height - common;
    HelixSweepSpec spec;
    spec.feature = "F2";
    spec.frame.x_axis = gp_Dir(1, 0, 0);
    spec.frame.y_axis = gp_Dir(0, 0, 1);
    spec.regions = {rectangle_region(in, height / 2.0, out - in, height)};
    spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
    spec.pitch = spring.pitch;
    spec.revolutions = spring.turns;
    ShapePtr body = helix_sweep(spec);
    double expected = squares / 2.0 * height * 2.0 * kPi * spring.turns;
    CHECK(body->face_count() == 6);
    CHECK(faces_on_cylinder(body->occt(), in) == 1 && faces_on_cylinder(body->occt(), out) == 1);
    CHECK_NEAR_TOL(mitcad::geometry::volume(*body), expected, 1e-6);
    for (const auto& [feature, z] :
         {std::pair{"F3", 0.0}, std::pair{"F4", spring.pitch * spring.turns + height}}) {
      const BooleanResult joined = boolean(BooleanOp::Join, {body.get()}, *ring(feature, z));
      CHECK(joined.pieces.size() == 1);
      if (joined.pieces.size() != 1) {
        break;
      }
      body = joined.pieces.front().shape;
      expected += added;
      CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
      CHECK(count(body->occt(), TopAbs_SOLID) == 1 && count(body->occt(), TopAbs_SHELL) == 1);
      CHECK_NEAR_TOL(mitcad::geometry::volume(*body), expected, 1e-6);
    }
  }
}

// The same rings on springs with flat ends (mitcad#7961), each half the
// wire's height beyond the end as above: helices of the same wire and coils
// of square wire that turn the other way. Their ends lie flat for a quarter
// of a turn, or for three, so that the turn after the flat one overlaps it
// (swept in pieces and fused), and go over to the pitch in a quarter turn or
// at once. The wire's sides along the axis are on the rings' cylinders, also
// where the rise is no longer in proportion to the turn.
void test_rings_on_the_flat_ends_of_springs() {
  constexpr double kQuarter = kPi / 2.0;
  struct End {
    double flat = 0.0;
    double transition = 0.0;
  };
  struct Spring {
    const char* what;
    bool helix;
    int turns; // at the full pitch
    End start;
    End end;
  };
  const End none;
  const End eased{kQuarter, kQuarter};
  const End overlapping{3.0 * kQuarter, kQuarter};
  const End sudden{kQuarter, 0.0};
  const End sudden_overlapping{3.0 * kQuarter, 0.0};
  trace_sweep(true);
  for (const Spring& spring : {
           Spring{"helix", true, 2, eased, eased},
           Spring{"helix of many turns", true, 10, eased, eased},
           Spring{"coil", false, 2, eased, eased},
           Spring{"helix that overlaps", true, 2, overlapping, none},
           Spring{"coil that overlaps", false, 2, overlapping, overlapping},
           Spring{"helix without transitions", true, 2, sudden, sudden},
           Spring{"helix of many turns without transitions", true, 10, sudden, sudden},
           Spring{"coil without transitions", false, 2, sudden, sudden},
           Spring{"helix that overlaps without a transition", true, 2, sudden_overlapping, none},
           Spring{"coil that overlaps without transitions", false, 2, sudden_overlapping, sudden_overlapping},
       }) {
    const int failed = test::failures;
    const double in = spring.helix ? 2.6 : 18.0;
    const double out = spring.helix ? 4.8 : 22.0;
    const double height = spring.helix ? 6.5 : 4.0;
    const double pitch = spring.helix ? 12.695652173913043 : 10.0;
    const double low = spring.helix ? height / 2.0 : -height / 2.0; // the wire's lower side at the start
    const double slope = pitch / (2.0 * kPi);
    const double squares = out * out - in * in;
    ShapePtr body;
    try {
      if (spring.helix) {
        HelixSweepSpec spec;
        spec.feature = "F2";
        spec.frame.x_axis = gp_Dir(1, 0, 0);
        spec.frame.y_axis = gp_Dir(0, 0, 1);
        spec.regions = {rectangle_region(in, low, out - in, height)};
        spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
        spec.pitch = pitch;
        spec.revolutions = spring.turns;
        spec.start_flat = spring.start.flat;
        spec.start_transition = spring.start.transition;
        spec.end_transition = spring.end.transition;
        spec.end_flat = spring.end.flat;
        body = helix_sweep(spec);
      } else {
        CoilSpec spec;
        spec.feature = "F2";
        spec.diameter = in + out;
        spec.revolutions = spring.turns;
        spec.pitch = pitch;
        spec.clockwise = true;
        spec.section = CoilSection::Square;
        spec.size = height;
        spec.start_flat = spring.start.flat;
        spec.start_transition = spring.start.transition;
        spec.end_transition = spring.end.transition;
        spec.end_flat = spring.end.flat;
        body = coil(spec);
      }
      // The wire over all the turns, less what the turn after a flat end
      // shares with it: that turn starts `apart` from it and leaves it as it
      // rises.
      double angle = 2.0 * kPi * spring.turns;
      double shared = 0.0;
      bool overlaps = false;
      for (const End& end : {spring.start, spring.end}) {
        angle += end.flat + end.transition;
        const double apart = slope * (2.0 * kPi - end.flat - end.transition / 2.0);
        if (end.flat > 0.0 && apart < height) {
          overlaps = true;
          shared += (height - apart) * (height - apart) / (2.0 * slope);
        }
      }
      double expected = squares / 2.0 * (height * angle - shared);
      CHECK_NEAR_TOL(mitcad::geometry::volume(*body), expected, 1e-6);
      // (Without a transition the sides are as swept, a B-spline up to 1e-6 mm
      // off the cylinder.)
      if (spring.start.transition > 0.0) {
        const int inside = faces_on_cylinder(body->occt(), in);
        const int outside = faces_on_cylinder(body->occt(), out);
        CHECK(overlaps ? inside > 1 && outside > 1 : inside == 1 && outside == 1 && body->face_count() == 6);
        if (!spring.helix && !overlaps) {
          for (const char* name : {"F2:side0", "F2:side1", "F2:side2", "F2:side3", "F2:start", "F2:end"}) {
            CHECK(test::faces_named(*body, name) == 1);
          }
        }
      }
      const double rise =
          pitch * spring.turns + slope * (spring.start.transition + spring.end.transition) / 2.0;
      for (const bool at_start : {true, false}) {
        const End& end = at_start ? spring.start : spring.end;
        if (end.flat <= 0.0) {
          continue;
        }
        // What the ring adds: its volume less the wire within its height,
        // half the wire's height over the flat part, less and less over the
        // transition and then at the full pitch, until the wire leaves the
        // ring or comes round to its flat part.
        const double left = height / 2.0 - slope * end.transition / 2.0;
        const double on = std::min(left / slope, 2.0 * kPi - end.flat - end.transition);
        const double within = (end.flat + end.transition) * height / 2.0 -
                              slope * end.transition * end.transition / 6.0 + on * (left - slope * on / 2.0);
        expected += squares * (kPi * height - within / 2.0);
        const ShapePtr ring = flat_ring(at_start ? "F3" : "F4", in, out,
                                        at_start ? low - height / 2.0 : low + rise + height / 2.0, height);
        const BooleanResult joined = boolean(BooleanOp::Join, {body.get()}, *ring);
        CHECK(joined.pieces.size() == 1);
        if (joined.pieces.size() != 1) {
          break;
        }
        const ShapePtr& with_ring = joined.pieces.front().shape;
        CHECK(BRepCheck_Analyzer(with_ring->occt()).IsValid());
        CHECK(count(with_ring->occt(), TopAbs_SOLID) == 1 && count(with_ring->occt(), TopAbs_SHELL) == 1);
        CHECK_NEAR_TOL(mitcad::geometry::volume(*with_ring), expected, 1e-6);
        if (test::failures != failed) {
          break;
        }
        body = with_ring;
      }
    } catch (const std::exception& error) {
      std::fprintf(stderr, "unexpected error: %s\n", error.what());
      ++test::failures;
    }
    if (test::failures != failed) {
      std::fprintf(stderr, "that was the %s\n", spring.what);
      if (body) {
        print_faces(*body);
      }
    }
  }
  trace_sweep(false);
}

} // namespace

MITCAD_BUNDLED_TEST(helical_joins) {
  test::guarded("merge of a ring cut through from end to end", test_merge_of_a_ring_cut_through_from_end_to_end);
  test::guarded("rings on the ends of a spring", test_rings_on_the_ends_of_a_spring);
  test::guarded("rings on the flat ends of springs", test_rings_on_the_flat_ends_of_springs);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("helical joins: all checks passed\n");
  return 0;
}
