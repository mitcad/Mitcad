// SPDX-License-Identifier: MIT
// The join of faces on one surface (join_same_surfaces, mitcad#1261) joins
// the two halves of a full round whose middle line ends where two faces
// that do not lie on one surface meet (mitcad#4762). A strip as wide as
// twice the radius, rounded along both its long edges, is used up: the
// geometry kernel builds two quarter cylinders of one axis meeting along
// the strip's middle line, where the bodies the files store have one half
// cylinder. An imported design's strip of 1 between two sides, rounded with
// 0.5 in four places, ended at an earlier rounding's two tori on either
// side of the middle line; the rule that keeps two pieces of a rounding
// apart where two such faces meet at an end of the edge between them
// (mitcad#4542, for an edge across the rounding, where its contact passes
// from one face of the body onto another) left the halves apart: 87 faces
// against the file's 83. An edge along the rounding (a line along a
// cylinder's axis, a circle round a torus's axis) is no such edge.
//
// A wall 1 thick and 20 long whose top is a half round of 0.5 made of two
// quarter cylinders (the profile's two arcs extruded along x), its end at
// x = 0 cut into a ridge of two planes that meet along the line under the
// middle line's end. The quarters named as two roundings of one fillet:
// joined into one half cylinder holding both names, valid, the volume the
// same. The same wall with its end left square (one end face) joins as
// before. A rounding's pieces split across it still stay apart where the
// contact changes face (test_join_rounding_contact_change.cpp).
//
// (mitcad#4850) The same with both quarters' cylinders drawn from the top,
// their seam on the middle line between them: the piece placed on the
// first one's surface lies a period below it, and the join moves both into
// one span. And with the middle line's curve on one quarter moved 2e-5
// along it under a tolerance of 5e-5: the join placed a piece on the other's
// surface only where the edge's two curves agreed within 1e-5, and left the
// piece to OCCT's merge, which took the line for a seam and built a face
// over two separate spans, refused by the checker. Joined now as well.
//
// (mitcad#4850) And as the imported design's two pairs still refused: each
// quarter with a degenerated edge of 3e-14 in the parameters at its corner
// where its side line meets its square end (both its ends one vertex), as a
// rounding leaves there, and the quarters' curves of their ends ending
// 3.2e-7 of a radian into their own quarter at the middle line's ends,
// 6.4e-7 apart, within a tolerance of 1e-6. OCCT's merge took a tenth of
// its shortest edge, the degenerated one, for its tolerance in the
// parameters (at least 1e-7), did not go on from one quarter to the other
// at the middle line's end, ran along the middle line instead and built a
// face of one quarter, or left the degenerated edge as a wire of its own.
// The join leaves such edges out of the pieces before the merge: joined
// into one half cylinder, valid, the volume the same.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepLib.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_Surface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

using namespace mitcad::geometry;

namespace {

constexpr double kLength = 20.0;
constexpr double kHigh = 10.0;   // the top of the half round
constexpr double kRadius = 0.5;  // half the wall's thickness
constexpr double kRidge = 0.15;  // twice how far the end's corners are cut back

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

gp_Pnt centre(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

// The wall, its top two quarter cylinders, its end at x = 0 cut into a
// ridge with `ridge`. The quarters are named F9:fillet(E{…a}) and
// F9:fillet(E{…b}), the other faces W:f<k>.
bool on_cylinder(const TopoDS_Shape& face) {
  return BRepAdaptor_Surface(TopoDS::Face(face)).GetType() == GeomAbs_Cylinder;
}

// The middle line between the two quarter cylinders with its curve on one
// of them moved kLoose along the line and the edge's tolerance kLooseTolerance
// (still valid): the two curves of the edge, at one parameter, then lie
// further apart than the fixed 1e-5 within which the join once placed a
// piece on the other's surface, as a rounding's edges built to a tolerance
// do (mitcad#4850).
constexpr double kLoose = 2.0e-5;
constexpr double kLooseTolerance = 5.0e-5;

void loosen_middle(const TopoDS_Shape& body) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  int loosened = 0;
  for (int i = 1; i <= edge_faces.Extent(); ++i) {
    const NCollection_List<TopoDS_Shape>& faces = edge_faces.FindFromIndex(i);
    if (faces.Extent() != 2 || !on_cylinder(faces.First()) || !on_cylinder(faces.Last())) {
      continue;
    }
    const TopoDS_Edge edge = TopoDS::Edge(edge_faces.FindKey(i));
    const TopoDS_Face face = TopoDS::Face(faces.Last().Oriented(TopAbs_FORWARD));
    double f = 0.0, l = 0.0;
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, f, l);
    CHECK(!curve.IsNull());
    if (curve.IsNull()) {
      return;
    }
    // (The line runs along the cylinder's axis: v along it.)
    const occ::handle<Geom2d_Curve> moved = occ::down_cast<Geom2d_Curve>(curve->Translated(gp_Vec2d(0.0, kLoose)));
    BRep_Builder builder;
    builder.UpdateEdge(edge, moved, face, kLooseTolerance);
    builder.Range(edge, face, f, l);
    ++loosened;
  }
  CHECK(loosened == 1);
  BRepLib::UpdateTolerances(body, false);
}

