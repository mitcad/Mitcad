// SPDX-License-Identifier: MIT
// A probe of Shell and Offset Face on a reporter's body (mitcad#4498, GitHub
// mitcad/Mitcad#1574): no ctest, run by hand on the body written by
// `mitcad-cli export <design> <body.brep> --bodies F13.b0`. Prints, never
// fails.
//
// test_geometry_loft_shell probe_shell_split_dome_slab <body.brep> [thickness]
//
// The body: a cylinder of radius 21.2 with a hemisphere on it (a revolve
// about z), cut to a slab 20 thick (|y| <= 10), cut off at x = 12.8 and
// split at z = 5, the upper piece. Its dome face holds the sphere's pole
// and a piece of its seam.
//
// Printed: every face of the body (index, surface, area, its edges and
// degenerate edges); the geometry kernel's own thick solid with the faces at
// x = 12.8 and z = 5 removed, `thickness` (default 3) inside with sharp
// joins: done or its error, its faces, solids, validity and volume against
// the exact wall's; under each removed face a grid of points a quarter of
// the wall inside (as the shell's check of closed openings takes them),
// each with whether it lies in the body and in the wall, by the solid
// classifier and by the side of the nearest face, and its distance from the
// faces kept; then Shell itself (MITCAD_SHELL_TRACE shows its steps) and
// Offset Face of the dome alone and with Tangent Chain at -3 to 3 mm
// (MITCAD_IMPORT_TRACE shows the offset's ways).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepExtrema_SupportType.hxx>
#include <BRepGProp.hxx>
#include <BRepLProp_SLProps.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepOffset_Mode.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_JoinType.hxx>
#include <Message_ProgressRange.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"

namespace {

using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

// The integral of sqrt(rho^2 - t^2) from 0 to y (0 <= y <= rho).
double segment(double rho, double y) {
  return 0.5 * (y * std::sqrt(std::max(0.0, rho * rho - y * y)) + rho * rho * std::asin(std::min(1.0, y / rho)));
}

// The area of {|y| <= half, x <= cut, x^2 + y^2 <= rho^2}, cut >= 0.
double section(double rho, double half, double cut) {
  if (!(rho > 0.0)) {
    return 0.0;
  }
  const double c = std::min(half, rho);
  const double left = 2.0 * segment(rho, c);
  if (rho <= cut) {
    return 2.0 * left;
  }
  const double yb = std::sqrt(rho * rho - cut * cut);
  const double right = yb >= c ? 2.0 * cut * c : 2.0 * cut * yb + 2.0 * (segment(rho, c) - segment(rho, yb));
  return left + right;
}

// The volume of the slab of a cylinder of radius rc from z = 5 to 24.8
// with a hemisphere of radius rs on it, |y| <= half, x <= 12.8 (Simpson's
// rule between the radii where the section's shape changes).
double slab_volume(double rc, double rs, double half) {
  constexpr double cut = 12.8;
  std::vector<double> kinks = {0.0, rs};
  for (const double r : {half, cut, std::hypot(half, cut)}) {
    if (r < rs) {
      kinks.push_back(std::sqrt(rs * rs - r * r));
    }
  }
  std::sort(kinks.begin(), kinks.end());
  double dome = 0.0;
  for (std::size_t k = 0; k + 1 < kinks.size(); ++k) {
    const double a = kinks[k];
    const double b = kinks[k + 1];
    if (!(b > a)) {
      continue;
    }
    constexpr int n = 4000;
    const double h = (b - a) / n;
    double sum = 0.0;
    for (int i = 0; i <= n; ++i) {
      const double t = a + i * h;
      const double weight = (i == 0 || i == n) ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
      sum += weight * section(std::sqrt(std::max(0.0, rs * rs - t * t)), half, cut);
    }
    dome += sum * h / 3.0;
  }
  return (24.8 - 5.0) * section(rc, half, cut) + dome;
}

const char* surface_name(GeomAbs_SurfaceType type) {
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
  case GeomAbs_SurfaceOfRevolution:
    return "revolution";
  case GeomAbs_BSplineSurface:
    return "bspline";
  case GeomAbs_OffsetSurface:
    return "offset";
  default:
    return "other";
  }
}

void print_face(const char* what, int i, const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  int edges = 0;
  int degenerate = 0;
  int seams = 0;
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    ++edges;
    if (BRep_Tool::Degenerated(TopoDS::Edge(it.Current()))) {
      ++degenerate;
    }
    if (BRep_Tool::IsClosed(TopoDS::Edge(it.Current()), face)) {
      ++seams;
    }
  }
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  std::printf("%s %d: %s", what, i, surface_name(surface.GetType()));
  if (surface.GetType() == GeomAbs_Plane) {
    const gp_Pln plane = surface.Plane();
    gp_Dir n = plane.Axis().Direction();
    if (face.Orientation() == TopAbs_REVERSED) {
      n.Reverse();
    }
    const double level = gp_Vec(plane.Location().XYZ()).Dot(gp_Vec(plane.Axis().Direction()));
    std::printf(" outward (%.4f %.4f %.4f) level %.6f", n.X(), n.Y(), n.Z(), level);
  } else if (surface.GetType() == GeomAbs_Sphere) {
    const gp_Pnt c = surface.Sphere().Location();
    std::printf(" r %.6f at (%.4f %.4f %.4f)", surface.Sphere().Radius(), c.X(), c.Y(), c.Z());
  } else if (surface.GetType() == GeomAbs_Cylinder) {
    std::printf(" r %.6f", surface.Cylinder().Radius());
  }
  std::printf(", %s, area %.6f, %d edges (%d degenerate, %d seam uses), uv [%.4f %.4f]x[%.4f %.4f]\n",
              face.Orientation() == TopAbs_REVERSED ? "reversed" : "forward", area_of(face), edges, degenerate,
              seams, u0, u1, v0, v1);
}

