// SPDX-License-Identifier: MIT
#pragma once

// Two solids' boundaries compared by points (port tests 4257 and 4259).

#include <algorithm>
#include <cstdio>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

namespace port {

// Whether every face of `a` lies on the faces of `b`: points of each face
// of `a` (a 4 x 4 grid over its parameters, those inside the face) and of
// each edge (5 a edge), all within 0.01 mm (the import's geometric
// tolerance) of `b`'s faces. Checked both ways it compares the two solids'
// boundaries.
inline bool on_faces_of(const TopoDS_Shape& a, const TopoDS_Shape& b, const char* what) {
  constexpr double kTolerance = 0.01;
  constexpr int kGrid = 4;
  TopoDS_Compound faces;
  BRep_Builder builder;
  builder.MakeCompound(faces);
  for (TopExp_Explorer it(b, TopAbs_FACE); it.More(); it.Next()) {
    builder.Add(faces, it.Current());
  }
  double farthest = 0.0;
  int points = 0;
  bool measured = true;
  const auto measure = [&](const gp_Pnt& p) {
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), faces);
    if (!distance.IsDone()) {
      std::printf("%s: no distance at (%.3f, %.3f, %.3f)\n", what, p.X(), p.Y(), p.Z());
      measured = false;
      return;
    }
    if (distance.Value() > kTolerance) {
      std::printf("%s: (%.3f, %.3f, %.3f) is %.4g mm off\n", what, p.X(), p.Y(), p.Z(), distance.Value());
    }
    farthest = std::max(farthest, distance.Value());
    ++points;
  };
  for (TopExp_Explorer it(a, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const BRepAdaptor_Surface surface(face);
    for (int i = 0; i < kGrid; ++i) {
      for (int j = 0; j < kGrid; ++j) {
        const double u = u0 + (u1 - u0) * (i + 0.5) / kGrid;
        const double v = v0 + (v1 - v0) * (j + 0.5) / kGrid;
        BRepClass_FaceClassifier classifier(face, gp_Pnt2d(u, v), 1e-7);
        if (classifier.State() == TopAbs_IN) {
          measure(surface.Value(u, v));
        }
      }
    }
  }
  for (TopExp_Explorer it(a, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    for (int k = 1; k <= 5; ++k) {
      measure(curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 6.0));
    }
  }
  std::printf("%s: %d points, the farthest %.3g mm off\n", what, points, farthest);
  return measured && points > 0 && farthest <= kTolerance;
}

} // namespace port
