// SPDX-License-Identifier: MIT
// A conic fillet whose blend is open at both ends of its walk: past an open
// end the blend's rails go on through the next contacts of the rolling ball,
// tangent to the walk's rail where they join it (mitcad#5042).
//
// Where both contacts leave their faces at such an end, the kernel ends the
// walked surface with a straight piece, 0.03 of its guide's length. On a
// curved edge the piece leaves the contacts. The rails went on from its tip
// (mitcad#6842): the ball was not found there (the faces' normals do not
// meet) and the surface ended with the walk, or it rolled on with a slightly
// wrong radius from a point off the contacts. They leave the walk where its
// contacts end now, at the knot the straight piece begins at.
//
// Two bodies, on each of which the ball's contacts are known:
//
// - A cylinder of radius 20 about z with the slanted top z = 30 + 0.3 x and
//   two round notches of radius 7 down its side, centred on it at 60 degrees
//   either way from x. The top's rim between the notches, a piece of an
//   ellipse, is rounded 3. The faces it ends on are the notches' cylinders,
//   not planes, so both ends of the blend are cuts. The ball's centre runs
//   17 from the axis and 3 below the top. The two faces are not each other's
//   mirror image: from the tips the ball was not found, and the surface went
//   0 mm past the walk, its sides 0.066 and 0.078 mm off the contacts. The
//   body is its own mirror image in y = 0.
// - The frame of tubes of geometry.fillet_tube_node: four tubes of radius
//   19.5 from one point O, meeting three at a time at two nodes. The valley
//   between the tubes along B and C, a piece of an ellipse, runs from the
//   one node to the other. Its rounding is cut by the next valleys'
//   roundings at both. The ball's centre runs along the ellipse at 19.5 + 3
//   from both tubes' axes and it touches each tube on the line from the axis
//   to the centre. The two tubes are each other's mirror image: from the
//   tips the ball was found at a radius of about 3.02 to 3.04. The body and
//   that blend are their own mirror images in z = 0.
//
// The rolling ball's blends are re-cut with conics of weight 2
// (reweight_blends), and the sides of the new surface, its rails, are
// measured against the contacts. The mirror image of each body takes the
// walk's start to its end, so the piece past the start is compared with the
// one past the end: the piece before the start had a tangent of the wrong
// length where it joins the walk (mitcad#6812).

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <functional>
#include <map>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <TopExp.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/blend.hpp"
#include "../src/util.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"

