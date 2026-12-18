// SPDX-License-Identifier: MIT
// The join of faces on one surface (join_same_surfaces, mitcad#1261) joins
// pieces of one cylinder whose edges' curves on it lie a period apart
// (mitcad#5044). Two cases the geometry kernel leaves:
//
// - A piece in a notch of a face closed round the cylinder, whose curves
//   run a turn on from the face's: the edges between them each have two
//   curves on the surface, a period apart, which the merge took for the
//   surface's seam and kept, leaving the pieces apart (an extrusion's band
//   beside a cylinder closed round, pattern copies' strips in notches of
//   the face they cut into: a design's cylinder in four faces where the
//   file has one).
// - A piece whose wire jumps a turn and back (the curve of one of its edges
//   a period from the others'): the merge joined it with the piece beside
//   it into a wire that did not close, and the join was refused (a
//   rounding's quarter cylinders, two where the file has one half).
//
// The curves move by whole periods only; the joined face is valid and the
// volume stays.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepFeat_SplitShape.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_Surface.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec2d.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

using namespace mitcad::geometry;

namespace {

const double kPi = std::acos(-1.0);

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int cylinder_faces(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer x(shape, TopAbs_FACE); x.More(); x.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(x.Current()), false).GetType() == GeomAbs_Cylinder) {
      ++count;
    }
  }
  return count;
}

ShapePtr named(const TopoDS_Shape& shape) {
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer x(shape, TopAbs_FACE); x.More(); x.Next()) {
    names.push_back({x.Current(), {"B:f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(shape, names);
}

// The cylinder's round side of `solid`.
TopoDS_Face round_side(const TopoDS_Shape& solid) {
  for (TopExp_Explorer x(solid, TopAbs_FACE); x.More(); x.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(x.Current()), false).GetType() == GeomAbs_Cylinder) {
      return TopoDS::Face(x.Current());
    }
  }
  return TopoDS_Face();
}

// An edge on `surface` along the straight line from `from` to `to` in its
// parameters.
TopoDS_Edge edge_on(const occ::handle<Geom_Surface>& surface, const gp_Pnt2d& from, const gp_Pnt2d& to) {
  const occ::handle<Geom2d_Line> line = new Geom2d_Line(from, gp_Dir2d(gp_Vec2d(from, to)));
  TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(line, surface, 0.0, from.Distance(to)).Edge();
  BRepLib::BuildCurves3d(edge);
  return edge;
}

// The curves on `face`'s surface of its edges moved a turn on along u:
// those `only` names (all where it is empty), each edge it shares with
// `beside` (on the same surface) given a curve for each face, `beside`'s
// as it was.
void moved_a_turn(const TopoDS_Face& face, const TopoDS_Face& beside, const std::vector<TopoDS_Edge>& only) {
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, location);
  BRep_Builder builder;
  ShapeMap theirs;
  TopExp::MapShapes(beside, TopAbs_EDGE, theirs);
  for (TopExp_Explorer x(face, TopAbs_EDGE); x.More(); x.Next()) {
    const TopoDS_Edge used = TopoDS::Edge(x.Current());
    bool chosen = only.empty();
    for (const TopoDS_Edge& e : only) {
      chosen = chosen || e.IsSame(used);
    }
    if (!chosen) {
      continue;
    }
    const TopoDS_Edge edge = TopoDS::Edge(used.Oriented(TopAbs_FORWARD));
    double f = 0.0;
    double l = 0.0;
    const occ::handle<Geom2d_Curve> mine = BRep_Tool::CurveOnSurface(used, face, f, l);
    CHECK(!mine.IsNull());
    if (mine.IsNull()) {
      return;
    }
    const occ::handle<Geom2d_Curve> moved = occ::down_cast<Geom2d_Curve>(mine->Copy());
    moved->Translate(gp_Vec2d(2.0 * kPi, 0.0));
    const double tolerance = BRep_Tool::Tolerance(edge);
    if (theirs.Contains(used)) {
      if (used.Orientation() == TopAbs_FORWARD) {
        builder.UpdateEdge(edge, moved, mine, surface, location, tolerance);
      } else {
        builder.UpdateEdge(edge, mine, moved, surface, location, tolerance);
      }
    } else {
      builder.UpdateEdge(edge, moved, surface, location, tolerance);
    }
    builder.Range(edge, surface, location, f, l);
  }
}

// The faces of `solid` on its cylinder: the one whose parameters start at
// u = `start`, and the other.
std::pair<TopoDS_Face, TopoDS_Face> pieces(const TopoDS_Shape& solid, double start) {
  TopoDS_Face at;
  TopoDS_Face other;
  for (TopExp_Explorer x(solid, TopAbs_FACE); x.More(); x.Next()) {
    const TopoDS_Face& face = TopoDS::Face(x.Current());
    if (BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Cylinder) {
      continue;
    }
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    (std::abs(u0 - start) < 1.0e-9 ? at : other) = face;
  }
  return {at, other};
}

