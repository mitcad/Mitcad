// SPDX-License-Identifier: MIT
// A probe of the shell cavity's inward offset (mitcad#4550): no ctest, run
// by hand on a body the cavity wrote with MITCAD_SHELL_DUMP
// (shell-<stamp>-<n>-cavity-offset-input.brep: the body the cavity offsets,
// after its thin parts were taken away). Prints, never fails.
//
// test_geometry_loft_shell probe_shell_cavity_offset <body.brep> <thickness>
//
// Printed: the body's check, every face (index, surface, area, wires,
// edges, the largest tolerance of its edges and vertices, the edges shorter
// than a micrometre or with a tolerance above 1e-5); the geometry kernel's
// inward offset of the body as the cavity runs it (`thickness` in, sharp
// joins, the skin mode, no complete intersection): done or its error, and
// for a result every sub-shape the checker finds at fault, with the input
// faces it comes from; then the same offset of the body with its faces on
// one surface unified, and of the body fixed by the shape healing.

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_ListOfStatus.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Status.hxx>
#include <BRepGProp.hxx>
#include <BRepOffset_MakeOffset.hxx>
#include <BRepOffset_Mode.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Message_ProgressRange.hxx>
#include <NCollection_IndexedMap.hxx>
#include <ShapeFix_Shape.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>

#include "bundled_test.hpp"
#include "mitcad/geometry/guard.hpp"

namespace {

using FaceMap = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;

const char* surface_kind(const TopoDS_Face& face) {
  switch (BRepAdaptor_Surface(face, false).GetType()) {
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
  default:
    return "other";
  }
}

double length_of(const TopoDS_Edge& edge) {
  GProp_GProps props;
  BRepGProp::LinearProperties(edge, props);
  return props.Mass();
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

std::string box_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::Add(shape, box);
  if (box.IsVoid()) {
    return "(void)";
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  char text[200];
  std::snprintf(text, sizeof text, "(%.4f %.4f %.4f)-(%.4f %.4f %.4f)", x0, y0, z0, x1, y1, z1);
  return text;
}

void describe_faces(const TopoDS_Shape& body, const FaceMap& faces) {
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Face& face = TopoDS::Face(faces(i));
    int wires = 0;
    for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
      ++wires;
    }
    int edges = 0;
    double tolerance = BRep_Tool::Tolerance(face);
    std::string odd;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      ++edges;
      tolerance = std::max(tolerance, BRep_Tool::Tolerance(edge));
      const double length = BRep_Tool::Degenerated(edge) ? -1.0 : length_of(edge);
      if ((length >= 0.0 && length < 1e-3) || BRep_Tool::Tolerance(edge) > 1e-5) {
        char text[200];
        std::snprintf(text, sizeof text, " [edge %.3g mm, tolerance %.3g, %s]", length, BRep_Tool::Tolerance(edge),
                      box_of(edge).c_str());
        odd += text;
      }
    }
    for (TopExp_Explorer v(face, TopAbs_VERTEX); v.More(); v.Next()) {
      tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(v.Current())));
    }
    std::printf("face %d: %s, area %.6g, %d wires, %d edges, tolerance up to %.3g, box %s%s\n", i - 1,
                surface_kind(face), area_of(face), wires, edges, tolerance, box_of(face).c_str(), odd.c_str());
  }
  (void)body;
}