namespace test {
namespace {

using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;
using mitcad::geometry::detail::BlendSection;

constexpr double kBall = 3.0; // the rounding of either body

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

// The B-spline surface of the face named `name`; null without one.
occ::handle<Geom_BSplineSurface> surface_named(const Shape& shape, const std::string& name) {
  for (const int f : shape.find_faces(name)) {
    occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(shape.face(f)));
    while (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
               occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
      surface = trimmed->BasisSurface();
    }
    const occ::handle<Geom_BSplineSurface> spline = occ::down_cast<Geom_BSplineSurface>(surface);
    if (!spline.IsNull()) {
      return spline;
    }
  }
  return nullptr;
}

// The least of `distance` between lo and hi, where it has one minimum.
template <class Distance>
double least(double lo, double hi, Distance&& distance) {
  for (int k = 0; k < 100; ++k) {
    const double a = lo + (hi - lo) / 3.0;
    const double b = hi - (hi - lo) / 3.0;
    if (distance(a) < distance(b)) {
      hi = b;
    } else {
      lo = a;
    }
  }
  return distance(0.5 * (lo + hi));
}

double parameter_near(const occ::handle<Geom_Curve>& curve, const gp_Pnt& p) {
  GeomAPI_ProjectPointOnCurve projection(p, curve);
  CHECK(projection.NbPoints() > 0 && projection.LowerDistance() < 1e-4);
  return projection.NbPoints() > 0 ? projection.LowerDistanceParameter() : curve->FirstParameter();
}

// A blend's surface between two faces whose ball's contacts are known.
struct Known {
  std::array<const char*, 2> faces{}; // what each side runs on
  // How far a point lies from the ball's contacts on the face, and from the
  // face.
  std::function<double(const gp_Pnt&, int)> off_contacts;
  std::function<double(const gp_Pnt&, int)> off_face;
  // The body's mirror image: it takes the walk's start to its end.
  std::function<gp_Pnt(const gp_Pnt&)> mirrored;
  double limit = 0.0; // how far a rail may stray from the contacts
  double alike = 0.0; // and the piece past the start from the mirror image of the one past the end
};

// The two sides of a blend's surface, the one on each face.
std::array<occ::handle<Geom_Curve>, 2> rails_of(const occ::handle<Geom_BSplineSurface>& surface, const Known& known) {
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  surface->Bounds(u0, u1, v0, v1);
  const occ::handle<Geom_Curve> one = surface->UIso(u0);
  const occ::handle<Geom_Curve> two = surface->UIso(u1);
  const double middle = 0.5 * (v0 + v1);
  if (known.off_face(one->Value(middle), 0) < known.off_face(two->Value(middle), 0)) {
    return {one, two};
  }
  return {two, one};
}

// The re-cut blend's rails against the ball's contacts, past both ends of
// the rolling ball's walk.
void check_rails(const occ::handle<Geom_BSplineSurface>& walk, const occ::handle<Geom_BSplineSurface>& made,
                 const Known& known) {
  CHECK(!walk.IsNull() && !made.IsNull());
  if (walk.IsNull() || made.IsNull()) {
    return;
  }
  // Where the kernel's straight pieces join the walk: the outermost inner
  // knots.
  const int knots = walk->NbVKnots();
  CHECK(knots >= 4);
  if (knots < 4) {
    return;
  }
  const double joint_start = walk->VKnot(2);
  const double joint_end = walk->VKnot(knots - 1);
  const std::array<occ::handle<Geom_Curve>, 2> walked = rails_of(walk, known);
  const std::array<occ::handle<Geom_Curve>, 2> rails = rails_of(made, known);
  for (int i = 0; i < 2; ++i) {
    const occ::handle<Geom_Curve>& side = walked[static_cast<std::size_t>(i)];
    const occ::handle<Geom_Curve>& rail = rails[static_cast<std::size_t>(i)];
    const char* const face = known.faces[static_cast<std::size_t>(i)];
    const gp_Pnt tip_start = side->Value(side->FirstParameter());
    const gp_Pnt tip_end = side->Value(side->LastParameter());
    // The kernel's pieces leave the contacts on this body: without that the
    // rails would show nothing.
    const double tips = std::min(known.off_contacts(tip_start, i), known.off_contacts(tip_end, i));
    const double first = rail->FirstParameter();
    const double last = rail->LastParameter();
    const double start = parameter_near(rail, side->Value(joint_start));
    const double end = parameter_near(rail, side->Value(joint_end));
    const double past_start = rail->Value(first).Distance(tip_start);
    const double past_end = rail->Value(last).Distance(tip_end);
    const auto farthest = [&](double from, double to) {
      double worst = 0.0;
      constexpr int kSamples = 400;
      for (int k = 0; k <= kSamples; ++k) {
        worst = std::max(worst, known.off_contacts(rail->Value(from + (to - from) * k / kSamples), i));
      }
      return worst;
    };
    const double off_start = farthest(first, start);
    const double off_end = farthest(end, last);
    const double off_along = farthest(start, end);
    double apart = 0.0;
    constexpr int kSamples = 400;
    for (int k = 0; k <= kSamples; ++k) {
      const double share = static_cast<double>(k) / kSamples; // (from the walk outwards)
      const gp_Pnt image = known.mirrored(rail->Value(start + (first - start) * share));
      const double there = end + (last - end) * share;
      const double near_by = 0.05 * (last - end);
      apart = std::max(apart, least(std::max(end, there - near_by), std::min(last, there + near_by),
                                    [&](double v) { return rail->Value(v).Distance(image); }));
    }
    std::printf("the rail on the %s: %.3f mm past the walk's start, %.5f mm off the contacts; %.3f mm past its end, "
                "%.5f mm off; %.5f mm off along the walk; the two pieces %.3g mm from each other's mirror image; the "
                "walk's own tips %.5f mm off or more\n",
                face, past_start, off_start, past_end, off_end, off_along, apart, tips);
    CHECK(tips > 5.0 * known.limit);
    // Both ends are open: the rail goes on for more than three times the
    // ball's radius past either tip.
    CHECK(first < start && start < end && end < last);
    CHECK(past_start > 3.0 * kBall);
    CHECK(past_end > 3.0 * kBall);
    CHECK(off_start < known.limit);
    CHECK(off_end < known.limit);
    CHECK(off_along < known.limit);
    CHECK(apart < known.alike);
  }
}

// --- The slanted, notched cylinder ---

constexpr double kSide = 20.0;   // the cylinder's radius
constexpr double kHeight = 30.0; // the top's height on the axis
constexpr double kSlope = 0.3;   // the top's slope along x
constexpr double kNotch = 7.0;   // the notches' radius

gp_Dir top_normal() { return gp_Dir(-kSlope, 0.0, 1.0); }

TopoDS_Shape notched_cylinder() {
  const gp_Dir up(0.0, 0.0, 1.0);
  // (The seam opposite the rounded edge.)
  const TopoDS_Shape round =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), up, gp_Dir(-1.0, 0.0, 0.0)), kSide, 60.0).Shape();
  const TopoDS_Face top =
      BRepBuilderAPI_MakeFace(gp_Pln(gp_Pnt(0.0, 0.0, kHeight), top_normal()), -200.0, 200.0, -200.0, 200.0).Face();
  TopoDS_Shape body =
      BRepAlgoAPI_Common(round, BRepPrimAPI_MakeHalfSpace(top, gp_Pnt(0.0, 0.0, 0.0)).Solid()).Shape();
  for (const double side : {-1.0, 1.0}) {
    const double angle = side * kPi / 3.0;
    const gp_Pnt foot(kSide * std::cos(angle), kSide * std::sin(angle), -10.0);
    body = BRepAlgoAPI_Cut(body, BRepPrimAPI_MakeCylinder(gp_Ax2(foot, up), kNotch, 80.0).Shape()).Shape();
  }
  return body;
}

