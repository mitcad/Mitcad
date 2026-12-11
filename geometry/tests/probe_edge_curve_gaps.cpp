// SPDX-License-Identifier: MIT
// How far each edge's 3D curve lies from its curves on its faces, on a body
// exported as .brep (mitcad#3986, the reported design of mitcad#3711: a
// rounding on a thickened, stitched sweep whose edges lay up to 0.47 mm off
// their faces while the body still passed the checker, its tolerances
// widened to cover the gap). Measured exactly, as geometry/src/dressup.cpp's
// widen_inherited_curve_tolerances and the test
// geometry/tests/test_fillet_thickened_sweep_wall.cpp measure it
// (BRepLib_ValidateEdge with its exact method, on every face of the edge).
//
// Prints, one item per line:
//   solids <n>             the solids in the file
//   valid <0|1>            the kernel's checker on the whole shape
//   edges <n>              the edges measured (degenerate ones left out)
//   largest_gap <mm>       the largest gap of any edge
//   largest_tolerance <mm> the largest edge tolerance
//   over_limit <n>         the edges whose gap exceeds --limit
// and then, for each edge over the limit (the largest first, at most 20),
//   edge <index> gap <mm> tolerance <mm> at <x> <y> <z> faces <types>
// (the edge's index in the shape's edge map, the middle of its 3D curve,
// the surface types of its faces), so that a failure names the place.
//
// test_probe_edge_curve_gaps <body.brep> [--limit MM]
//
// --limit defaults to 0.01 mm. Exits 2 when the body cannot be read, else
// 0: the caller judges the lines.

#include <algorithm>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

#include <Adaptor3d_Curve.hxx>
#include <Adaptor3d_CurveOnSurface.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepLib_ValidateEdge.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

namespace {

using EdgeFaces = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// A gap that could not be measured (the measurement threw): counted as far
// beyond any limit.
constexpr double kUnmeasured = 1.0e9;

const char* surface_type(GeomAbs_SurfaceType type) {
  switch (type) {
  case GeomAbs_Plane:
    return "plane";
  case GeomAbs_Cylinder:
    return "cylinder";
  case GeomAbs_Cone:
    return "cone";
  case GeomAbs_Sphere:
    return "sphere";
  case GeomAbs_Torus:
    return "torus";
  case GeomAbs_BezierSurface:
    return "bezier";
  case GeomAbs_BSplineSurface:
    return "bspline";
  case GeomAbs_SurfaceOfRevolution:
    return "revolution";
  case GeomAbs_SurfaceOfExtrusion:
    return "extrusion";
  case GeomAbs_OffsetSurface:
    return "offset";
  case GeomAbs_OtherSurface:
    break;
  }
  return "other";
}

struct EdgeGap {
  int index = 0;
  double gap = 0.0;
  double tolerance = 0.0;
  gp_Pnt middle;
  std::string faces;
};

// The edge's largest distance between its 3D curve and its curve on each
// of its faces.
EdgeGap measure(int index, const TopoDS_Edge& edge, const NCollection_List<TopoDS_Shape>& faces) {
  EdgeGap out;
  out.index = index;
  out.tolerance = BRep_Tool::Tolerance(edge);
  // (As BRepLib_ValidateEdge takes it: a handle of the base adaptor.)
  const occ::handle<Adaptor3d_Curve> curve = new BRepAdaptor_Curve(edge);
  out.middle = curve->Value((curve->FirstParameter() + curve->LastParameter()) / 2.0);
  for (const TopoDS_Shape& face : faces) {
    const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(forward);
    out.faces += out.faces.empty() ? "" : "|";
    out.faces += surface.IsNull() ? "none" : surface_type(GeomAdaptor_Surface(surface).GetType());
    if (surface.IsNull()) {
      continue;
    }
    // Both uses of a seam, each with its own curve on the face.
    for (TopExp_Explorer e(forward, TopAbs_EDGE); e.More(); e.Next()) {
      if (!e.Current().IsSame(edge)) {
        continue;
      }
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom2d_Curve> pcurve =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(e.Current()), forward, first, last);
      if (pcurve.IsNull()) {
        out.gap = std::max(out.gap, kUnmeasured);
        continue;
      }
      const occ::handle<Adaptor3d_CurveOnSurface> on_surface = new Adaptor3d_CurveOnSurface(
          new Geom2dAdaptor_Curve(pcurve, first, last), new GeomAdaptor_Surface(surface));
      try {
        OCC_CATCH_SIGNALS
        BRepLib_ValidateEdge validate(curve, on_surface, BRep_Tool::SameParameter(edge));
        validate.SetExactMethod(true);
        validate.Process();
        out.gap = std::max(out.gap, validate.IsDone() ? validate.GetMaxDistance() : kUnmeasured);
      } catch (const Standard_Failure&) {
        out.gap = std::max(out.gap, kUnmeasured);
      }
    }
  }
  return out;
}

} // namespace

int main(int argc, char** argv) {
  double limit = 0.01;
  if (argc == 4 && std::string(argv[2]) == "--limit") {
    limit = std::atof(argv[3]);
  } else if (argc != 2) {
    std::fprintf(stderr, "usage: test_probe_edge_curve_gaps <body.brep> [--limit MM]\n");
    return 2;
  }
  TopoDS_Shape body;
  BRep_Builder builder;
  if (!BRepTools::Read(body, argv[1], builder) || body.IsNull()) {
    std::fprintf(stderr, "cannot read %s\n", argv[1]);
    return 2;
  }

  int solids = 0;
  for (TopExp_Explorer e(body, TopAbs_SOLID); e.More(); e.Next()) {
    ++solids;
  }
  const bool valid = BRepCheck_Analyzer(body).IsValid();

  EdgeFaces faces_of;
  TopExp::MapShapesAndUniqueAncestors(body, TopAbs_EDGE, TopAbs_FACE, faces_of);
  std::vector<EdgeGap> gaps;
  double largest_tolerance = 0.0;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces_of.FindKey(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    gaps.push_back(measure(i, edge, faces_of(i)));
    largest_tolerance = std::max(largest_tolerance, gaps.back().tolerance);
  }
  std::sort(gaps.begin(), gaps.end(), [](const EdgeGap& a, const EdgeGap& b) { return a.gap > b.gap; });
  const std::size_t over = static_cast<std::size_t>(
      std::count_if(gaps.begin(), gaps.end(), [limit](const EdgeGap& g) { return g.gap > limit; }));

  std::printf("solids %d\n", solids);
  std::printf("valid %d\n", valid ? 1 : 0);
  std::printf("edges %zu\n", gaps.size());
  std::printf("largest_gap %.6f\n", gaps.empty() ? 0.0 : gaps.front().gap);
  std::printf("largest_tolerance %.6f\n", largest_tolerance);
  std::printf("over_limit %zu\n", over);
  for (std::size_t i = 0; i < over && i < 20; ++i) {
    const EdgeGap& g = gaps[i];
    std::printf("edge %d gap %.6f tolerance %.6f at %.4f %.4f %.4f faces %s\n", g.index, g.gap, g.tolerance,
                g.middle.X(), g.middle.Y(), g.middle.Z(), g.faces.c_str());
  }
  return 0;
}
