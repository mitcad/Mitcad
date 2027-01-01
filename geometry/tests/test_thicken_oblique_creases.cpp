// SPDX-License-Identifier: MIT
// Thicken of a sheet whose free edges cross its sharp creases at an angle
// (mitcad#8161, cloud report #2824). As reported: a sketch's cubic spline,
// projected along a slanted direction onto a box, splits four of its faces;
// the four pieces on one side, copied by Offset Surface at 0 mm, make a band
// round the box, which is thickened by 1 mm. A third band's outline runs through
// a corner of the box where two creases end (W-676).
//
// The kernel lengthens the offset of each free edge past a crease until it
// meets the crease's offset. The edges of two faces get there at different
// points, up to 0.4 mm outside the band on this one: a fin at each crease.
// Expected: a point of the solid lies over a face of the band along its
// normal, or in the corner between the normals of two faces at a point of
// their crease. The second band has a spline's surface among its faces. Two
// bands of a die formed transition, whose crease is sharp at one end and fades
// into a tangency at the other, are thickened symmetrically.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <limits>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Curve.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/sketch_ref.hpp"
#include "mitcad/geometry/split.hpp"
#include "mitcad/geometry/surface_offsets.hpp"
#include "mitcad/geometry/surfaces.hpp"
#include "mitcad/geometry/tool.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

GProp_GProps surface_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props;
}

g::Segment line(const std::string& name, const gp_Pnt2d& start, const gp_Pnt2d& end) {
  g::Segment segment;
  segment.name = name;
  segment.start = start;
  segment.end = end;
  return segment;
}

// One cubic through its first and last pole.
g::Segment cubic(const std::string& name, const std::vector<gp_Pnt2d>& poles) {
  g::Segment segment;
  segment.name = name;
  segment.kind = g::SegmentKind::BSpline;
  segment.degree = 3;
  segment.poles = poles;
  segment.knots = {0.0, 1.0};
  segment.multiplicities = {4, 4};
  return segment;
}

// The faces `cut` of the body, split by a cubic projected along `direction`, and
// of each the piece that lies lowest along `axis`, with the faces `whole` as one
// sheet. The cubic's poles are (across the axis, along it) from `centre`.
ShapePtr pieces_below(const ShapePtr& body, const std::vector<std::string>& cut, const std::vector<std::string>& whole,
                      const gp_Pnt& centre, const gp_Dir& axis, const gp_Dir& direction,
                      const std::vector<gp_Pnt2d>& poles) {
  g::Tool tool;
  tool.kind = g::Tool::Kind::Curves;
  tool.frame.origin = centre;
  tool.frame.y_axis = gp_Dir(gp_Vec(axis) - gp_Vec(direction) * direction.Dot(axis));
  tool.frame.x_axis = direction.Crossed(tool.frame.y_axis);
  tool.direction = direction;
  const gp_Pnt2d low(poles.front().X(), 40.0);
  const gp_Pnt2d high(poles.back().X(), 40.0);
  g::Region region;
  region.name = "r";
  g::Loop outline;
  outline.segments = {cubic("c1", poles), line("c2", poles.back(), high), line("c3", high, low),
                      line("c4", low, poles.front())};
  region.loops.push_back(outline);
  tool.regions = {region};
  tool.curves = {"c1"};
  const ShapePtr split = g::split_faces("F3", *body, cut, tool);
  std::vector<std::string> pieces = whole;
  for (const std::string& face : cut) {
    std::string lowest;
    double least = std::numeric_limits<double>::max();
    for (const int f : split->find_faces(face)) {
      const double along = gp_Vec(centre, surface_of(split->face(f)).CentreOfMass()).Dot(gp_Vec(axis));
      if (along < least) {
        least = along;
        lowest = split->face_names(f).front();
      }
    }
    pieces.push_back(lowest);
  }
  return g::offset_surface("F4", *split, pieces, 0.0, false);
}