// The name of the body's edge whose middle (by parameter) lies nearest to p.
std::string edge_near(const Shape& body, const gp_Pnt& p) {
  std::string best;
  double nearest = 1e100;
  for (int i = 0; i < body.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(body.edge(i)));
    const double distance = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p);
    if (distance < nearest) {
      nearest = distance;
      best = body.edge_name(i);
    }
  }
  CHECK(nearest < 1e-3);
  return best;
}

gp_Pnt ball_centre(double t) {
  const double run = kSide - kBall;
  return gp_Pnt(run * std::cos(t), run * std::sin(t),
                kHeight + kSlope * run * std::cos(t) - kBall * std::sqrt(1.0 + kSlope * kSlope));
}

// The ball's contact on the top or on the side, its centre at the angle t.
gp_Pnt rim_contact(double t, bool on_top) {
  const gp_Pnt centre = ball_centre(t);
  return on_top ? centre.Translated(gp_Vec(top_normal()) * kBall)
                : gp_Pnt(kSide * std::cos(t), kSide * std::sin(t), centre.Z());
}

// How far `p` lies from the ball's contacts on the top or on the side.
double off_rim_contacts(const gp_Pnt& p, bool on_top) {
  const double shift = on_top ? kBall * top_normal().X() : 0.0;
  const double guess = std::atan2(p.Y(), p.X() - shift);
  return least(guess - 0.2, guess + 0.2, [&](double t) { return rim_contact(t, on_top).Distance(p); });
}

void test_a_slanted_rim_between_two_notches() {
  const ShapePtr body = import_body(notched_cylinder(), "F1", 0);
  CHECK(mitcad::geometry::detail::is_valid(body->occt()));
  const std::string edge = edge_near(*body, gp_Pnt(kSide, 0.0, kHeight + kSlope * kSide));
  const ShapePtr rolled = mitcad::geometry::fillet("F2", *body, std::vector<std::string>{edge}, kBall);
  BlendSection conic;
  conic.weight = 2.0;
  std::map<std::string, BlendSection> sections;
  sections[edge] = conic;
  const ShapePtr recut = mitcad::geometry::detail::reweight_blends("F2", *body, *rolled, sections);
  CHECK(mitcad::geometry::detail::is_valid(recut->occt()));
  // The conic of weight 2 keeps nearer to the edge than the ball's arc.
  const double before = volume_of(body->occt());
  const double ball = before - volume_of(rolled->occt());
  const double taken = before - volume_of(recut->occt());
  std::printf("the rolling ball takes %.4f mm3, the conic %.4f\n", ball, taken);
  CHECK(taken > 0.0 && taken < ball);

  Known known;
  known.faces = {"side", "top"};
  known.off_contacts = [](const gp_Pnt& p, int i) { return off_rim_contacts(p, i == 1); };
  known.off_face = [](const gp_Pnt& p, int i) {
    return i == 1 ? std::abs(gp_Vec(gp_Pnt(0.0, 0.0, kHeight), p).Dot(gp_Vec(top_normal())))
                  : std::abs(std::hypot(p.X(), p.Y()) - kSide);
  };
  known.mirrored = [](const gp_Pnt& p) { return gp_Pnt(p.X(), -p.Y(), p.Z()); };
  // Worked out for cubics through the exact contacts: 0.0003 to 0.0006 mm.
  known.limit = 1.5e-3;
  known.alike = 3.0e-4;
  const std::string name = "F2:fillet(" + edge + ")";
  check_rails(surface_named(*rolled, name), surface_named(*recut, name), known);
}