// The imported design's corners (mitcad#4850): a degenerated edge kSpeck
// long in the parameters at each quarter's corner where its side line meets
// its square end (x = kLength), both its ends that corner's vertex; and the
// curves of each quarter's edges that end at the middle line's ends moved
// kEndShift along u into the quarter, under a tolerance of kCornerTolerance
// (still valid): where the middle line ends, one quarter's curve then ends
// 2 * kEndShift from the other's.
constexpr double kSpeck = 3.0e-14;
constexpr double kEndShift = 3.2e-7;
constexpr double kCornerTolerance = 1.0e-6;

void corner_points(TopoDS_Shape& body) {
  std::vector<TopoDS_Face> quarters;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    if (on_cylinder(it.Current())) {
      quarters.push_back(TopoDS::Face(it.Current()));
    }
  }
  CHECK(quarters.size() == 2);
  if (quarters.size() != 2) {
    return;
  }
  // The middle line and its ends: the edge and vertices of both quarters.
  ShapeMap edges0, edges1, vertices0, vertices1;
  TopExp::MapShapes(quarters[0], TopAbs_EDGE, edges0);
  TopExp::MapShapes(quarters[1], TopAbs_EDGE, edges1);
  TopExp::MapShapes(quarters[0], TopAbs_VERTEX, vertices0);
  TopExp::MapShapes(quarters[1], TopAbs_VERTEX, vertices1);
  ShapeMap middle_ends;
  for (int i = 1; i <= vertices0.Extent(); ++i) {
    if (vertices1.Contains(vertices0(i))) {
      middle_ends.Add(vertices0(i));
    }
  }
  CHECK(middle_ends.Extent() == 2);
  BRep_Builder builder;
  int moved = 0;
  for (const TopoDS_Face& quarter : quarters) {
    const TopoDS_Face forward = TopoDS::Face(quarter.Oriented(TopAbs_FORWARD));
    for (TopExp_Explorer x(forward, TopAbs_EDGE); x.More(); x.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(x.Current());
      if (edges0.Contains(edge) && edges1.Contains(edge)) {
        continue;
      }
      TopoDS_Vertex first, last;
      TopExp::Vertices(edge, first, last);
      const bool at_first = middle_ends.Contains(first);
      if (!at_first && !middle_ends.Contains(last)) {
        continue;
      }
      double f = 0.0, l = 0.0;
      const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, forward, f, l);
      CHECK(!curve.IsNull());
      if (curve.IsNull()) {
        continue;
      }
      // (Into the quarter: towards the curve's other end in u.)
      const gp_Pnt2d middle = curve->Value(at_first ? f : l);
      const gp_Pnt2d other = curve->Value(at_first ? l : f);
      const double shift = other.X() > middle.X() ? kEndShift : -kEndShift;
      builder.UpdateEdge(edge, occ::down_cast<Geom2d_Curve>(curve->Translated(gp_Vec2d(shift, 0.0))), forward,
                         kCornerTolerance);
      builder.Range(edge, forward, f, l);
      ++moved;
    }
  }
  CHECK(moved == 4);
  // A degenerated edge at each quarter's side corner of the square end, in
  // its wire after the edge that reaches the corner.
  const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
  int put = 0;
  for (const TopoDS_Face& quarter : quarters) {
    const TopoDS_Face forward = TopoDS::Face(quarter.Oriented(TopAbs_FORWARD));
    TopoDS_Vertex corner;
    for (TopExp_Explorer x(forward, TopAbs_VERTEX); x.More() && corner.IsNull(); x.Next()) {
      const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(x.Current()));
      if (std::abs(p.X() - kLength) < 1.0e-6 && std::abs(p.Z() - (kHigh - kRadius)) < 1.0e-6) {
        corner = TopoDS::Vertex(x.Current());
      }
    }
    CHECK(!corner.IsNull());
    if (corner.IsNull()) {
      continue;
    }
    TopLoc_Location location;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(forward, location);
    const gp_Pnt2d at = BRep_Tool::Parameters(corner, forward);
    const occ::handle<Geom2d_Curve> line = new Geom2d_Line(at, gp_Dir2d(0.0, 1.0));
    TopoDS_Edge speck;
    builder.MakeEdge(speck);
    builder.UpdateEdge(speck, line, surface, location, kCornerTolerance);
    builder.Range(speck, 0.0, kSpeck);
    builder.Degenerated(speck, true);
    builder.Add(speck, corner.Oriented(TopAbs_FORWARD));
    builder.Add(speck, corner.Oriented(TopAbs_REVERSED));
    builder.UpdateVertex(TopoDS::Vertex(corner.Oriented(TopAbs_FORWARD)), 0.0, speck, kCornerTolerance);
    builder.UpdateVertex(TopoDS::Vertex(corner.Oriented(TopAbs_REVERSED)), kSpeck, speck, kCornerTolerance);
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    bool placed = false;
    for (BRepTools_WireExplorer x(BRepTools::OuterWire(forward), forward); x.More(); x.Next()) {
      builder.Add(wire, x.Current());
      if (!placed && TopExp::LastVertex(x.Current(), true).IsSame(corner)) {
        builder.Add(wire, speck);
        placed = true;
      }
    }
    CHECK(placed);
    wire.Closed(true);
    TopoDS_Face face;
    builder.MakeFace(face, surface, location, BRep_Tool::Tolerance(forward));
    builder.Add(face, wire);
    face.Orientation(quarter.Orientation());
    reshape->Replace(quarter, face);
    put += placed ? 1 : 0;
  }
  CHECK(put == 2);
  body = reshape->Apply(body);
  BRepLib::UpdateTolerances(body, false);
}