// The body's face whose middle is there.
std::string face_at(const ShapePtr& body, const gp_Pnt& middle) {
  for (int f = 0; f < body->face_count(); ++f) {
    if (surface_of(body->face(f)).CentreOfMass().Distance(middle) < 0.1 && !body->face_names(f).empty()) {
      return body->face_names(f).front();
    }
  }
  CHECK(false);
  return {};
}

// The same of the body's four faces round `axis`.
ShapePtr band(const ShapePtr& body, const gp_Pnt& centre, const gp_Dir& axis, const gp_Dir& direction,
              const std::vector<gp_Pnt2d>& poles) {
  std::vector<std::string> round;
  for (int f = 0; f < body->face_count(); ++f) {
    const g::NameList& names = body->face_names(f);
    const double along = std::abs(gp_Vec(centre, surface_of(body->face(f)).CentreOfMass()).Dot(gp_Vec(axis)));
    if (along < 1.0 && !names.empty()) {
      round.push_back(names.front());
    }
  }
  CHECK(round.size() == 4);
  return pieces_below(body, round, {}, centre, axis, direction, poles);
}

// The box of the report, 30 x 20 x 10 about the origin.
ShapePtr reported_box() {
  g::PrimitiveSpec box;
  box.feature = "F1";
  box.frame.origin = gp_Pnt(-15, -10, -5);
  box.a = 30;
  box.b = 20;
  box.c = 10;
  return g::primitive(box);
}

// Cut along the direction square to a plane through three of its vertices.
ShapePtr reported_band() {
  return band(reported_box(), gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0), gp_Dir(1.0 / 30, 1.0 / 20, 1.0 / 10),
              {gp_Pnt2d(-14, -4), gp_Pnt2d(-5, 9), gp_Pnt2d(5, -9), gp_Pnt2d(14, 4)});
}

// The box again, its outline through the corner (15, 10, 5): the whole top and
// of three sides the piece below the cubic. Two creases end at that corner, and
// the cubic leaves it aslant on the two sides.
ShapePtr band_through_a_corner() {
  const gp_Pnt corner(15, 10, 5);
  const gp_Dir axis(1, 1, -1);
  const gp_Dir slant(1.0 / 30, 1.0 / 20, 1.0 / 10);
  const gp_Dir up(gp_Vec(axis) - gp_Vec(slant) * slant.Dot(axis));
  const double x = gp_Vec(corner.XYZ()).Dot(gp_Vec(slant.Crossed(up)));
  const double y = gp_Vec(corner.XYZ()).Dot(gp_Vec(up));
  // (Of the poles 8, 12, 6 and 1 parts of 27 make the point at a third.)
  const ShapePtr box = reported_box();
  const std::vector<std::string> cut = {face_at(box, gp_Pnt(0, 0, -5)), face_at(box, gp_Pnt(0, 10, 0)),
                                        face_at(box, gp_Pnt(15, 0, 0))};
  return pieces_below(box, cut, {face_at(box, gp_Pnt(0, 0, 5))}, gp_Pnt(0, 0, 0), axis, slant,
                      {gp_Pnt2d(x - 14, y - 8), gp_Pnt2d(x, y + 2), gp_Pnt2d(x + 14, y + 5), gp_Pnt2d(x + 28, y + 10)});
}

// A prism 30 long under an arch, its top on a spline.
ShapePtr arched_band() {
  g::Region region;
  region.name = "r";
  const gp_Pnt2d a(8, 0);
  const gp_Pnt2d b(-8, 0);
  const gp_Pnt2d c(-8, -9);
  const gp_Pnt2d d(8, -9);
  g::Loop outline;
  outline.segments = {cubic("c1", {a, gp_Pnt2d(4, 5), gp_Pnt2d(-3, 4), b}), line("c2", b, c), line("c3", c, d),
                      line("c4", d, a)};
  region.loops.push_back(outline);
  return band(extrude("F1", {region}, 0, 30), gp_Pnt(0, -3, 15), gp_Dir(0, 0, 1), gp_Dir(0.3, 1.0, 0.4),
              {gp_Pnt2d(-14, -4), gp_Pnt2d(-5, 7), gp_Pnt2d(5, -7), gp_Pnt2d(14, 4)});
}