void joined_into_one(const ShapePtr& body, const char* what) {
  const int before = cylinder_faces(body->occt());
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  const int after = cylinder_faces(joined->occt());
  std::printf("join pieces a turn apart: %s: %d faces on the cylinder before, %d joined\n", what, before, after);
  CHECK(before == 2);
  CHECK(after == 1);
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  CHECK(std::abs(volume_of(joined->occt()) - volume_of(body->occt())) < 1.0e-7 * volume_of(body->occt()));
  // The joined face holds both pieces' names.
  for (int i = 0; i < joined->face_count(); ++i) {
    if (BRepAdaptor_Surface(joined->face(i), false).GetType() == GeomAbs_Cylinder) {
      CHECK(joined->face_names(i).size() == 2);
    }
  }
}

// A cylinder (radius 10, height 10) whose round side has a notch piece cut
// out of its top, from u = pi/4 to pi/2 down to v = 5, its curves a turn on
// from the closed face round it.
void test_notch_piece_a_turn_on() {
  BRepPrimAPI_MakeCylinder make(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 10.0, 10.0);
  make.Build();
  CHECK(make.IsDone());
  const TopoDS_Shape solid = make.Shape();
  const TopoDS_Face side = round_side(solid);
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(side, location);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(edge_on(surface, gp_Pnt2d(kPi / 4.0, 10.0), gp_Pnt2d(kPi / 4.0, 5.0)));
  wire.Add(edge_on(surface, gp_Pnt2d(kPi / 4.0, 5.0), gp_Pnt2d(kPi / 2.0, 5.0)));
  wire.Add(edge_on(surface, gp_Pnt2d(kPi / 2.0, 5.0), gp_Pnt2d(kPi / 2.0, 10.0)));
  CHECK(wire.IsDone());
  BRepFeat_SplitShape split(solid);
  split.Add(wire.Wire(), side);
  split.Build();
  CHECK(split.IsDone());
  if (!split.IsDone()) {
    return;
  }
  const auto [notch, rest] = pieces(split.Shape(), kPi / 4.0);
  CHECK(!notch.IsNull() && !rest.IsNull());
  if (notch.IsNull() || rest.IsNull()) {
    return;
  }
  TopLoc_Location l1;
  TopLoc_Location l2;
  CHECK(BRep_Tool::Surface(notch, l1) == BRep_Tool::Surface(rest, l2));
  moved_a_turn(notch, rest, {});
  joined_into_one(named(split.Shape()), "a notch piece a turn on");
}

// A quarter of the cylinder (u from 0 to pi/2) whose round side is split
// along u = pi/4, the second piece's top arc a turn on from its other
// edges.
void test_piece_jumping_a_turn() {
  BRepPrimAPI_MakeCylinder make(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 10.0, 10.0, kPi / 2.0);
  make.Build();
  CHECK(make.IsDone());
  const TopoDS_Shape solid = make.Shape();
  const TopoDS_Face side = round_side(solid);
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(side, location);
  BRepFeat_SplitShape split(solid);
  split.Add(edge_on(surface, gp_Pnt2d(kPi / 4.0, 0.0), gp_Pnt2d(kPi / 4.0, 10.0)), side);
  split.Build();
  CHECK(split.IsDone());
  if (!split.IsDone()) {
    return;
  }
  const auto [second, first] = pieces(split.Shape(), kPi / 4.0);
  CHECK(!second.IsNull() && !first.IsNull());
  if (second.IsNull() || first.IsNull()) {
    return;
  }
  // (Its top arc: the edge whose curve runs along v = 10.)
  std::vector<TopoDS_Edge> top;
  for (TopExp_Explorer x(second, TopAbs_EDGE); x.More(); x.Next()) {
    double f = 0.0;
    double l = 0.0;
    const occ::handle<Geom2d_Curve> c = BRep_Tool::CurveOnSurface(TopoDS::Edge(x.Current()), second, f, l);
    if (!c.IsNull() && std::abs(c->Value(f).Y() - 10.0) < 1.0e-9 && std::abs(c->Value(l).Y() - 10.0) < 1.0e-9) {
      top.push_back(TopoDS::Edge(x.Current()));
    }
  }
  CHECK(top.size() == 1);
  moved_a_turn(second, first, top);
  joined_into_one(named(split.Shape()), "a piece whose wire jumps a turn");
}

} // namespace

MITCAD_BUNDLED_TEST(join_pieces_a_turn_apart) {
  test::guarded("notch_piece_a_turn_on", test_notch_piece_a_turn_on);
  test::guarded("piece_jumping_a_turn", test_piece_jumping_a_turn);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("pieces of one cylinder a period apart are joined: ok\n");
  return 0;
}