// The number of degenerated edges of a shape's cylinder faces.
int degenerated_on_cylinders(const TopoDS_Shape& shape) {
  ShapeMap found;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    if (!on_cylinder(f.Current())) {
      continue;
    }
    for (TopExp_Explorer e(f.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      if (BRep_Tool::Degenerated(TopoDS::Edge(e.Current()))) {
        found.Add(e.Current());
      }
    }
  }
  return found.Extent();
}

ShapePtr wall(bool ridge, bool seam_on_middle = false, bool loose_middle = false, bool corners = false) {
  // The wall's section (in the plane x = 0) extruded along x, its top two
  // quarter circles of one centre, each drawn from the wall's side up to
  // the top: extruded as cylinders (canonized), each with its seam where
  // its circle starts, at a side, none on the top line where they meet.
  // With `seam_on_middle` each is drawn from the top down to its side:
  // both cylinders then have their seam on the top line, the middle line
  // between the quarters (mitcad#4850).
  const double c = kHigh - kRadius;
  const double s = std::sqrt(0.5);
  BRepBuilderAPI_MakeWire profile;
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, 0), gp_Pnt(0, 2.0 * kRadius, 0)).Edge());
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 2.0 * kRadius, 0), gp_Pnt(0, 2.0 * kRadius, c)).Edge());
  for (const double side : {1.0, -1.0}) {
    const gp_Pnt from(0, kRadius + side * kRadius, c);
    const gp_Pnt mid(0, kRadius + side * kRadius * s, c + kRadius * s);
    const gp_Pnt top(0, kRadius, kHigh);
    const occ::handle<Geom_TrimmedCurve> arc =
        seam_on_middle ? GC_MakeArcOfCircle(top, mid, from).Value() : GC_MakeArcOfCircle(from, mid, top).Value();
    profile.Add(BRepBuilderAPI_MakeEdge(arc).Edge());
  }
  profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, c), gp_Pnt(0, 0, 0)).Edge());
  CHECK(profile.IsDone());
  TopoDS_Shape body = BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile.Wire()).Face(),
                                            gp_Vec(kLength, 0, 0), false, true)
                          .Shape();
  if (ridge) {
    // Two triangular prisms along z, each with a side on a plane through
    // the line x = 0, y = 0.5: the end's corners cut back by kRidge / 2.
    for (const double side : {-1.0, 1.0}) {
      const gp_Vec along(2.0 * kRidge, 2.0 * side, 0);
      const gp_Pnt a = gp_Pnt(0, 0.5, -1).Translated(along);
      const gp_Pnt b = gp_Pnt(0, 0.5, -1).Translated(-along);
      const gp_Pnt o(-1, 0.5 + 2.0 * side, -1);
      BRepBuilderAPI_MakePolygon triangle(a, b, o, true);
      const TopoDS_Shape tool =
          BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(triangle.Wire()).Face(), gp_Vec(0, 0, kHigh + 2)).Shape();
      BRepAlgoAPI_Cut cut(body, tool);
      CHECK(cut.IsDone());
      body = cut.Shape();
    }
  }
  if (loose_middle) {
    loosen_middle(body);
  }
  if (corners) {
    corner_points(body);
  }
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    std::string name = "W:f" + std::to_string(k++);
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_Cylinder) {
      name = centre(it.Current()).Y() < 0.5 ? "F9:fillet(E{W:top|W:front})" : "F9:fillet(E{W:top|W:back})";
    }
    names.push_back({it.Current(), {name}});
  }
  return std::make_shared<Shape>(body, names);
}