// Whether two faces meet at the edge; a free edge has one, the other is -1.
bool is_crease(const g::Shape& sheet, int edge) {
  const std::array<int, 2> faces = sheet.edge_faces(edge);
  return faces[0] >= 0 && faces[1] >= 0 && faces[0] != faces[1];
}

// The angle between the normals of the edge's two faces at the share `at` of
// the way along it (which way the faces are turned does not count).
double crease_angle(const g::Shape& sheet, int edge, double at) {
  std::array<gp_Vec, 2> normals;
  const std::array<int, 2> faces = sheet.edge_faces(edge);
  for (std::size_t i = 0; i < 2; ++i) {
    const TopoDS_Face& face = sheet.face(faces[i]);
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> on_face = BRep_Tool::CurveOnSurface(sheet.edge(edge), face, first, last);
    const gp_Pnt2d uv = on_face->Value(first + (last - first) * at);
    gp_Pnt p;
    gp_Vec du;
    gp_Vec dv;
    BRepAdaptor_Surface(face, false).D1(uv.X(), uv.Y(), p, du, dv);
    normals[i] = du.Crossed(dv);
  }
  const double angle = normals[0].Angle(normals[1]);
  return std::min(angle, 3.14159265358979323846 - angle);
}

// A rectangle's corner, 40 x 30, lofted to a quarter of a circle of radius 20
// that lies 60 above it: two bands of a die formed transition. The crease
// between them is sharp at the corner and gone at the circle.
ShapePtr transition_bands() {
  const auto line_to = [](const char* name, const gp_Pnt& start, const gp_Pnt& end) {
    g::PathCurve piece;
    piece.name = name;
    piece.curve.kind = g::ModelCurveKind::Line;
    piece.curve.start = start;
    piece.curve.end = end;
    return piece;
  };
  const auto arc = [](const char* name, double from, double to) {
    g::PathCurve piece;
    piece.name = name;
    piece.curve.kind = g::ModelCurveKind::Conic;
    piece.curve.center = gp_Pnt(0, 0, 60);
    piece.curve.normal = gp_Dir(0, 0, 1);
    piece.curve.x_axis = gp_Dir(1, 0, 0);
    piece.curve.major = 20;
    piece.curve.minor = 20;
    piece.curve.first = from;
    piece.curve.last = to;
    return piece;
  };
  const auto chain = [](const g::Path& curves) {
    g::LoftSection section;
    section.kind = g::LoftSection::Kind::Chain;
    section.chain = curves;
    section.normal = gp_Dir(0, 0, 1);
    return section;
  };
  const double eighth = 3.14159265358979323846 / 4;
  const gp_Pnt corner(40, 30, 0);
  g::LoftSpec spec;
  spec.feature = "F4";
  spec.sections = {chain({line_to("c1", gp_Pnt(40, 0, 0), corner), line_to("c2", corner, gp_Pnt(0, 30, 0))}),
                   chain({arc("c3", 0, eighth), arc("c4", eighth, 2 * eighth)})};
  spec.solid = false;
  return g::loft(spec);
}

// The volume, integrated closely: along a curved outline the plain integration
// is up to 0.02 mm3 off.
double close_volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1.0e-10, true);
  return props.Mass();
}

