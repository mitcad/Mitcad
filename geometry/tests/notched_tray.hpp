// SPDX-License-Identifier: MIT
#pragma once

// The tray of MitCad Cloud report #2361 (mitcad#6133), built with OCCT alone
// for its port patch's test and the shell's: 120 x 120 at its bottom
// (z = 0) and 50 high, its four sides leaning in 10 degrees, their edges
// rounded 19.4; a pocket 70 x 70 at its floor (z = 13), its walls leaning
// out 10 degrees, their edges rounded 10 and its floor's edge 5; a round
// notch, a cylinder of 5 along y in the top's plane, across the front of the
// rim; the notch's two edges with the top rounded 1.5, then the rim's outer
// and inner edges, all through the notch. The notch is one face, as in the
// report, or two (Notch::Split): its cylinder's seam along its lowest line.

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Curve.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

namespace tray {

// Where the notch's cylinder has its seam: along the notch's edge with the top,
// which is rounded away, or along the notch's lowest line, where it parts the
// notch and the rim's roundings in it into two faces each. (Given always: from
// the axis alone it lies along the lowest line.)
enum class Notch { Whole, Split };

// How far the body is built.
enum class Stage {
  Plain, // without the notch
  Half, // the notch, its two edges with the top rounded
  Notched // and the rim's edges: the reported body
};

inline double lean() { return 10.0 * std::acos(-1.0) / 180.0; }

// The volumes of the walls 2 inside with the bottom open, integrated to 1e-9
// (the reported body's is also the body's, 389987.210, less the cavity of the
// same tray without the rim's roundings, 312829.855). Integrated without a
// tolerance they lie up to 2.2 off, by where the notch's seam is.
inline double wall_volume(Stage stage) {
  return stage == Stage::Plain ? 77443.021 : stage == Stage::Half ? 77375.170 : 77157.355;
}

// The box of half width `half` at z0, `height` high, its sides leaning by
// `angle` about their edges at z0 (inwards going up where positive).
inline TopoDS_Shape leaning_box(double half, double z0, double height, double angle) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-half, -half, z0), 2 * half, 2 * half, height).Shape();
  BRepOffsetAPI_DraftAngle draft(box);
  for (TopExp_Explorer it(box, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    if (std::abs(BRepAdaptor_Surface(face).Plane().Axis().Direction().Z()) < 0.5) {
      draft.Add(face, gp_Dir(0, 0, 1), angle, gp_Pln(gp_Pnt(0, 0, z0), gp_Dir(0, 0, 1)));
    }
  }
  draft.Build();
  return draft.IsDone() ? draft.Shape() : TopoDS_Shape();
}

// The edges of the shape nearest to the points by their middles, each within
// a tenth of a millimetre; fewer where one has none.
inline std::vector<TopoDS_Edge> edges_at(const TopoDS_Shape& shape, std::initializer_list<gp_Pnt> points) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(shape, TopAbs_EDGE, all);
  std::vector<TopoDS_Edge> found;
  for (const gp_Pnt& point : points) {
    for (int i = 1; i <= all.Extent(); ++i) {
      double first = 0.0;
      double last = 0.0;
      const TopoDS_Edge& edge = TopoDS::Edge(all(i));
      const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
      if (!curve.IsNull() && curve->Value(0.5 * (first + last)).Distance(point) < 0.1) {
        found.push_back(edge);
        break;
      }
    }
  }
  return found;
}

// The edges at the points rounded with `radius`, their smooth chains with
// them; a null shape where one is missing or the rounding fails.
inline TopoDS_Shape rounded(const TopoDS_Shape& body, std::initializer_list<gp_Pnt> points, double radius) {
  if (body.IsNull()) {
    return TopoDS_Shape();
  }
  const std::vector<TopoDS_Edge> edges = edges_at(body, points);
  if (edges.size() != points.size()) {
    std::fprintf(stderr, "tray: %zu of %zu edges to round %g found\n", edges.size(), points.size(), radius);
    return TopoDS_Shape();
  }
  BRepFilletAPI_MakeFillet fillet(body);
  for (const TopoDS_Edge& edge : edges) {
    fillet.Add(radius, edge);
  }
  fillet.Build();
  if (!fillet.IsDone()) {
    std::fprintf(stderr, "tray: the rounding of %g is not done\n", radius);
    return TopoDS_Shape();
  }
  return fillet.Shape();
}

// The tray up to `stage`; a null shape where a step fails.
inline TopoDS_Shape body(Stage stage, Notch split = Notch::Whole) {
  try {
    const double side = 60.0 - 25.0 * std::tan(lean()); // the sides' middles, z = 25
    const double top = 60.0 - 50.0 * std::tan(lean()); // the rim's outer edge, z = 50
    const double wall = 35.0 + 18.5 * std::tan(lean()); // the pocket's walls' middles, z = 31.5
    const double mouth = 35.0 + 37.0 * std::tan(lean()); // the rim's inner edge, z = 50
    const TopoDS_Shape outside = rounded(leaning_box(60.0, 0.0, 50.0, lean()),
                                         {gp_Pnt(side, side, 25), gp_Pnt(-side, side, 25), gp_Pnt(-side, -side, 25),
                                          gp_Pnt(side, -side, 25)},
                                         19.4);
    if (outside.IsNull()) {
      return TopoDS_Shape();
    }
    BRepAlgoAPI_Cut pocket(outside, leaning_box(35.0, 13.0, 37.0, -lean()));
    const TopoDS_Shape corners = rounded(pocket.Shape(),
                                         {gp_Pnt(wall, wall, 31.5), gp_Pnt(-wall, wall, 31.5),
                                          gp_Pnt(-wall, -wall, 31.5), gp_Pnt(wall, -wall, 31.5)},
                                         10.0);
    const TopoDS_Shape plain = rounded(corners, {gp_Pnt(0, 35, 13)}, 5.0);
    if (plain.IsNull() || stage == Stage::Plain) {
      return plain;
    }
    const gp_Ax2 across_the_front(gp_Pnt(0, 0, 50), gp_Dir(0, -1, 0),
                                  split == Notch::Split ? gp_Dir(0, 0, -1) : gp_Dir(-1, 0, 0));
    BRepAlgoAPI_Cut notch(plain, BRepPrimAPI_MakeCylinder(across_the_front, 5, 90).Shape());
    const double across = -0.5 * (top + mouth);
    const TopoDS_Shape half = rounded(notch.Shape(), {gp_Pnt(5, across, 50), gp_Pnt(-5, across, 50)}, 1.5);
    if (half.IsNull() || stage == Stage::Half) {
      return half;
    }
    return rounded(half, {gp_Pnt(top, 0, 50), gp_Pnt(mouth, 0, 50)}, 1.5);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "tray: %s\n", failure.what());
    return TopoDS_Shape();
  }
}

// The bottom, to open.
inline TopoDS_Face bottom(const TopoDS_Shape& body) {
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    if (std::abs(props.CentreOfMass().Z()) < 1e-6) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

} // namespace tray