void describe(const char* what, const TopoDS_Shape& shape) {
  int solids = 0;
  int shells = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  for (TopExp_Explorer it(shape, TopAbs_SHELL); it.More(); it.Next()) {
    ++shells;
  }
  int i = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    print_face("  face", i++, TopoDS::Face(it.Current()));
  }
  const BRepCheck_Analyzer check(shape);
  std::printf("%s: %d solids, %d shells, %d faces, %s, volume %.6f\n", what, solids, shells, i,
              check.IsValid() ? "valid" : "INVALID", volume_of(shape));
}

// Whether the point lies inside the solid by the side of the nearest face:
// the point less its nearest point on a face, against the face's outward
// normal there. -1 where no face is nearest (an edge or a vertex).
int inside_by_nearest(const TopoDS_Shape& solid, const gp_Pnt& point) {
  BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), solid);
  if (!distance.IsDone() || distance.NbSolution() < 1) {
    return -1;
  }
  for (int s = 1; s <= distance.NbSolution(); ++s) {
    if (distance.SupportTypeShape2(s) != BRepExtrema_IsInFace) {
      continue;
    }
    const TopoDS_Face face = TopoDS::Face(distance.SupportOnShape2(s));
    double u = 0.0;
    double v = 0.0;
    distance.ParOnFaceS2(s, u, v);
    const BRepAdaptor_Surface surface(face);
    BRepLProp_SLProps props(surface, u, v, 1, 1.0e-9);
    if (!props.IsNormalDefined()) {
      continue;
    }
    gp_Dir n = props.Normal();
    if (face.Orientation() == TopAbs_REVERSED) {
      n.Reverse();
    }
    const gp_Vec off(distance.PointOnShape2(s), point);
    return off.Dot(gp_Vec(n)) < 0.0 ? 1 : 0;
  }
  return -1;
}

// The points under a removed face as the shell's check of closed openings
// takes them, each printed.
void probe_openings(const TopoDS_Shape& body, const std::vector<int>& removed, const TopoDS_Shape& wall,
                    double thickness, const NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>& faces) {
  TopoDS_Compound kept;
  BRep_Builder builder;
  builder.MakeCompound(kept);
  for (int i = 1; i <= faces.Extent(); ++i) {
    if (std::find(removed.begin(), removed.end(), i - 1) == removed.end()) {
      builder.Add(kept, faces(i));
    }
  }
  const double depth = 0.25 * thickness;
  const double reach = 1.05 * thickness + 1.0e-3;
  BRepClass3d_SolidClassifier in_body(body);
  BRepClass3d_SolidClassifier in_wall(wall);
  constexpr int kSteps = 5;
  for (const int f : removed) {
    const TopoDS_Face face = TopoDS::Face(faces(f + 1));
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const BRepAdaptor_Surface surface(face);
    for (int i = 0; i < kSteps; ++i) {
      for (int j = 0; j < kSteps; ++j) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (i + 0.5) / kSteps, v0 + (v1 - v0) * (j + 0.5) / kSteps);
        BRepClass_FaceClassifier on_face(face, uv, Precision::Confusion());
        if (on_face.State() != TopAbs_IN) {
          continue;
        }
        gp_Pnt point;
        gp_Vec du;
        gp_Vec dv;
        surface.D1(uv.X(), uv.Y(), point, du, dv);
        gp_Vec normal = du.Crossed(dv);
        if (normal.Magnitude() < 1e-12) {
          continue;
        }
        normal.Normalize();
        if (face.Orientation() == TopAbs_REVERSED) {
          normal.Reverse();
        }
        const gp_Pnt probe = point.Translated(normal * -depth);
        in_body.Perform(probe, Precision::Confusion());
        in_wall.Perform(probe, Precision::Confusion());
        BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(probe).Vertex(), kept);
        const double far = distance.IsDone() && distance.NbSolution() > 0 ? distance.Value() : -1.0;
        const bool flagged = in_body.State() == TopAbs_IN && in_wall.State() == TopAbs_IN && far > reach;
        std::printf("  under face %d at (%.4f %.4f %.4f): body %d, wall %d (nearest face says %d), %.4f mm from "
                    "the kept faces%s\n",
                    f, probe.X(), probe.Y(), probe.Z(), in_body.State() == TopAbs_IN ? 1 : 0,
                    in_wall.State() == TopAbs_IN ? 1 : 0, inside_by_nearest(wall, probe), far,
                    flagged ? "  <- taken as a closed opening" : "");
      }
    }
  }
}