// --- The valley between the two nodes of a frame of tubes ---

constexpr double kTube = 19.5; // the tubes' radius
constexpr double kBore = 17.5; // their bores'
constexpr double kRod = 2.5;   // the rods' along the nodes' axes
constexpr double kCap = 35.17; // the rods' caps from O along the axes
constexpr double kPlane = 4.0; // the side plane from O along its normal

const gp_Dir kC(-1.0, 0.0, 0.0);
const gp_Dir kB(-0.5, std::sqrt(3.0) / 2.0, 0.0);
const gp_Dir kA(-0.5, std::sqrt(3.0) / 6.0, -std::sqrt(2.0 / 3.0));
const gp_Dir kA2(-0.5, std::sqrt(3.0) / 6.0, std::sqrt(2.0 / 3.0)); // kA mirrored in z = 0
const gp_Dir kSideNormal(-std::sqrt(3.0) / 2.0, 0.5, 0.0);           // between kB and kC

// A node's axis: halfway between its three tubes.
gp_Dir axis_of(const gp_Dir& a, const gp_Dir& b, const gp_Dir& c) {
  return gp_Dir(gp_Vec(a) + gp_Vec(b) + gp_Vec(c));
}

// A cylinder along `d` from O, its seam on the side away from the other
// tubes (off the valleys).
TopoDS_Shape cylinder(const gp_Dir& d, double radius, double from, double to) {
  gp_Vec away(0.0, 0.0, 0.0);
  for (const gp_Dir& other : {kA, kA2, kB, kC}) {
    if (!other.IsEqual(d, 1e-9)) {
      away -= gp_Vec(other);
    }
  }
  away -= gp_Vec(d) * away.Dot(gp_Vec(d));
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp::Origin().Translated(gp_Vec(d) * from), d, gp_Dir(away)), radius,
                                  to - from)
      .Shape();
}

// The frame of geometry.fillet_tube_node.
TopoDS_Shape tube_frame() {
  TopoDS_Shape outer = cylinder(kC, kTube, -25.0, 70.0);
  TopoDS_Shape bores = cylinder(kC, kBore, -26.0, 71.0);
  for (const gp_Dir& d : {kB, kA, kA2}) {
    outer = BRepAlgoAPI_Fuse(outer, cylinder(d, kTube, -25.0, 70.0)).Shape();
    bores = BRepAlgoAPI_Fuse(bores, cylinder(d, kBore, -26.0, 71.0)).Shape();
  }
  TopoDS_Shape frame = BRepAlgoAPI_Cut(outer, bores).Shape();
  frame = BRepAlgoAPI_Fuse(frame, cylinder(axis_of(kA, kB, kC), kRod, 0.0, kCap)).Shape();
  frame = BRepAlgoAPI_Fuse(frame, cylinder(axis_of(kA2, kB, kC), kRod, 0.0, kCap)).Shape();
  // The half towards the tubes beyond a plane across them.
  const gp_Ax2 side(gp::Origin().Translated(gp_Vec(kSideNormal) * kPlane), kSideNormal);
  const gp_Pnt corner =
      side.Location().Translated(gp_Vec(side.XDirection()) * -200.0 + gp_Vec(side.YDirection()) * -200.0);
  const TopoDS_Shape half =
      BRepPrimAPI_MakeBox(gp_Ax2(corner, kSideNormal, side.XDirection()), 400.0, 400.0, 200.0).Shape();
  return BRepAlgoAPI_Common(frame, half).Shape();
}

bool is_tube(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  return surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - kTube) < 1e-9;
}

// The edges between two tubes with an end on a rod's cap (the valleys), and
// those of them between the tubes along B and C: the valley from node to
// node, two edges, split where it crosses z = 0.
struct Valleys {
  std::vector<std::string> all;
  std::vector<std::string> between_nodes;
};

Valleys valleys_of(const Shape& body) {
  const std::array<gp_Dir, 2> axes{axis_of(kA, kB, kC), axis_of(kA2, kB, kC)};
  const auto on_a_cap = [&](const TopoDS_Vertex& vertex) {
    const gp_Vec from(gp::Origin(), BRep_Tool::Pnt(vertex));
    return std::any_of(axes.begin(), axes.end(),
                       [&](const gp_Dir& axis) { return std::abs(from.Dot(gp_Vec(axis)) - kCap) < 1e-6; });
  };
  const gp_Vec across = gp_Vec(kB) - gp_Vec(kC); // square to the plane of that valley
  Valleys valleys;
  for (int e = 0; e < body.edge_count(); ++e) {
    const std::array<int, 2> faces = body.edge_faces(e);
    if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1] || !is_tube(body.face(faces[0])) ||
        !is_tube(body.face(faces[1]))) {
      continue;
    }
    const TopoDS_Edge edge = TopoDS::Edge(body.edge(e));
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    if (!on_a_cap(first) && !on_a_cap(last)) {
      continue;
    }
    valleys.all.push_back(body.edge_name(e));
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::abs(gp_Vec(gp::Origin(), middle).Dot(across)) < 1e-4) {
      valleys.between_nodes.push_back(body.edge_name(e));
    }
  }
  return valleys;
}