// The volume of the room over the sheet of flat faces, `thick` outside its
// creases or inside: outside them the slabs over the faces and at each crease
// the corner between the two (all at right angles); inside them (negative) the
// slabs, each cut at the planes halfway to the faces beside its own.
double room_over(const g::Shape& sheet, double thick) {
  const auto normal_of = [&](int face) {
    const gp_Pln plane = BRepAdaptor_Surface(sheet.face(face), false).Plane();
    const gp_Vec normal(plane.XAxis().Direction().Crossed(plane.YAxis().Direction()));
    return sheet.face(face).Orientation() == TopAbs_REVERSED ? normal.Reversed() : normal;
  };
  double room = 0.0;
  for (int f = 0; f < sheet.face_count(); ++f) {
    TopoDS_Shape slab =
        BRepPrimAPI_MakePrism(BRepBuilderAPI_Copy(sheet.face(f)).Shape(), normal_of(f) * thick).Shape();
    for (int e = 0; e < sheet.edge_count(); ++e) {
      const std::array<int, 2> faces = sheet.edge_faces(e);
      if (!is_crease(sheet, e) || (faces[0] != f && faces[1] != f)) {
        continue;
      }
      const BRepAdaptor_Curve crease(sheet.edge(e));
      const gp_Pnt start = crease.Value(crease.FirstParameter());
      if (thick > 0) {
        room += thick * thick * start.Distance(crease.Value(crease.LastParameter())) / 2; // half of it to each face
      } else {
        const gp_Dir nearer(normal_of(f) - normal_of(faces[0] == f ? faces[1] : faces[0]));
        const TopoDS_Face halfway = BRepBuilderAPI_MakeFace(gp_Pln(start, nearer), -100, 100, -100, 100);
        slab = BRepAlgoAPI_Common(slab, BRepPrimAPI_MakePrism(halfway, gp_Vec(nearer) * 100).Shape()).Shape();
      }
    }
    room += std::abs(close_volume(slab));
  }
  return room;
}