// The faults the checker finds in `shape`, each with the input faces the
// offset made it from (`maker` null: none).
void faults(const TopoDS_Shape& shape, const FaceMap& input, BRepOffset_MakeOffset* maker) {
  BRepCheck_Analyzer check(shape);
  std::printf("  valid: %s\n", check.IsValid() ? "yes" : "NO");
  if (check.IsValid()) {
    return;
  }
  int printed = 0;
  for (const TopAbs_ShapeEnum kind : {TopAbs_VERTEX, TopAbs_EDGE, TopAbs_WIRE, TopAbs_FACE, TopAbs_SHELL,
                                      TopAbs_SOLID}) {
    FaceMap subs;
    TopExp::MapShapes(shape, kind, subs);
    for (int i = 1; i <= subs.Extent() && printed < 40; ++i) {
      const occ::handle<BRepCheck_Result>& result = check.Result(subs(i));
      if (result.IsNull()) {
        continue;
      }
      std::string statuses;
      for (const BRepCheck_Status status : result->Status()) {
        if (status != BRepCheck_NoError) {
          statuses += " " + std::to_string(static_cast<int>(status));
        }
      }
      if (statuses.empty()) {
        continue;
      }
      ++printed;
      std::string from;
      if (maker != nullptr && kind == TopAbs_FACE) {
        for (int f = 1; f <= input.Extent(); ++f) {
          for (const TopoDS_Shape& image : maker->Generated(input(f))) {
            if (image.IsSame(subs(i))) {
              from += " generated from input face " + std::to_string(f - 1);
            }
          }
          for (const TopoDS_Shape& image : maker->Modified(input(f))) {
            if (image.IsSame(subs(i))) {
              from += " modified from input face " + std::to_string(f - 1);
            }
          }
        }
      }
      std::printf("  fault: %s %d statuses%s at %s%s\n",
                  kind == TopAbs_VERTEX ? "vertex"
                  : kind == TopAbs_EDGE ? "edge"
                  : kind == TopAbs_WIRE ? "wire"
                  : kind == TopAbs_FACE ? "face"
                  : kind == TopAbs_SHELL ? "shell"
                                         : "solid",
                  i, statuses.c_str(), box_of(subs(i)).c_str(), from.c_str());
    }
  }
}

// The cavity's offset (offset_inside in shell_cavity.cpp) of `solid`.
void offset(const char* what, const TopoDS_Shape& solid, double thickness) {
  std::printf("-- %s: %s, volume %.6g\n", what, BRepCheck_Analyzer(solid).IsValid() ? "valid" : "INVALID",
              volume_of(solid));
  FaceMap faces;
  TopExp::MapShapes(solid, TopAbs_FACE, faces);
  describe_faces(solid, faces);
  try {
    OCC_CATCH_SIGNALS
    BRepOffset_MakeOffset maker;
    maker.Initialize(solid, -thickness, 1.0e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection, false, false);
    maker.MakeOffsetShape(Message_ProgressRange());
    if (!maker.IsDone() || maker.Shape().IsNull()) {
      std::printf("  the offset failed: BRepOffset_Error %d\n", static_cast<int>(maker.Error()));
      return;
    }
    int solids = 0;
    for (TopExp_Explorer it(maker.Shape(), TopAbs_SOLID); it.More(); it.Next()) {
      ++solids;
    }
    int shells = 0;
    for (TopExp_Explorer it(maker.Shape(), TopAbs_SHELL); it.More(); it.Next()) {
      ++shells;
    }
    FaceMap made;
    TopExp::MapShapes(maker.Shape(), TopAbs_FACE, made);
    std::printf("  the offset: %d solids, %d shells, %d faces, volume %.6g\n", solids, shells, made.Extent(),
                volume_of(maker.Shape()));
    faults(maker.Shape(), faces, &maker);
  } catch (const Standard_Failure& failure) {
    std::printf("  the offset raised a kernel failure: %s\n", failure.what());
  }
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(probe_shell_cavity_offset) {
  if (argc < 3) {
    std::printf("usage: test_geometry_loft_shell probe_shell_cavity_offset <body.brep> <thickness>\n");
    return 0;
  }
  mitcad::geometry::catch_occt_crashes();
  const double thickness = std::atof(argv[2]);
  TopoDS_Shape read;
  BRep_Builder builder;
  if (!BRepTools::Read(read, argv[1], builder)) {
    std::printf("cannot read %s\n", argv[1]);
    return 0;
  }
  TopoDS_Shape solid;
  for (TopExp_Explorer it(read, TopAbs_SOLID); it.More(); it.Next()) {
    solid = it.Current();
    break;
  }
  if (solid.IsNull()) {
    std::printf("no solid in %s\n", argv[1]);
    return 0;
  }
  offset("the body as dumped", solid, thickness);
  try {
    OCC_CATCH_SIGNALS
    ShapeUpgrade_UnifySameDomain unify(solid, true, true, false);
    unify.Build();
    offset("the body with its faces on one surface unified", unify.Shape(), thickness);
  } catch (const Standard_Failure& failure) {
    std::printf("unify raised a kernel failure: %s\n", failure.what());
  }
  try {
    OCC_CATCH_SIGNALS
    ShapeFix_Shape fix(solid);
    fix.Perform();
    offset("the body fixed by the shape healing", fix.Shape(), thickness);
  } catch (const Standard_Failure& failure) {
    std::printf("healing raised a kernel failure: %s\n", failure.what());
  }
  return 0;
}