// How far `p` lies from the axis of the tube along `axis`, as a vector from
// its foot there.
gp_Vec from_axis(const gp_Pnt& p, const gp_Dir& axis) {
  const gp_Vec from(gp::Origin(), p);
  return from - gp_Vec(axis) * from.Dot(gp_Vec(axis));
}

// The ball's contact on the tube along `axis`, its centre at the angle t on
// its ellipse.
gp_Pnt contact(double t, const gp_Dir& axis) {
  const gp_Dir middle(gp_Vec(kB) + gp_Vec(kC));
  const double half = 0.5 * kB.Angle(kC);
  const gp_Pnt centre = gp::Origin().Translated(gp_Vec(middle) * ((kTube + kBall) / std::sin(half) * std::cos(t)) +
                                                gp_Vec(0.0, 0.0, (kTube + kBall) * std::sin(t)));
  const gp_Vec out = from_axis(centre, axis);
  return centre.Translated(out * (-kBall / out.Magnitude()));
}

// How far `p` lies from the ball's contacts on the tube along `axis`. (The
// contact at the angle t lies kTube sin t from the plane of the axes.)
double off_contacts(const gp_Pnt& p, const gp_Dir& axis) {
  const double guess = std::asin(std::clamp(p.Z() / kTube, -1.0, 1.0));
  return least(guess - 0.2, guess + 0.2, [&](double t) { return contact(t, axis).Distance(p); });
}

void test_the_valley_between_two_nodes() {
  const ShapePtr body = import_body(tube_frame(), "F1", 1);
  CHECK(mitcad::geometry::detail::is_valid(body->occt()));
  const Valleys valleys = valleys_of(*body);
  CHECK(valleys.all.size() == 6);
  CHECK(valleys.between_nodes.size() == 2);
  if (valleys.all.size() != 6 || valleys.between_nodes.empty()) {
    return;
  }
  const ShapePtr rolled = mitcad::geometry::fillet("F2", *body, valleys.all, kBall);
  BlendSection conic;
  conic.weight = 2.0;
  std::map<std::string, BlendSection> sections;
  for (const std::string& edge : valleys.all) {
    sections[edge] = conic;
  }
  // (As the weighted fillet re-cuts it: the edges a chain brings in take
  // the same conic.)
  const ShapePtr recut = mitcad::geometry::detail::reweight_blends("F2", *body, *rolled, sections, &conic);
  CHECK(mitcad::geometry::detail::is_valid(recut->occt()));
  // The conic of weight 2 keeps nearer to the valleys than the ball's arc.
  const double before = volume_of(body->occt());
  const double ball = volume_of(rolled->occt()) - before;
  const double added = volume_of(recut->occt()) - before;
  std::printf("the rolling ball adds %.4f mm3, the conic %.4f\n", ball, added);
  CHECK(added > 0.0 && added < ball);

  Known known;
  known.faces = {"tube B", "tube C"};
  known.off_contacts = [](const gp_Pnt& p, int i) { return off_contacts(p, i == 0 ? kB : kC); };
  known.off_face = [](const gp_Pnt& p, int i) {
    return std::abs(from_axis(p, i == 0 ? kB : kC).Magnitude() - kTube);
  };
  known.mirrored = [](const gp_Pnt& p) { return gp_Pnt(p.X(), p.Y(), -p.Z()); };
  // Worked out for cubics through the exact contacts: 0.0001 to 0.0006 mm;
  // from the straight pieces' tips it was 0.03 to 0.05 mm.
  known.limit = 2.0e-3;
  // Worked out: 0.0002 to 0.0004 mm with the wrong tangent at the start.
  known.alike = 1.0e-4;
  const std::string name = "F2:fillet(" + valleys.between_nodes.front() + ")";
  check_rails(surface_named(*rolled, name), surface_named(*recut, name), known);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_weighted_past_walk) {
  test::guarded("a slanted rim between two notches", test::test_a_slanted_rim_between_two_notches);
  test::guarded("the valley between two nodes", test::test_the_valley_between_two_nodes);
  if (test::failures == 0) {
    std::puts("test_fillet_weighted_past_walk: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