// How far the point lies outside the room up to `thick` over the sheet's
// faces along their normals and at its creases between the normals there. The
// creases are at right angles or, under the arch and between the transition's
// bands, less sharp.
double outside(const g::Shape& sheet, const gp_Pnt& point, double thick) {
  double least = std::numeric_limits<double>::max();
  for (int f = 0; f < sheet.face_count(); ++f) {
    const GeomAPI_ProjectPointOnSurf foot(point, BRep_Tool::Surface(sheet.face(f)));
    if (foot.NbPoints() > 0) {
      const BRepExtrema_DistShapeShape beside(BRepBuilderAPI_MakeVertex(foot.NearestPoint()).Vertex(), sheet.face(f));
      least = std::min(least, std::max(beside.Value(), foot.LowerDistance() - thick));
    }
  }
  for (int e = 0; e < sheet.edge_count(); ++e) {
    if (!is_crease(sheet, e)) {
      continue; // over a free edge the corner's room has no width
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> crease = BRep_Tool::Curve(sheet.edge(e), first, last);
    // (Straight, all of them; a loft's is a B-spline that ends with the crease,
    // which a point square to its end can miss by a rounding.)
    const gp_Pnt start = crease->Value(first);
    const gp_Vec whole(start, crease->Value(last));
    const gp_Lin straight(start, gp_Dir(whole));
    const double along = gp_Vec(start, point).Dot(gp_Vec(straight.Direction()));
    if (along >= -1.0e-6 && along <= whole.Magnitude() + 1.0e-6) {
      least = std::min(least, std::max(0.0, straight.Distance(point) - thick * std::sqrt(2.0)));
    }
  }
  return least;
}

// `within`: how far (mm) the solid may lie outside the band.
ShapePtr check_thickened(const std::string& what, const g::Shape& sheet, double thickness, bool symmetric,
                         double within) {
  // Written at once: a crash leaves the case it happened in.
  std::printf("%s\n", what.c_str());
  std::fflush(stdout);
  ShapePtr thick;
  try {
    thick = g::thicken("F5", sheet, thickness, symmetric);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what.c_str(), error.what());
  }
  CHECK(thick != nullptr);
  if (!thick) {
    return nullptr;
  }
  CHECK(BRepCheck_Analyzer(thick->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(thick->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  const double thick_to_a_side = std::abs(thickness) / (symmetric ? 2 : 1);
  double worst = 0.0;
  for (int e = 0; e < thick->edge_count(); ++e) {
    const BRepAdaptor_Curve curve(thick->edge(e));
    for (int k = 0; k <= 8; ++k) {
      const double at = curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 8.0;
      worst = std::max(worst, outside(sheet, curve.Value(at), thick_to_a_side));
    }
  }
  bool flat = true;
  for (int f = 0; f < sheet.face_count(); ++f) {
    flat = flat && BRepAdaptor_Surface(sheet.face(f)).GetType() == GeomAbs_Plane;
  }
  // Between its edges too, where the walls of flat faces are exact.
  for (int f = 0; f < thick->face_count() && flat; ++f) {
    const TopoDS_Face& face = thick->face(f);
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const BRepAdaptor_Surface surface(face, false);
    BRepTopAdaptor_FClass2d inside(face, 1.0e-9);
    for (int k = 0; k < 25; ++k) {
      const gp_Pnt2d uv(u0 + (u1 - u0) * (k % 5 + 0.5) / 5, v0 + (v1 - v0) * (k / 5 + 0.5) / 5);
      if (inside.Perform(uv) == TopAbs_IN) {
        worst = std::max(worst, outside(sheet, surface.Value(uv.X(), uv.Y()), thick_to_a_side));
      }
    }
  }
  const double volume = g::volume(*thick);
  std::printf("%s: %d faces, volume %.6f, %.3g mm outside the band\n", what.c_str(), thick->face_count(), volume, worst);
  std::fflush(stdout);
  CHECK(worst < within);
  if (flat) {
    const double room = symmetric ? room_over(sheet, thickness / 2) + room_over(sheet, -thickness / 2)
                                  : room_over(sheet, thickness);
    std::printf("%s: %.6f by the slabs\n", what.c_str(), room);
    CHECK_NEAR_TOL(close_volume(thick->occt()), room, 1.0e-6);
  }
  for (int f = 0; f < sheet.face_count(); ++f) {
    const std::string face = sheet.face_names(f).front();
    CHECK(thick->find_faces("F5:front(" + face + ")").size() == 1);
    CHECK(thick->find_faces("F5:back(" + face + ")").size() == 1);
    // One on each free edge, on the spline and on the box's own, also symmetric.
    const std::size_t walls = thick->find_faces("F5:wall(" + face + ")").size();
    std::size_t free_edges = 0;
    for (int e = 0; e < sheet.edge_count(); ++e) {
      const std::array<int, 2> faces = sheet.edge_faces(e);
      if (!is_crease(sheet, e) && (faces[0] == f || faces[1] == f)) {
        ++free_edges;
      }
    }
    CHECK(flat ? walls == free_edges : walls >= 2);
  }
  return thick;
}

void test_a_band_round_a_box_has_no_fins() {
  const ShapePtr sheet = reported_band();
  CHECK(sheet->face_count() == 4);
  check_thickened("the reported band, 1 mm", *sheet, 1.0, false, 1.0e-5);
  check_thickened("the reported band, -1 mm", *sheet, -1.0, false, 1.0e-5);
  check_thickened("the reported band, 1 mm symmetric", *sheet, 1.0, true, 1.0e-5);
}

void test_a_band_through_a_corner_of_the_box_thickens() {
  // The kernel lengthens the offsets of the three faces at that corner to one
  // point past the band and gives no sound solid, whichever way it joins them.
  const ShapePtr sheet = band_through_a_corner();
  CHECK(sheet->face_count() == 4);
  check_thickened("the band through a corner, 1 mm", *sheet, 1.0, false, 1.0e-5);
  check_thickened("the band through a corner, -1 mm", *sheet, -1.0, false, 1.0e-5);
  check_thickened("the band through a corner, 1 mm symmetric", *sheet, 1.0, true, 1.0e-5);
}

void test_a_band_with_a_curved_face_has_no_fins() {
  const ShapePtr sheet = arched_band();
  CHECK(sheet->face_count() == 4);
  // The kernel approximates the edges of a curved face's offset. Inside a
  // crease with such a face its own walls stay, straight between two edges of
  // different length, which leaves the normals a little (crease_ends.hpp); a
  // fin is 0.5 mm here.
  check_thickened("the arched band, 0.5 mm", *sheet, 0.5, false, 1.0e-3);
  check_thickened("the arched band, 1 mm symmetric", *sheet, 1.0, true, 0.02);
}

void test_a_band_with_wide_corners_is_refused_in_words() {
  // Offset by -0.5 mm first, the band's free edges end up to 0.18 mm beside their
  // common corners at the creases. The sharp walls from there are not sound, and
  // the kernel's rounded ones ended the process (port patch 8391).
  const ShapePtr sheet = g::offset_surface("F5", *reported_band(), {}, -0.5, false);
  std::string said;
  try {
    const ShapePtr thick = g::thicken("F6", *sheet, 1.0, false);
    std::printf("the offset band, 1 mm: %d faces\n", thick->face_count());
  } catch (const std::exception& error) {
    said = error.what();
  }
  std::printf("the offset band, 1 mm: %s\n", said.c_str());
  CHECK(said.find("thicken") != std::string::npos);
}

void test_a_crease_fading_into_a_tangency_thickens_symmetrically() {
  const ShapePtr sheet = transition_bands();
  CHECK(sheet->face_count() == 2);
  int creases = 0;
  for (int e = 0; e < sheet->edge_count(); ++e) {
    if (is_crease(*sheet, e)) {
      ++creases;
      const double start = crease_angle(*sheet, e, 0.0);
      const double end = crease_angle(*sheet, e, 1.0);
      std::printf("the transition's bands: a crease of %.3g and %.3g rad at its ends\n", start, end);
      CHECK(std::max(start, end) > 1.0 && std::min(start, end) < 1.0e-6);
    }
  }
  CHECK(creases == 1);
  const ShapePtr thick = check_thickened("the transition's bands, 1 mm symmetric", *sheet, 1.0, true, 0.02);
  if (thick) {
    // What the wall gains outside the crease it loses inside. Rounded outside,
    // it gains less, by estimate 0.4e-3 of the volume.
    GProp_GProps solid;
    BRepGProp::VolumeProperties(thick->occt(), solid, 1.0e-9);
    CHECK_NEAR_TOL(solid.Mass(), surface_of(sheet->occt()).Mass(), 1.0e-3);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(thicken_oblique_creases) {
  // Thicken says each of its steps on the standard error, and why the walls'
  // ends or the two sides stay the kernel's: the log of a failing case shows it.
#ifdef _WIN32
  _putenv_s("MITCAD_TRACE_THICKEN", "1");
#else
  setenv("MITCAD_TRACE_THICKEN", "1", 1);
#endif
  test::guarded("test_a_band_round_a_box_has_no_fins", test::test_a_band_round_a_box_has_no_fins);
  test::guarded("test_a_band_through_a_corner_of_the_box_thickens",
                test::test_a_band_through_a_corner_of_the_box_thickens);
  test::guarded("test_a_band_with_a_curved_face_has_no_fins", test::test_a_band_with_a_curved_face_has_no_fins);
  test::guarded("test_a_band_with_wide_corners_is_refused_in_words",
                test::test_a_band_with_wide_corners_is_refused_in_words);
  test::guarded("test_a_crease_fading_into_a_tangency_thickens_symmetrically",
                test::test_a_crease_fading_into_a_tangency_thickens_symmetrically);
  if (test::failures == 0) {
    std::puts("test_thicken_oblique_creases: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