void kernel_thick_solid(const TopoDS_Shape& body, const std::vector<int>& removed, double thickness,
                        const NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>& faces) {
  std::printf("-- the kernel's thick solid, %g inside, sharp\n", thickness);
  try {
    OCC_CATCH_SIGNALS
    NCollection_List<TopoDS_Shape> closing;
    for (const int f : removed) {
      closing.Append(faces(f + 1));
    }
    BRepOffsetAPI_MakeThickSolid maker;
    maker.MakeThickSolidByJoin(body, closing, -thickness, 1.0e-7, BRepOffset_Skin, false, false,
                               GeomAbs_Intersection, false, Message_ProgressRange());
    if (!maker.IsDone()) {
      std::printf("not done, error %d\n", static_cast<int>(maker.MakeOffset().Error()));
      return;
    }
    describe("thick solid", maker.Shape());
    const double exact = slab_volume(21.2, 21.2, 10.0) - slab_volume(21.2 - thickness, 21.2 - thickness,
                                                                     10.0 - thickness);
    std::printf("the exact wall's volume %.6f\n", exact);
    probe_openings(body, removed, maker.Shape(), thickness, faces);
  } catch (const Standard_Failure& failure) {
    std::printf("raised: %s\n", failure.what());
  }
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(probe_shell_split_dome_slab) {
  if (argc < 2) {
    std::printf("usage: test_geometry_loft_shell probe_shell_split_dome_slab <body.brep> [thickness]\n");
    return 0;
  }
  const double thickness = argc > 2 ? std::atof(argv[2]) : 3.0;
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
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(solid, TopAbs_FACE, faces);
  std::vector<Shape::NamedFace> named;
  for (int i = 1; i <= faces.Extent(); ++i) {
    named.push_back({faces(i), {"f" + std::to_string(i - 1)}});
  }
  const Shape body(solid, named);
  std::printf("the body: volume %.6f (exact %.6f)\n", volume_of(solid), slab_volume(21.2, 21.2, 10.0));
  std::vector<int> removed;
  int dome = -1;
  for (int i = 0; i < body.face_count(); ++i) {
    const TopoDS_Face face = TopoDS::Face(body.face(i));
    print_face("face", i, face);
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() == GeomAbs_Plane) {
      const gp_Pln plane = surface.Plane();
      const gp_Dir axis = plane.Axis().Direction();
      const double level = gp_Vec(plane.Location().XYZ()).Dot(gp_Vec(axis));
      if ((std::abs(std::abs(axis.X()) - 1.0) < 1e-9 && std::abs(std::abs(level) - 12.8) < 1e-6) ||
          (std::abs(std::abs(axis.Z()) - 1.0) < 1e-9 && std::abs(std::abs(level) - 5.0) < 1e-6)) {
        removed.push_back(i);
      }
    } else if (surface.GetType() == GeomAbs_Sphere) {
      dome = i;
    }
  }
  std::printf("removed faces:");
  for (const int f : removed) {
    std::printf(" %d", f);
  }
  std::printf("; the dome %d\n", dome);
  kernel_thick_solid(solid, removed, thickness, faces);

  std::printf("-- Shell, %g inside, sharp, Tangent Chain on\n", thickness);
  try {
    mitcad::geometry::ShellSpec spec;
    for (const int f : removed) {
      spec.faces.push_back("f" + std::to_string(f));
    }
    spec.inside = thickness;
    const ShapePtr result = mitcad::geometry::shell("F14", body, spec);
    describe("shell", result->occt());
    for (const std::string& note : result->notes()) {
      std::printf("note: %s\n", note.c_str());
    }
  } catch (const std::exception& error) {
    std::printf("shell failed: %s\n", error.what());
  }

  if (dome < 0) {
    return 0;
  }
  for (const bool chain : {true, false}) {
    for (const double distance : {-3.0, -2.0, -1.0, -0.5, 0.5, 1.0, 2.0, 3.0}) {
      std::printf("-- Offset Face of the dome by %g, Tangent Chain %s\n", distance, chain ? "on" : "off");
      const double exact = chain ? slab_volume(21.2 + distance, 21.2 + distance, 10.0)
                                 : slab_volume(21.2, 21.2 + distance, 10.0);
      try {
        const ShapePtr result =
            mitcad::geometry::offset_faces("F14", body, {"f" + std::to_string(dome)}, distance, chain);
        const BRepCheck_Analyzer check(result->occt());
        std::printf("built: %s, %d faces, volume %.6f, exact %.6f\n", check.IsValid() ? "valid" : "INVALID",
                    result->face_count(), volume_of(result->occt()), exact);
      } catch (const std::exception& error) {
        std::printf("offset failed: %s\n", error.what());
      }
    }
  }
  return 0;
}