std::vector<int> cylinders(const Shape& shape) {
  std::vector<int> out;
  for (int f = 0; f < shape.face_count(); ++f) {
    if (BRepAdaptor_Surface(shape.face(f)).GetType() == GeomAbs_Cylinder) {
      out.push_back(f);
    }
  }
  return out;
}

bool holds(const Shape& shape, int face, const std::string& name) {
  const NameList& names = shape.face_names(face);
  return std::find(names.begin(), names.end(), name) != names.end();
}

void check_joined(bool ridge, bool seam_on_middle = false, bool loose_middle = false, bool corners = false) {
  std::printf("a full round's halves, the wall's end %s%s%s%s\n", ridge ? "a ridge of two planes" : "square",
              seam_on_middle ? ", the seams on the middle line" : "",
              loose_middle ? ", the middle line's curves apart within its tolerance" : "",
              corners ? ", a degenerated edge at a corner of each quarter" : "");
  const ShapePtr body = wall(ridge, seam_on_middle, loose_middle, corners);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(cylinders(*body).size() == 2);
  CHECK(degenerated_on_cylinders(body->occt()) == (corners ? 2 : 0));
  const double before = volume_of(body->occt());
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  const std::vector<int> round = cylinders(*joined);
  CHECK(round.size() == 1);
  if (round.size() != 1) {
    return;
  }
  CHECK(holds(*joined, round.front(), "F9:fillet(E{W:top|W:front})"));
  CHECK(holds(*joined, round.front(), "F9:fillet(E{W:top|W:back})"));
  CHECK_NEAR(volume_of(joined->occt()), before);
  // (The degenerated corner edges left out of the joined half cylinder.)
  CHECK(degenerated_on_cylinders(joined->occt()) == 0);
}

} // namespace

MITCAD_BUNDLED_TEST(join_full_round_middle) {
  check_joined(true);
  check_joined(false);
  // (mitcad#4850) Both quarters' seams on the middle line between them; and
  // that line's two curves apart within its tolerance, more than 1e-5.
  check_joined(true, true);
  check_joined(false, true);
  check_joined(true, true, true);
  check_joined(true, false, true);
  // (mitcad#4850) The imported design's corners: a degenerated edge of
  // 3e-14 at a corner of each quarter, their curves 6.4e-7 apart at the
  // middle line's ends.
  check_joined(true, true, false, true);
  check_joined(false, true, false, true);
  check_joined(true, false, false, true);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("test_join_full_round_middle: all checks passed\n");
  return 0;
}
