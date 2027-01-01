// SPDX-License-Identifier: MIT
#include "mitcad/io/mesh.hpp"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <condition_variable>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <limits>
#include <map>
#include <memory>
#include <mutex>
#include <new>
#include <numeric>
#include <set>
#include <system_error>
#include <thread>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepMesh_Context.hxx>
#include <BRepMesh_Deflection.hxx>
#include <BRepMesh_DiscretAlgoFactory.hxx>
#include <BRepMesh_DiscretFactory.hxx>
#include <BRepMesh_EdgeDiscret.hxx>
#include <BRepMesh_DelabellaMeshAlgoFactory.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepMesh_MeshAlgoFactory.hxx>
#include <BRepMesh_ShapeTool.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_CurveRepresentation.hxx>
#include <BRep_TEdge.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <Bnd_Box2d.hxx>
#include <BndLib_Add3dCurve.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Plane.hxx>
#include <Geom_Surface.hxx>
#include <IMeshData_Curve.hxx>
#include <IMeshData_Edge.hxx>
#include <IMeshData_Face.hxx>
#include <IMeshData_Model.hxx>
#include <IMeshData_PCurve.hxx>
#include <IMeshData_Status.hxx>
#include <IMeshData_Wire.hxx>
#include <IMeshTools_CurveTessellator.hxx>
#include <IMeshTools_MeshAlgo.hxx>
#include <IMeshTools_MeshAlgoFactory.hxx>
#include <IMeshTools_MeshBuilder.hxx>
#include <IMeshTools_ModelAlgo.hxx>
#include <IMeshTools_Parameters.hxx>
#include <Message_ProgressIndicator.hxx>
#include <OSD.hxx>
#include <OSD_Environment.hxx>
#include <TCollection_AsciiString.hxx>
#include <Message_ProgressScope.hxx>
#include <OSD_Parallel.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangle.hxx>
#include <Poly_TriangulationParameters.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <Standard_NumericError.hxx>
#include <Standard_OutOfMemory.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_DataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Circ.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Sphere.hxx>
#include <gp_Torus.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XY.hxx>
#include <gp_XYZ.hxx>

#include "mitcad/io/apex_mesh.hpp"
#include "mitcad/io/body.hpp"
#include "mitcad/io/mesh_hold.hpp"

namespace mitcad::io {

namespace {
constexpr double kPi = 3.14159265358979323846;
constexpr double kDegree = kPi / 180.0;
}

MeshOptions MeshOptions::from(Refinement refinement) {
  switch (refinement) {
  case Refinement::Low:
    return MeshOptions{0.1, 30.0 * kDegree, false, 5000, false, false};
  case Refinement::Medium:
    return MeshOptions{0.03, 15.0 * kDegree, false, 20000, false, false};
  case Refinement::High:
    return MeshOptions{0.01, 8.0 * kDegree, false, 50000, false, false};
  }
  return MeshOptions{};
}

namespace {

// How many triangles BRepMesh gives a curved face, per unit of the
// integral of the square root of the Gaussian curvature over it, at a
// deviation of 1 mm (inversely proportional to the deviation). Its grid
// on a sphere has steps of 0.7 times the arc whose sag is the deviation,
// about 5 R / d triangles on a hemisphere, whose integral is 2 pi R.
constexpr double kTrianglesPerCurvature = 0.8;
// The integral is at most about this many times the diagonal of the face's
// box unless the face is wavy (a whole sphere: 3.6): smaller faces cannot
// need a larger deviation and are not integrated.
constexpr double kCurvaturePerDiagonal = 4.0;

// Gauss-Legendre points and weights on [-1, 1], one half (symmetric).
constexpr double kGaussX[4] = {0.1834346424956498, 0.5255324099163290, 0.7966664774136267,
                               0.9602898564975363};
constexpr double kGaussW[4] = {0.3626837833783620, 0.3137066458778873, 0.2223810344533745,
                               0.1012285362903763};

// The integral of sqrt(|K|) dA over the face's parameter range (8 x 8
// Gauss points; the trimmed part counts too, which overestimates it).
// Zero for the surfaces whose Gaussian curvature is zero.
double curvature_integral(const TopoDS_Face& face) {
  try {
    const BRepAdaptor_Surface surface(face, false);
    switch (surface.GetType()) {
    case GeomAbs_Plane:
    case GeomAbs_Cylinder:
    case GeomAbs_Cone:
    case GeomAbs_SurfaceOfExtrusion:
      return 0.0;
    default:
      break;
    }
    double u1 = 0.0;
    double u2 = 0.0;
    double v1 = 0.0;
    double v2 = 0.0;
    BRepTools::UVBounds(face, u1, u2, v1, v2);
    if (!(u2 > u1) || !(v2 > v1) || Precision::IsInfinite(u2 - u1) || Precision::IsInfinite(v2 - v1)) {
      return 0.0;
    }
    const double mu = 0.5 * (u1 + u2);
    const double hu = 0.5 * (u2 - u1);
    const double mv = 0.5 * (v1 + v2);
    const double hv = 0.5 * (v2 - v1);
    double sum = 0.0;
    for (int i = 0; i < 8; ++i) {
      const double xu = (i < 4 ? -1.0 : 1.0) * kGaussX[i % 4];
      const double wu = kGaussW[i % 4];
      for (int j = 0; j < 8; ++j) {
        const double xv = (j < 4 ? -1.0 : 1.0) * kGaussX[j % 4];
        const double wv = kGaussW[j % 4];
        gp_Pnt p;
        gp_Vec du;
        gp_Vec dv;
        gp_Vec duu;
        gp_Vec dvv;
        gp_Vec duv;
        surface.D2(mu + hu * xu, mv + hv * xv, p, du, dv, duu, dvv, duv);
        const gp_Vec normal = du.Crossed(dv);
        const double area = normal.Magnitude(); // sqrt(EG - F^2)
        if (!(area > 1e-12)) {
          continue; // a pole
        }
        const gp_Vec unit = normal / area;
        const double k = (duu.Dot(unit) * dvv.Dot(unit) - duv.Dot(unit) * duv.Dot(unit)) / (area * area);
        sum += wu * wv * std::sqrt(std::abs(k)) * area;
      }
    }
    return std::isfinite(sum) ? sum * hu * hv : 0.0;
  } catch (const Standard_Failure&) {
    return 0.0;
  }
}

// How many triangles of the face bound make one straight piece of a turn
// round a cylinder or a cone (mitcad#438): the view's 20 000 give the
// deviation of a turn in 500 pieces, 2e-5 of the radius, which a circle
// filling a 4K screen shows as less than a tenth of a pixel (BRepMesh cuts
// an edge at half its deviation: about 700 points a turn). At the view's
// 0.01 mm a cylinder of metres got thousands (2 600 round a radius of
// 6.8 m), and its edges' points are its triangles' corners.
constexpr double kTrianglesPerTurnPiece = 40.0;

// The deviation of a circle of `radius` cut into a turn's pieces for the
// bound: 0 for a radius of 0, infinite for an infinite one (a line).
double turn_deviation(double radius, std::size_t face_triangles) {
  const double pieces = std::max(8.0, static_cast<double>(face_triangles) / kTrianglesPerTurnPiece);
  return std::abs(radius) * (1.0 - std::cos(kPi / pieces));
}

// The radius of a cylinder face, the largest radius of a cone face over its
// parameter range (BRepMesh's cone splitter steps round it at that radius);
// 0 for other faces.
double round_radius(const TopoDS_Face& face) {
  const BRepAdaptor_Surface surface(face, false);
  switch (surface.GetType()) {
  case GeomAbs_Cylinder:
    return surface.Cylinder().Radius();
  case GeomAbs_Cone: {
    double u1 = 0.0;
    double u2 = 0.0;
    double v1 = 0.0;
    double v2 = 0.0;
    BRepTools::UVBounds(face, u1, u2, v1, v2);
    if (Precision::IsInfinite(v1) || Precision::IsInfinite(v2)) {
      return 0.0;
    }
    const gp_Cone cone = surface.Cone();
    const double grows = std::sin(cone.SemiAngle());
    return std::max(std::abs(cone.RefRadius() + v1 * grows), std::abs(cone.RefRadius() + v2 * grows));
  }
  default:
    return 0.0;
  }
}

// The smallest radius of curvature of an edge's curve: its radius for a
// circle, infinite for a line, sampled for other curves; 0 when it cannot
// be told.
double edge_radius(const TopoDS_Edge& edge) {
  try {
    const BRepAdaptor_Curve curve(edge);
    switch (curve.GetType()) {
    case GeomAbs_Line:
      return std::numeric_limits<double>::infinity();
    case GeomAbs_Circle:
      return curve.Circle().Radius();
    case GeomAbs_Ellipse: {
      const gp_Elips ellipse = curve.Ellipse();
      return ellipse.MajorRadius() > 0.0
                 ? ellipse.MinorRadius() * ellipse.MinorRadius() / ellipse.MajorRadius()
                 : 0.0;
    }
    default:
      break;
    }
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    if (Precision::IsInfinite(first) || Precision::IsInfinite(last) || !(last > first)) {
      return 0.0;
    }
    // |C' x C''| / |C'|^3 at 17 points along it.
    double curvature = 0.0;
    for (int i = 0; i <= 16; ++i) {
      gp_Pnt point;
      gp_Vec d1;
      gp_Vec d2;
      curve.D2(first + (last - first) * i / 16.0, point, d1, d2);
      const double speed = d1.Magnitude();
      if (!(speed > 1e-12)) {
        return 0.0;
      }
      curvature = std::max(curvature, d1.Crossed(d2).Magnitude() / (speed * speed * speed));
    }
    return curvature > 0.0 ? 1.0 / curvature : std::numeric_limits<double>::infinity();
  } catch (const Standard_Failure&) {
    return 0.0;
  }
}

// Discretizes a model's edge again at `deviation`, as BRepMesh_EdgeDiscret
// does (its own deviation being the parameters'): the finest polygon a
// triangulation of one of its faces has for it, when one meets the
// deviation, else a new tessellation of its curve.
void rediscretize(const IMeshData::IEdgeHandle& edge, double deviation, const IMeshTools_Parameters& parameters) {
  edge->SetDeflection(deviation);
  edge->UnsetStatus(IMeshData_Outdated);
  edge->Clear(false);
  double finest = std::numeric_limits<double>::max();
  int found = -1;
  for (int i = 0; i < edge->PCurvesNb(); ++i) {
    const TopoDS_Face& face = edge->GetPCurve(i)->GetFace()->GetFace();
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation>& triangulation = BRep_Tool::Triangulation(face, location);
    if (triangulation.IsNull()) {
      continue;
    }
    const occ::handle<Poly_PolygonOnTriangulation>& polygon =
        BRep_Tool::PolygonOnTriangulation(edge->GetEdge(), triangulation, location);
    if (polygon.IsNull()) {
      continue;
    }
    if (polygon->HasParameters() &&
        BRepMesh_Deflection::IsConsistent(polygon->Deflection(), deviation, parameters.AllowQualityDecrease)) {
      if (polygon->Deflection() < finest) {
        finest = polygon->Deflection();
        found = i;
      }
    } else {
      edge->SetStatus(IMeshData_Outdated); // its faces are meshed again
    }
  }
  occ::handle<IMeshTools_CurveTessellator> tessellator;
  if (found >= 0) {
    edge->SetDeflection(finest);
    tessellator = BRepMesh_EdgeDiscret::CreateEdgeTessellationExtractor(
        edge, IMeshData::IFaceHandle(edge->GetPCurve(found)->GetFace()));
  } else {
    const IMeshData::IPCurveHandle& pcurve = edge->GetPCurve(0);
    tessellator = BRepMesh_EdgeDiscret::CreateEdgeTessellator(
        edge, pcurve->GetOrientation(), IMeshData::IFaceHandle(pcurve->GetFace()), parameters);
  }
  BRepMesh_EdgeDiscret::Tessellate3d(edge, tessellator, true);
  BRepMesh_EdgeDiscret::Tessellate2d(edge, true);
}

// The edges of large cylinders and cones at a deviation that keeps a turn
// round them within the bound's pieces (turn_deviation, mitcad#438): their
// faces' triangles are mostly their edges' points (BRepMesh puts no points
// inside a cylinder), so an edge takes the smallest floor of the faces it
// bounds (face_deviation_floor), planes having no say, and no more than its
// own curve's turn deviation; one that bounds no cylinder or cone, or a
// face whose floor is none, keeps BRepMesh's. In parallel when the meshing
// is: each task changes only its own edge's discretization.
void coarsen_round_edges(const occ::handle<IMeshData_Model>& model, const IMeshTools_Parameters& parameters,
                         std::size_t face_triangles) {
  if (face_triangles == 0 || model.IsNull() || parameters.Relative) {
    return;
  }
  OSD_Parallel::For(
      0, model->EdgesNb(),
      [&model, &parameters, face_triangles](int i) {
        const IMeshData::IEdgeHandle& edge = model->GetEdge(i);
        if (edge->IsFree() || edge->GetDegenerated() || edge->IsSet(IMeshData_Failure)) {
          return;
        }
        const double own = edge->GetDeflection();
        try {
          bool round = false;
          double floor = std::numeric_limits<double>::infinity();
          for (int p = 0; p < edge->PCurvesNb() && floor > own; ++p) {
            const IMeshData::IFacePtr& face = edge->GetPCurve(p)->GetFace();
            const GeomAbs_SurfaceType type = face->GetSurface()->GetType();
            if (type == GeomAbs_Plane) {
              continue;
            }
            round = round || type == GeomAbs_Cylinder || type == GeomAbs_Cone;
            floor = std::min(floor, face_deviation_floor(face->GetFace(), parameters.Deflection, face_triangles));
          }
          if (!round || !(floor > own) || !std::isfinite(floor)) {
            return;
          }
          floor = std::min(floor, turn_deviation(edge_radius(edge->GetEdge()), face_triangles));
          if (!(floor > own)) {
            return;
          }
          rediscretize(edge, floor, parameters);
        } catch (const Standard_Failure&) {
          // As BRepMesh discretized it.
          try {
            rediscretize(edge, own, parameters);
          } catch (const Standard_Failure&) {
            edge->SetStatus(IMeshData_Failure);
          }
        }
      },
      !parameters.InParallel || model->EdgesNb() < 8);
}

// Small circles by their size (MeshOptions::small_circle_segments,
// mitcad#879): each edge on a circle (or an arc of one) that its deviation
// cuts more coarsely than its angle gets the angle small_circle_angle gives
// it as its own angular deflection, which BRepMesh's edge tessellator takes
// (half of it, as of the parameters' angle that BRepMesh_Deflection gave
// it), and is discretized again as coarsen_round_edges does: a polygon
// that a face's triangulation has for it at its deviation is taken again,
// as BRepMesh took it, so faces that keep their triangulations keep their
// edges. Before coarsen_round_edges, which discretizes the edges of large
// cylinders again with the angle each edge has. In parallel when the
// meshing is: each task changes only its own edge.
void widen_small_circle_edges(const occ::handle<IMeshData_Model>& model, const IMeshTools_Parameters& parameters,
                              int segments) {
  if (segments <= 0 || model.IsNull() || parameters.Relative) {
    return;
  }
  OSD_Parallel::For(
      0, model->EdgesNb(),
      [&model, &parameters, segments](int i) {
        const IMeshData::IEdgeHandle& edge = model->GetEdge(i);
        if (edge->IsFree() || edge->GetDegenerated() || edge->IsSet(IMeshData_Failure) || edge->PCurvesNb() == 0) {
          return;
        }
        const double own = edge->GetDeflection();
        const double angle = edge->GetAngularDeflection();
        try {
          const BRepAdaptor_Curve curve(edge->GetEdge());
          if (curve.GetType() != GeomAbs_Circle) {
            return;
          }
          const double wider = small_circle_angle(curve.Circle().Radius(), own, angle, segments);
          if (!(wider > angle)) {
            return;
          }
          edge->SetAngularDeflection(wider);
          rediscretize(edge, own, parameters);
        } catch (const Standard_Failure&) {
          // As BRepMesh discretized it.
          try {
            edge->SetAngularDeflection(angle);
            rediscretize(edge, own, parameters);
          } catch (const Standard_Failure&) {
            edge->SetStatus(IMeshData_Failure);
          }
        }
      },
      !parameters.InParallel || model->EdgesNb() < 8);
}

// A face whose wires' points alone are more than this share of the face
// bound (bound_long_boundaries, mitcad#4726): a triangulation has at least
// about as many triangles as its boundary has points, so the bound's hold
// (HeldFaceAlgo), which leaves the edges as they are, cannot bring it
// within the bound.
constexpr double kBoundaryShare = 0.5;

// The faces whose boundary alone is over the face bound get their curved
// edges cut by their size, as small circles are (widen_small_circle_edges,
// mitcad#879, the same rule with `segments` pieces a turn at the least),
// and are returned with the largest smallest radius of curvature of those
// edges (BoundaryFaceAlgo then cuts their insides alike). A thread of a
// screw 800 mm long (GitHub mitcad/Mitcad#1629) is five helical B-spline
// faces of about 150 turns each: the view's angle cuts each helix edge into
// 60 pieces a turn, some 9 000 points an edge and 18 000 a face, near the
// bound's 20 000 triangles by the boundary alone. The hold, which keeps the
// edges, then triangulates such a face up to four times without bringing it
// within, each time classifying the points of its inside against its whole
// boundary (BRepMesh's classifier walks every boundary segment for each
// point); the thread stayed unshaded, given up after the view's time for a
// face. By its deviation (0.5 mm for the screw) such an edge takes 12 to 14
// pieces a turn, still within the deviation.
// Only faces that are not planes (they are not held), only edges that are
// neither lines nor circles (circles are cut by widen_small_circle_edges
// already); the other faces' edges, and those of every face of an ordinary
// body, are left as they are. A face's edge shared with another face is cut
// so for both. In parallel when the meshing is: each task changes only its
// own edge.
void bound_long_boundaries(const occ::handle<IMeshData_Model>& model, const IMeshTools_Parameters& parameters,
                           std::size_t face_triangles, int segments,
                           std::unordered_map<const IMeshData_Face*, double>& bounded) {
  bounded.clear();
  if (face_triangles == 0 || segments <= 0 || model.IsNull() || parameters.Relative) {
    return;
  }
  const double most = kBoundaryShare * static_cast<double>(face_triangles);
  std::vector<char> over(static_cast<std::size_t>(model->FacesNb()), 0);
  OSD_Parallel::For(
      0, model->FacesNb(),
      [&model, &over, most](int i) {
        const IMeshData::IFaceHandle& face = model->GetFace(i);
        if (face->IsSet(IMeshData_Failure) || face->GetSurface()->GetType() == GeomAbs_Plane) {
          return;
        }
        double points = 0.0;
        for (int w = 0; w < face->WiresNb(); ++w) {
          const IMeshData::IWireHandle& wire = face->GetWire(w);
          for (int e = 0; e < wire->EdgesNb(); ++e) {
            points += static_cast<double>(std::max(0, wire->GetEdge(e)->GetCurve()->ParametersNb() - 1));
          }
        }
        if (points > most) {
          over[static_cast<std::size_t>(i)] = 1;
        }
      },
      !parameters.InParallel || model->FacesNb() < 8);
  std::unordered_set<const IMeshData_Face*> faces;
  for (int i = 0; i < model->FacesNb(); ++i) {
    if (over[static_cast<std::size_t>(i)] != 0) {
      faces.insert(model->GetFace(i).get());
    }
  }
  if (faces.empty()) {
    return;
  }
  std::vector<double> radii(static_cast<std::size_t>(model->EdgesNb()), 0.0);
  std::atomic<int> widened{0};
  OSD_Parallel::For(
      0, model->EdgesNb(),
      [&model, &parameters, &faces, &radii, &widened, segments](int i) {
        const IMeshData::IEdgeHandle& edge = model->GetEdge(i);
        if (edge->IsFree() || edge->GetDegenerated() || edge->IsSet(IMeshData_Failure) || edge->PCurvesNb() == 0) {
          return;
        }
        bool bounds = false;
        for (int p = 0; p < edge->PCurvesNb() && !bounds; ++p) {
          bounds = faces.count(edge->GetPCurve(p)->GetFace()) != 0;
        }
        if (!bounds) {
          return;
        }
        const double own = edge->GetDeflection();
        const double angle = edge->GetAngularDeflection();
        try {
          const BRepAdaptor_Curve curve(edge->GetEdge());
          if (curve.GetType() == GeomAbs_Line || curve.GetType() == GeomAbs_Circle) {
            return;
          }
          const double radius = edge_radius(edge->GetEdge());
          if (!(radius > 0.0) || !std::isfinite(radius)) {
            return;
          }
          radii[static_cast<std::size_t>(i)] = radius;
          const double wider = small_circle_angle(radius, own, angle, segments);
          if (!(wider > angle)) {
            return;
          }
          edge->SetAngularDeflection(wider);
          rediscretize(edge, own, parameters);
          ++widened;
        } catch (const Standard_Failure&) {
          // As BRepMesh discretized it.
          try {
            edge->SetAngularDeflection(angle);
            rediscretize(edge, own, parameters);
          } catch (const Standard_Failure&) {
            edge->SetStatus(IMeshData_Failure);
          }
        }
      },
      !parameters.InParallel || model->EdgesNb() < 8);
  std::unordered_map<const IMeshData_Edge*, double> radius_of;
  for (int i = 0; i < model->EdgesNb(); ++i) {
    if (radii[static_cast<std::size_t>(i)] > 0.0) {
      radius_of.emplace(model->GetEdge(i).get(), radii[static_cast<std::size_t>(i)]);
    }
  }
  for (const IMeshData_Face* face : faces) {
    double largest = 0.0;
    for (int w = 0; w < face->WiresNb(); ++w) {
      const IMeshData::IWireHandle& wire = face->GetWire(w);
      for (int e = 0; e < wire->EdgesNb(); ++e) {
        const auto found = radius_of.find(wire->GetEdge(e));
        if (found != radius_of.end()) {
          largest = std::max(largest, found->second);
        }
      }
    }
    if (largest > 0.0) {
      bounded.emplace(face, largest);
    }
  }
  if (mesh_tracing()) {
    std::fprintf(stderr, "mesh-trace: %zu faces' boundaries over %.0f points, %d of their edges cut by their size\n",
                 faces.size(), most, widened.load());
  }
}

// A segment of a wire's polygon in a face's parameter plane, and its edge.
struct WireSegment {
  IMeshData::IEdgePtr edge;
  gp_XY a;
  gp_XY b;
};

// Whether two segments cross each other at a point inside both (not where
// one ends: wires meet at their vertices).
bool segments_cross(const WireSegment& s, const WireSegment& t) {
  const auto side = [](const gp_XY& from, const gp_XY& to, const gp_XY& p) { return (to - from) ^ (p - from); };
  const double d1 = side(t.a, t.b, s.a);
  const double d2 = side(t.a, t.b, s.b);
  const double d3 = side(s.a, s.b, t.a);
  const double d4 = side(s.a, s.b, t.b);
  return ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0));
}

using EdgePairs = std::vector<std::pair<IMeshData::IEdgePtr, IMeshData::IEdgePtr>>;

// Adds the pair of `s`'s and `t`'s edges to `pairs` unless it is there.
void add_edge_pair(EdgePairs& pairs, const WireSegment& s, const WireSegment& t) {
  const auto known = [&s, &t](const std::pair<IMeshData::IEdgePtr, IMeshData::IEdgePtr>& pair) {
    return (pair.first == s.edge && pair.second == t.edge) || (pair.first == t.edge && pair.second == s.edge);
  };
  if (std::none_of(pairs.begin(), pairs.end(), known)) {
    pairs.emplace_back(s.edge, t.edge);
  }
}

// The pairs of different edges of one wire whose polygons cross
// (mitcad#2954), added to `pairs`: the segments swept along u (sorted by
// their smallest u, each compared with the segments that start before it
// ends there and overlap it in v), so that a wire of many points costs
// about as much as sorting them.
void add_crossing_edges_of_wire(const std::vector<WireSegment>& segments, EdgePairs& pairs) {
  std::vector<std::size_t> order(segments.size());
  std::iota(order.begin(), order.end(), std::size_t{0});
  const auto low_u = [&segments](std::size_t i) { return std::min(segments[i].a.X(), segments[i].b.X()); };
  std::sort(order.begin(), order.end(), [&low_u](std::size_t i, std::size_t j) { return low_u(i) < low_u(j); });
  for (std::size_t k = 0; k < order.size(); ++k) {
    const WireSegment& s = segments[order[k]];
    const double high_u = std::max(s.a.X(), s.b.X());
    const double low_v = std::min(s.a.Y(), s.b.Y());
    const double high_v = std::max(s.a.Y(), s.b.Y());
    for (std::size_t j = k + 1; j < order.size() && !(low_u(order[j]) > high_u); ++j) {
      const WireSegment& t = segments[order[j]];
      if (t.edge == s.edge || std::max(t.a.Y(), t.b.Y()) < low_v || std::min(t.a.Y(), t.b.Y()) > high_v) {
        continue;
      }
      if (segments_cross(s, t)) {
        add_edge_pair(pairs, s, t);
      }
    }
  }
}

// The pairs of edges of a face whose polygons cross in the face's parameter
// plane, each pair once: edges of different wires, and different edges of
// one wire (mitcad#2954: two edges of a plane's outer wire that pass closer
// than their chords sag, crossing at less than the 5 degrees BRepMesh's
// check of a wire's own crossings passes over; the plane was left without a
// triangulation at High). Edges that touch (neighbours in a wire) are told
// apart by their distance in separate_close_wires.
EdgePairs crossing_wire_edges(const IMeshData::IFaceHandle& face) {
  EdgePairs pairs;
  const int wires = face->WiresNb();
  if (wires < 1) {
    return pairs;
  }
  std::vector<std::vector<WireSegment>> segments(static_cast<std::size_t>(wires));
  std::vector<Bnd_Box2d> boxes(static_cast<std::size_t>(wires));
  for (int w = 0; w < wires; ++w) {
    const IMeshData::IWireHandle& wire = face->GetWire(w);
    for (int e = 0; e < wire->EdgesNb(); ++e) {
      const IMeshData::IEdgePtr& edge = wire->GetEdge(e);
      const IMeshData::IPCurveHandle& pcurve = edge->GetPCurve(face.get(), wire->GetEdgeOrientation(e));
      for (int p = 1; p < pcurve->ParametersNb(); ++p) {
        const gp_XY a = pcurve->GetPoint(p - 1).XY();
        const gp_XY b = pcurve->GetPoint(p).XY();
        segments[static_cast<std::size_t>(w)].push_back({edge, a, b});
        boxes[static_cast<std::size_t>(w)].Add(gp_Pnt2d(a));
        boxes[static_cast<std::size_t>(w)].Add(gp_Pnt2d(b));
      }
    }
  }
  for (const std::vector<WireSegment>& wire : segments) {
    add_crossing_edges_of_wire(wire, pairs);
  }
  const auto box_of = [](const WireSegment& s) {
    Bnd_Box2d box;
    box.Add(gp_Pnt2d(s.a));
    box.Add(gp_Pnt2d(s.b));
    return box;
  };
  for (std::size_t w1 = 0; w1 < segments.size(); ++w1) {
    for (std::size_t w2 = w1 + 1; w2 < segments.size(); ++w2) {
      if (boxes[w1].IsVoid() || boxes[w2].IsVoid() || boxes[w1].IsOut(boxes[w2])) {
        continue;
      }
      // The segments of each wire within the other's box.
      std::vector<const WireSegment*> near1;
      std::vector<const WireSegment*> near2;
      for (const WireSegment& s : segments[w1]) {
        if (!boxes[w2].IsOut(box_of(s))) {
          near1.push_back(&s);
        }
      }
      for (const WireSegment& s : segments[w2]) {
        if (!boxes[w1].IsOut(box_of(s))) {
          near2.push_back(&s);
        }
      }
      for (const WireSegment* s : near1) {
        for (const WireSegment* t : near2) {
          if (segments_cross(*s, *t)) {
            add_edge_pair(pairs, *s, *t);
          }
        }
      }
    }
  }
  return pairs;
}

// Whether the distance to an edge's curve can be measured: not to a
// degenerate edge, one without a curve in space, an endless one or one no
// longer than the confusion.
bool measurable(const TopoDS_Edge& edge) {
  if (BRep_Tool::Degenerated(edge)) {
    return false;
  }
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  if (curve.IsNull() || Precision::IsInfinite(first) || Precision::IsInfinite(last) || !(last > first)) {
    return false;
  }
  return GCPnts_AbscissaPoint::Length(GeomAdaptor_Curve(curve, first, last)) > Precision::Confusion();
}

// The most pairs of smooth pieces of two curves that OCCT's search takes
// whole: its own bound for changing from C2 to C1 pieces. It has none for
// the C1 ones, and searches each pair of them.
constexpr double kWholeCurvePairs = 100.0;

// Whether two edges' curves have more pairs of pieces than that.
bool many_curve_pieces(const TopoDS_Edge& first, const TopoDS_Edge& second) {
  const BRepAdaptor_Curve a(first);
  const BRepAdaptor_Curve b(second);
  const auto pairs = [&a, &b](GeomAbs_Shape continuity) {
    return static_cast<double>(a.NbIntervals(continuity)) * static_cast<double>(b.NbIntervals(continuity));
  };
  return pairs(GeomAbs_C2) > kWholeCurvePairs && pairs(GeomAbs_C1) > kWholeCurvePairs;
}

// A C1 piece of an edge's curve: an edge of its own (its start's vertex
// where it is too short for one), its box, and the box's range along the
// axis the pieces are swept.
struct CurvePiece {
  TopoDS_Shape shape;
  gp_Pnt start;
  Bnd_Box box;
  double low = 0.0;
  double high = 0.0;
};

std::vector<CurvePiece> curve_pieces(const TopoDS_Edge& edge) {
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  const GeomAdaptor_Curve adaptor(curve, first, last);
  NCollection_Array1<double> ends(1, adaptor.NbIntervals(GeomAbs_C1) + 1);
  adaptor.Intervals(ends, GeomAbs_C1);
  std::vector<CurvePiece> pieces;
  pieces.reserve(static_cast<std::size_t>(ends.Length()));
  for (int i = ends.Lower(); i < ends.Upper(); ++i) {
    CurvePiece piece;
    piece.start = adaptor.Value(ends(i));
    BRepBuilderAPI_MakeEdge made(curve, ends(i), ends(i + 1));
    if (made.IsDone()) {
      piece.shape = made.Edge();
    } else {
      piece.shape = BRepBuilderAPI_MakeVertex(piece.start).Vertex();
    }
    BndLib_Add3dCurve::Add(adaptor, ends(i), ends(i + 1), 0.0, piece.box);
    piece.box.Add(piece.start);
    pieces.push_back(std::move(piece));
  }
  return pieces;
}

// The distance of two edges' curves as the least one of their C1 pieces'
// (mitcad#6833): swept along the axis the curves are longest in, each piece
// of one is measured against those of the other whose boxes are nearer than
// the least distance so far. Ends at the first distance within `touching`;
// 0 when a pair of pieces cannot be measured.
double distance_by_pieces(const TopoDS_Edge& first, const TopoDS_Edge& second, double touching) {
  std::vector<CurvePiece> a = curve_pieces(first);
  std::vector<CurvePiece> b = curve_pieces(second);
  if (a.empty() || b.empty()) {
    return 0.0;
  }
  Bnd_Box all;
  for (const std::vector<CurvePiece>* pieces : {&a, &b}) {
    for (const CurvePiece& piece : *pieces) {
      all.Add(piece.box);
    }
  }
  const gp_XYZ size = all.CornerMax().XYZ() - all.CornerMin().XYZ();
  int axis = 1;
  for (int i = 2; i <= 3; ++i) {
    if (size.Coord(i) > size.Coord(axis)) {
      axis = i;
    }
  }
  double longest = 0.0; // of b's pieces, along the axis
  for (std::vector<CurvePiece>* pieces : {&a, &b}) {
    for (CurvePiece& piece : *pieces) {
      piece.low = piece.box.CornerMin().Coord(axis);
      piece.high = piece.box.CornerMax().Coord(axis);
      if (pieces == &b) {
        longest = std::max(longest, piece.high - piece.low);
      }
    }
  }
  std::sort(b.begin(), b.end(), [](const CurvePiece& s, const CurvePiece& t) { return s.low < t.low; });
  // No more than from one curve's start to the nearest start of a piece of
  // the other.
  double least = std::numeric_limits<double>::infinity();
  for (const CurvePiece& piece : b) {
    least = std::min(least, a.front().start.Distance(piece.start));
  }
  for (const CurvePiece& piece : a) {
    auto other = std::lower_bound(b.begin(), b.end(), piece.low - least - longest,
                                  [](const CurvePiece& s, double low) { return s.low < low; });
    for (; other != b.end() && other->low <= piece.high + least; ++other) {
      if (least <= touching) {
        return least;
      }
      if (piece.box.Distance(other->box) >= least) {
        continue;
      }
      const BRepExtrema_DistShapeShape extrema(piece.shape, other->shape);
      if (!extrema.IsDone() || extrema.NbSolution() == 0) {
        return 0.0;
      }
      least = std::min(least, extrema.Value());
    }
  }
  return least;
}

// How many times separate_close_wires cuts the edges of wires that still
// cross more finely, at most.
constexpr int kSeparationRounds = 4;

// The edges of a face's wires that lie closer together than their
// polygons' deviation (mitcad#1568): BRepMesh's healer looks for crossing
// polygons (BRepMesh_FaceChecker) and cuts their edges more finely, but it
// passes over segments that cross at less than 5 degrees, as two curves
// that touch would. Two wires that do not touch, a hole's edge 0.18 µm
// inside a plane's outer edge (a ring left between a cut circle and a
// circle joined to it), then cross each other wherever the chords of the
// outer one sag inside the inner one, and the face cannot be triangulated:
// BRepMesh leaves it without triangles, or with the outer wire's polygon
// filled and the hole's points unused. The same holds for two edges of one
// wire that pass that close without touching (mitcad#2954: a plane's outer
// wire, left without triangles at High). Here each pair of edges of
// different wires of a face, or different edges of one wire
// (crossing_wire_edges), whose polygons cross, the curves themselves
// apart (more than twice their tolerances in the model's space), is
// discretized again at a quarter of their distance (no finer than
// Precision::Confusion), so that neither polygon sags as far as the other
// curve; pairs that still cross (a curved face's parameters) are cut a
// third as finely again, at most kSeparationRounds times. Curves that touch
// are left as BRepMesh has them. After BRepMesh's healer, before the faces'
// deviations are set: the faces at an edge discretized again take its new
// polygon as their boundary (one with a triangulation from before too: it
// is triangulated again, outdate_torn_faces, mitcad#3490). A pair that
// cannot be measured (edges_apart) is left as one that touches.
void separate_close_wires(const occ::handle<IMeshData_Model>& model, const IMeshTools_Parameters& parameters) {
  if (model.IsNull()) {
    return;
  }
  std::vector<int> faces;
  for (int i = 0; i < model->FacesNb(); ++i) {
    const IMeshData::IFaceHandle& face = model->GetFace(i);
    if (face->WiresNb() > 0 && !face->IsSet(IMeshData_Failure)) {
      faces.push_back(i);
    }
  }
  // The distances of the pairs of edges found, by their pair.
  std::map<std::pair<const IMeshData_Edge*, const IMeshData_Edge*>, double> apart;
  for (int pass = 0; pass < kSeparationRounds && !faces.empty(); ++pass) {
    std::vector<std::vector<std::pair<IMeshData::IEdgePtr, IMeshData::IEdgePtr>>> found(faces.size());
    OSD_Parallel::For(
        0, static_cast<int>(faces.size()),
        [&model, &faces, &found](int i) {
          try {
            found[static_cast<std::size_t>(i)] = crossing_wire_edges(model->GetFace(faces[static_cast<std::size_t>(i)]));
          } catch (const Standard_Failure&) {
            // As BRepMesh has the face.
          }
        },
        !parameters.InParallel || faces.size() < 8);
    // The finest deviation each edge is to have.
    std::map<const IMeshData_Edge*, std::pair<IMeshData::IEdgePtr, double>> finer;
    std::vector<int> again;
    for (std::size_t i = 0; i < faces.size(); ++i) {
      bool changed = false;
      for (const auto& [first, second] : found[i]) {
        const IMeshData_Edge* a = first;
        const IMeshData_Edge* b = second;
        const auto key = a < b ? std::make_pair(a, b) : std::make_pair(b, a);
        auto known = apart.find(key);
        if (known == apart.end()) {
          known = apart.emplace(key, edges_apart(first->GetEdge(), second->GetEdge())).first;
        }
        if (!(known->second > 0.0)) {
          continue; // the curves touch
        }
        for (const IMeshData::IEdgePtr& edge : {first, second}) {
          const double now = edge->GetDeflection();
          const double wanted =
              std::max(pass == 0 ? std::min(now, 0.25 * known->second) : now / 3.0, Precision::Confusion());
          if (!(wanted < now)) {
            continue;
          }
          auto at = finer.find(edge);
          if (at == finer.end()) {
            finer.emplace(edge, std::make_pair(edge, wanted));
          } else {
            at->second.second = std::min(at->second.second, wanted);
          }
          changed = true;
        }
      }
      if (changed) {
        again.push_back(faces[i]);
      }
    }
    for (const auto& entry : finer) {
      const IMeshData::IEdgeHandle edge = entry.second.first;
      const double own = edge->GetDeflection();
      try {
        rediscretize(edge, entry.second.second, parameters);
      } catch (const Standard_Failure&) {
        try {
          rediscretize(edge, own, parameters);
        } catch (const Standard_Failure&) {
          edge->SetStatus(IMeshData_Failure);
        }
      }
    }
    faces = std::move(again);
  }
}

// The largest radius round a cone, torus or sphere face (a torus's major
// and minor radii together, a cone's at the end of its range farther from
// its apex); 0 for other faces and when it cannot be told. What small
// circles by their size widen such a face's angles by (SmallRoundFaceAlgo).
double small_round_radius(const TopoDS_Face& face) {
  try {
    const BRepAdaptor_Surface surface(face, false);
    switch (surface.GetType()) {
    case GeomAbs_Cone:
      return round_radius(face);
    case GeomAbs_Torus: {
      const gp_Torus torus = surface.Torus();
      return std::abs(torus.MajorRadius()) + std::abs(torus.MinorRadius());
    }
    case GeomAbs_Sphere:
      return surface.Sphere().Radius();
    default:
      return 0.0;
    }
  } catch (const Standard_Failure&) {
    return 0.0;
  }
}

using Clock = std::chrono::steady_clock;

double milliseconds_since(Clock::time_point start) {
  return std::chrono::duration<double, std::milli>(Clock::now() - start).count();
}

} // namespace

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

namespace {

// What one meshing shares with the threads that triangulate its faces and
// the algorithms they run (mitcad#846). Each of them holds it, so that a
// meshing abandoned after a stop (a face that does not end, StoppableFace
// Discret) leaves them nothing that is freed under them. `mutex` orders
// the faces' results against the abandon: once `abandoned` is set, nothing
// is written into the shapes' own faces or into `times` any more.
struct MeshShared {
  std::mutex mutex;
  bool abandoned = false;
  std::size_t busy = 0;      // faces being triangulated (PrivateFaceAlgo)
  std::size_t left = 0;      // of them, abandoned
  // MeshOptions::face_seconds, and whether the abandon gave up faces for
  // their time (MeshReport::overdue) rather than after a stop.
  double face_seconds = 0.0;
  // MeshOptions::abandon_seconds.
  double abandon_seconds = kMeshAbandonSeconds;
  bool overdue = false;
  // The faces given up for their time, by their index in the mesher's
  // model (mitcad#3066): their threads may still write their status flags,
  // so the meshing reads them as failed instead (BoundedMesh).
  std::vector<int> given_up;
  bool timed = false;        // each face's time into `times`
  std::vector<MeshReport::FaceTime> times;
  std::atomic<std::size_t> redone{0}; // CheckedPlaneAlgo
  // The faces triangulated by the other base algorithm after their own
  // failed (OtherBaseAlgo, mitcad#8122), under `mutex`.
  std::set<const IMeshData_Face*> other_base;
  struct Coarser {
    double deviation = 0.0;
    double angle = 0.0;
    double min_size = 0.0;
  };
  // The faces triangulated more coarsely than asked after both base
  // algorithms failed (CoarserFaceAlgo, mitcad#8122), under `mutex`, with what
  // they were made at (BoundedContext::recordCoarser).
  std::map<const IMeshData_Face*, Coarser> coarser;
  // Whether the meshing was stopped, or gave up the faces still under way.
  bool ended(const Message_ProgressRange& range) {
    if (range.UserBreak() || stop.load()) {
      return true;
    }
    const std::lock_guard<std::mutex> lock(mutex);
    return abandoned;
  }
  std::atomic<bool> stop{false};      // the meshing's range was stopped
  // An allocation failed in a face's triangulation (FaceWork, mitcad#936):
  // the meshing throws "out of memory" once it ends (BoundedMesh).
  std::atomic<bool> out_of_memory{false};
  // The faces whose boundary alone was over the face bound, with the
  // largest radius of curvature of their curved edges
  // (bound_long_boundaries, mitcad#4726): written before the faces are
  // triangulated, only read by their threads (BoundaryFaceAlgo).
  std::unordered_map<const IMeshData_Face*, double> long_boundaries;
};
using MeshSharedPtr = std::shared_ptr<MeshShared>;

// BRepMesh's algorithm for a face, timed (MeshReport::slowest).
class TimedAlgo : public IMeshTools_MeshAlgo {
public:
  TimedAlgo(occ::handle<IMeshTools_MeshAlgo> inner, MeshSharedPtr shared)
      : m_inner(std::move(inner)), m_shared(std::move(shared)) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    const Clock::time_point start = Clock::now();
    try {
      m_inner->Perform(face, parameters, range);
    } catch (...) {
      record(face, start); // BRepMesh marks the face failed
      throw;
    }
    record(face, start);
  }

private:
  void record(const IMeshData::IFaceHandle& face, Clock::time_point start) {
    MeshReport::FaceTime time;
    time.milliseconds = milliseconds_since(start);
    time.face = face->GetFace();
    time.surface = surface_name(face->GetSurface()->GetType());
    time.wires = face->WiresNb();
    for (int w = 0; w < face->WiresNb(); ++w) {
      const IMeshData::IWireHandle& wire = face->GetWire(w);
      for (int e = 0; e < wire->EdgesNb(); ++e) {
        time.points += std::max(0, wire->GetEdge(e)->GetCurve()->ParametersNb() - 1);
      }
    }
    const std::lock_guard<std::mutex> lock(m_shared->mutex);
    if (!m_shared->abandoned) {
      m_shared->times.push_back(std::move(time));
    }
  }

  occ::handle<IMeshTools_MeshAlgo> m_inner;
  MeshSharedPtr m_shared;
};

// A face's algorithm run on a private copy of the face (mitcad#846): the
// same surface, location, orientation, tolerance and triangulation, no
// sub-shapes (BRepMesh takes the boundary from its own model). What the
// algorithm leaves in the copy is moved into the face itself when it ends,
// unless the meshing was abandoned meanwhile: a face that ends after that
// writes into nothing anyone else reads.
class PrivateFaceAlgo : public IMeshTools_MeshAlgo {
public:
  PrivateFaceAlgo(occ::handle<IMeshTools_MeshAlgo> inner, MeshSharedPtr shared)
      : m_inner(std::move(inner)), m_shared(std::move(shared)) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    const TopoDS_Face original = face->GetFace();
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> before = BRep_Tool::Triangulation(original, location);
    const TopoDS_Face own = TopoDS::Face(original.EmptyCopied());
    BRep_Builder().UpdateFace(own, before);
    {
      const std::lock_guard<std::mutex> lock(m_shared->mutex);
      ++m_shared->busy;
    }
    face->SetShape(own);
    try {
      m_inner->Perform(face, parameters, range);
    } catch (...) {
      finish(face, original, own, before);
      throw;
    }
    finish(face, original, own, before);
  }

private:
  void finish(const IMeshData::IFaceHandle& face, const TopoDS_Face& original, const TopoDS_Face& own,
              const occ::handle<Poly_Triangulation>& before) {
    const std::lock_guard<std::mutex> lock(m_shared->mutex);
    --m_shared->busy;
    if (m_shared->abandoned) {
      return;
    }
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> made = BRep_Tool::Triangulation(own, location);
    if (made != before) {
      BRep_Builder().UpdateFace(original, made);
    }
    face->SetShape(original);
  }

  occ::handle<IMeshTools_MeshAlgo> m_inner;
  MeshSharedPtr m_shared;
};

// The area check of MeshOptions::check_planes (plane_area_fits).
constexpr double kPlaneAreaRelative = 1e-3;
constexpr double kPlaneAreaAbsolute = 1e-3; // mm²

// The area of polygons in a plane's parameters, wire by wire: each wire's
// by the shoelace formula over its edges' polylines (relative to the
// wire's first point, so that a plane far from its origin keeps its
// digits), the outer wire taken as the largest and the others as its
// holes. Orientations are not trusted: each wire's area counts as it is.
class LoopAreas {
public:
  void start_wire() {
    finish_wire();
    m_started = false;
    m_twice = 0.0;
  }

  // One directed segment of the wire.
  void add(const gp_XY& from, const gp_XY& to) {
    if (!m_started) {
      m_origin = from;
      m_started = true;
    }
    const gp_XY a = from - m_origin;
    const gp_XY b = to - m_origin;
    m_twice += a.X() * b.Y() - b.X() * a.Y();
    m_open = true;
  }

  double area() {
    finish_wire();
    double largest = 0.0;
    double sum = 0.0;
    for (const double wire : m_wires) {
      largest = std::max(largest, wire);
      sum += wire;
    }
    return std::max(0.0, largest - (sum - largest));
  }

private:
  void finish_wire() {
    if (m_open) {
      m_wires.push_back(0.5 * std::abs(m_twice));
      m_open = false;
    }
  }

  std::vector<double> m_wires;
  gp_XY m_origin;
  double m_twice = 0.0;
  bool m_started = false;
  bool m_open = false;
};

// The area (mm²) a plane's boundary discretization encloses, from the
// mesher's model of it: each wire's edges' points in the plane's
// parameters (lengths on a plane), each edge in the direction the mesher
// links it (its parameter curve's orientation, reversed or not), the
// wires the mesher leaves out (self-intersecting) left out here too.
double boundary_area(const IMeshData::IFaceHandle& face) {
  const IMeshData::IFacePtr self = face.get();
  LoopAreas loops;
  for (int w = 0; w < face->WiresNb(); ++w) {
    const IMeshData::IWireHandle& wire = face->GetWire(w);
    if (wire->IsSet(IMeshData_SelfIntersectingWire)) {
      continue;
    }
    loops.start_wire();
    for (int e = 0; e < wire->EdgesNb(); ++e) {
      const IMeshData::IEdgePtr& edge = wire->GetEdge(e);
      const IMeshData::IPCurveHandle& pcurve = edge->GetPCurve(self, wire->GetEdgeOrientation(e));
      const TopAbs_Orientation orientation = pcurve->GetOrientation();
      if (orientation != TopAbs_FORWARD && orientation != TopAbs_REVERSED) {
        continue; // an edge inside the face, not a boundary
      }
      const bool reversed = orientation == TopAbs_REVERSED;
      for (int i = 0; i + 1 < pcurve->ParametersNb(); ++i) {
        const gp_XY p = pcurve->GetPoint(i).XY();
        const gp_XY q = pcurve->GetPoint(i + 1).XY();
        if (reversed) {
          loops.add(q, p);
        } else {
          loops.add(p, q);
        }
      }
    }
  }
  return loops.area();
}

// The area (mm²) a triangulation covers, each triangle's counted however it
// turns (a fold adds to it): in its parameter nodes when it has them (a
// plane's are lengths), else in its nodes.
double covered_area(const Poly_Triangulation& triangulation) {
  double twice = 0.0;
  const bool uv = triangulation.HasUVNodes();
  for (int t = 1; t <= triangulation.NbTriangles(); ++t) {
    int a = 0;
    int b = 0;
    int c = 0;
    triangulation.Triangle(t).Get(a, b, c);
    if (uv) {
      const gp_XY pa = triangulation.UVNode(a).XY();
      const gp_XY ab = triangulation.UVNode(b).XY() - pa;
      const gp_XY ac = triangulation.UVNode(c).XY() - pa;
      twice += std::abs(ab.X() * ac.Y() - ab.Y() * ac.X());
    } else {
      const gp_Pnt pa = triangulation.Node(a);
      twice += gp_Vec(pa, triangulation.Node(b)).Crossed(gp_Vec(pa, triangulation.Node(c))).Magnitude();
    }
  }
  return 0.5 * twice;
}

// A plane's triangulation made by `first` (Delabella's), checked
// (MeshOptions::check_planes, mitcad#644): when it leaves the face without
// a new triangulation or marks it failed, or the triangulation's area does
// not fit the area its boundary encloses (plane_area_fits), the face is
// triangulated again by `again` (the default insertion), whose result is
// kept as it comes. Each such face counts in `redone`.
class CheckedPlaneAlgo : public IMeshTools_MeshAlgo {
public:
  CheckedPlaneAlgo(occ::handle<IMeshTools_MeshAlgo> first, occ::handle<IMeshTools_MeshAlgoFactory> again,
                   MeshSharedPtr shared)
      : m_first(std::move(first)), m_again(std::move(again)), m_shared(std::move(shared)) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    const TopoDS_Face& shape = face->GetFace();
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> before = BRep_Tool::Triangulation(shape, location);
    bool fits = false;
    const char* why = "threw";
    double covered = -1.0;
    double boundary = -1.0;
    int triangles = -1;
    try {
      m_first->Perform(face, parameters, range);
      const occ::handle<Poly_Triangulation> made = BRep_Tool::Triangulation(shape, location);
      if (face->IsSet(IMeshData_Failure)) {
        why = "failed";
      } else if (made.IsNull()) {
        why = "none";
      } else if (made == before) {
        why = "unchanged";
      } else {
        covered = covered_area(*made);
        boundary = boundary_area(face);
        triangles = made->NbTriangles();
        why = "area";
      }
      fits = covered >= 0.0 && plane_area_fits(covered, boundary);
    } catch (const Standard_Failure&) {
      fits = false;
    }
    if (fits) {
      return;
    }
    // Why (mitcad#1919): "none" is also Delabella's own failure, which
    // BRepMesh's base algorithm catches without marking the face.
    if (mesh_tracing()) {
      std::fprintf(stderr, "mesh-trace: plane redone (%s): %d wires, %d triangles over %.6g mm2, boundary %.6g mm2\n",
                   why, face->WiresNb(), triangles, covered, boundary);
    }
    // The default's own start: no triangulation, nothing failed yet. A
    // stopped meshing leaves the face so, as a face it did not reach.
    BRepMesh_ShapeTool::NullifyFace(shape);
    face->UnsetStatus(IMeshData_Failure);
    if (range.UserBreak()) {
      face->SetStatus(IMeshData_UserBreak);
      return;
    }
    ++m_shared->redone;
    const occ::handle<IMeshTools_MeshAlgo> again = m_again->GetAlgo(GeomAbs_Plane, parameters);
    if (again.IsNull()) {
      face->SetStatus(IMeshData_Failure);
      return;
    }
    again->Perform(face, parameters, range);
  }

private:
  occ::handle<IMeshTools_MeshAlgo> m_first;
  occ::handle<IMeshTools_MeshAlgoFactory> m_again;
  MeshSharedPtr m_shared;
};

// How a face over the bound is triangulated again (HeldFaceAlgo): at most
// this many times, each with the deviation raised by the excess times the
// margin and the angles by its square root, the angles to at most the
// largest; one that ends with barely fewer triangles (its boundary's
// points) is not tried again.
constexpr int kHoldAttempts = 3;
constexpr double kHoldMargin = 1.25;
constexpr double kHoldLargestAngle = 30.0 * kDegree;
constexpr double kHoldBarelyFewer = 0.9;
// The bound of a small face (HeldFaceAlgo): this many triangles per square
// of the face's deviation in its area, at least kHoldLeast.
constexpr double kHoldPerDeviationArea = 0.25;
constexpr double kHoldLeast = 200.0;

// A swept body's faces (MeshOptions::section): the deviation inside them and
// the least step of their parameters, as fractions of the section's size.
// Chosen with mitcad-cli mesh-compare on Flex items over a block (a wire of
// 1 mm, a hose of 8 mm, a flat cable of 10 x 1 mm with a half twist): a
// quarter of the section kept about 12 steps round a round section and the
// area within 2 % (1.4 s, 0.4 s and 27 s before, 0.12 s, 0.05 s and 0.06 s
// after); half of it left a wire of 1 mm in 7 steps round, 0.23 mm off.
constexpr double kSectionDeviation = 0.02;
constexpr double kSectionStep = 0.25;

// A face's triangles on its triangulation, -1 for none.
int triangles_of(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation>& triangulation = BRep_Tool::Triangulation(face, location);
  return triangulation.IsNull() ? -1 : triangulation->NbTriangles();
}

// The area (mm²) of a face's triangulation, from its nodes (0 for none).
double triangulated_area(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation>& triangulation = BRep_Tool::Triangulation(face, location);
  if (triangulation.IsNull()) {
    return 0.0;
  }
  double twice = 0.0;
  for (int t = 1; t <= triangulation->NbTriangles(); ++t) {
    int a = 0;
    int b = 0;
    int c = 0;
    triangulation->Triangle(t).Get(a, b, c);
    const gp_Pnt pa = triangulation->Node(a);
    twice += gp_Vec(pa, triangulation->Node(b)).Crossed(gp_Vec(pa, triangulation->Node(c))).Magnitude();
  }
  return 0.5 * twice;
}

// A face's triangulation held within the face bound
// (MeshOptions::hold_face_triangles, mitcad#1275): made by `first`, and
// when it has more than `limit` triangles made again by a fresh algorithm
// of `again` with the face's deviation and the angles raised (kHold...),
// until it is within the bound or an attempt barely helps. The last
// triangulation made is the one kept (the face's model, its parameter
// curves' nodes, is the last meshing's); a later attempt that fails is
// followed by the one before it made again, as it was. The face's
// deviation is set back to what it was asked for, and so is the
// triangulation's, so that a meshing with the same options keeps it.
class HeldFaceAlgo : public IMeshTools_MeshAlgo {
public:
  HeldFaceAlgo(occ::handle<IMeshTools_MeshAlgo> first, occ::handle<IMeshTools_MeshAlgoFactory> again,
               std::size_t limit)
      : m_first(std::move(first)), m_again(std::move(again)), m_limit(static_cast<double>(limit)) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    // (Taken before: BRepMesh's deviation control sets the face's
    // deviation to what it measured on the triangulation.)
    const double asked = face->GetDeflection();
    m_first->Perform(face, parameters, range);
    int last = triangles_of(face->GetFace());
    if (last < 0 || face->IsSet(IMeshData_Failure)) {
      return;
    }
    // The bound, and for a small face fewer: a triangle of the face's area
    // per square of its deviation (a B-spline face of 5 mm² got 17 000
    // triangles from its knots, deviation or not), at least kHoldLeast.
    double limit = m_limit;
    if (asked > 0.0) {
      limit = std::min(limit, std::max(kHoldLeast, kHoldPerDeviationArea * triangulated_area(face->GetFace()) /
                                                       (asked * asked)));
    }
    const auto over = [limit](int triangles) { return triangles >= 0 && static_cast<double>(triangles) > limit; };
    if (!over(last)) {
      if (mesh_tracing() && last > 5000) {
        std::fprintf(stderr, "mesh-trace: within %s face of %.3g mm2 within %.0f: %d triangles, deviation %.3g\n",
                     surface_name(face->GetSurface()->GetType()), triangulated_area(face->GetFace()), limit, last,
                     asked);
      }
      return;
    }
    const int first = last;
    double deviation = asked;
    IMeshTools_Parameters coarser = parameters;
    double lastDeviation = asked;
    IMeshTools_Parameters lastParameters = parameters;
    for (int attempt = 0; attempt < kHoldAttempts && over(last) && !range.UserBreak(); ++attempt) {
      const double excess = static_cast<double>(last) / limit * kHoldMargin;
      deviation *= excess;
      const auto wider = [excess](double angle) {
        return std::max(angle, std::min(kHoldLargestAngle, angle * std::sqrt(excess)));
      };
      coarser.Angle = wider(coarser.Angle);
      coarser.AngleInterior = wider(coarser.AngleInterior);
      // The parameters a B-spline's knots give are kept apart by at least
      // this (BRepMesh's NURBS splitter): raised with the deviation, as the
      // deviations some of its range splitters take from the parameters
      // instead of the face (the edges are cut already).
      coarser.MinSize *= excess;
      coarser.Deflection = std::max(coarser.Deflection, deviation);
      coarser.DeflectionInterior = std::max(coarser.DeflectionInterior, deviation);
      const int made = triangulate(face, coarser, deviation, range);
      if (made < 0) {
        if (!range.UserBreak()) {
          triangulate(face, lastParameters, lastDeviation, range);
        }
        break;
      }
      const bool barely = static_cast<double>(made) > kHoldBarelyFewer * static_cast<double>(last);
      last = made;
      lastDeviation = deviation;
      lastParameters = coarser;
      if (barely) {
        break;
      }
    }
    face->SetDeflection(asked);
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation>& made = BRep_Tool::Triangulation(face->GetFace(), location);
    if (!made.IsNull()) {
      made->Deflection(asked);
    }
    if (mesh_tracing()) {
      std::fprintf(stderr, "mesh-trace: held %s face of %.3g mm2 within %.0f: %d -> %d triangles, deviation %.3g -> %.3g\n",
                   surface_name(face->GetSurface()->GetType()), triangulated_area(face->GetFace()), limit, first, last,
                   asked, lastDeviation);
    }
  }

private:
  // The face triangulated again from no triangulation at `deviation`: its
  // triangles, -1 when it failed.
  int triangulate(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters, double deviation,
                  const Message_ProgressRange& range) const {
    BRepMesh_ShapeTool::NullifyFace(face->GetFace());
    face->UnsetStatus(IMeshData_Failure);
    face->SetDeflection(deviation);
    try {
      const occ::handle<IMeshTools_MeshAlgo> algorithm = m_again->GetAlgo(face->GetSurface()->GetType(), parameters);
      if (algorithm.IsNull()) {
        face->SetStatus(IMeshData_Failure);
        return -1;
      }
      algorithm->Perform(face, parameters, range);
    } catch (const Standard_Failure&) {
      face->SetStatus(IMeshData_Failure);
      return -1;
    }
    return face->IsSet(IMeshData_Failure) ? -1 : triangles_of(face->GetFace());
  }

  occ::handle<IMeshTools_MeshAlgo> m_first;
  occ::handle<IMeshTools_MeshAlgoFactory> m_again;
  double m_limit;
};

// A cone, torus or sphere face triangulated with small circles by their
// size (MeshOptions::small_circle_segments, mitcad#879): BRepMesh steps
// round such a face by the smaller of its deviation's arc step and the
// parameters' angle (its range splitters; a torus's and a sphere's
// deviation control then by the interior angle), so a face whose largest
// radius (small_round_radius) its deviation alone cuts more coarsely than
// the angle gets the angle widened as its edges are (small_circle_angle,
// at the face's deviation, which BRepMesh does not halve for faces), and
// the interior angle at least as wide. The face's own deviation is read
// before `inner` (BRepMesh's deviation control sets it to what it
// measured). Outside the face's private copy (PrivateFaceAlgo), whose
// face has no edges to bound a cone's range.
class SmallRoundFaceAlgo : public IMeshTools_MeshAlgo {
public:
  SmallRoundFaceAlgo(occ::handle<IMeshTools_MeshAlgo> inner, int segments)
      : m_inner(std::move(inner)), m_segments(segments) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    IMeshTools_Parameters own = parameters;
    const double radius = small_round_radius(face->GetFace());
    const double wider =
        0.5 * small_circle_angle(radius, 2.0 * face->GetDeflection(), 2.0 * parameters.Angle, m_segments);
    if (wider > parameters.Angle) {
      own.Angle = wider;
      own.AngleInterior = std::max(parameters.AngleInterior, wider);
    }
    m_inner->Perform(face, own, range);
  }

private:
  occ::handle<IMeshTools_MeshAlgo> m_inner;
  int m_segments;
};

// A face whose boundary alone was over the face bound, its curved edges cut
// by their size (bound_long_boundaries, mitcad#4726), triangulated with its
// inside cut alike: the angles widened as SmallRoundFaceAlgo widens a
// cone's, by the largest radius of curvature of those edges (the finest
// they give) at the face's deviation, which still holds inside it. A screw's
// thread face of 150 turns took 24 rows a turn along its helices at the
// view's interior angle, 12 by its deviation. Other faces as they are.
// Outside the face's private copy (PrivateFaceAlgo): the faces are known by
// the meshing's model.
class BoundaryFaceAlgo : public IMeshTools_MeshAlgo {
public:
  BoundaryFaceAlgo(occ::handle<IMeshTools_MeshAlgo> inner, int segments, MeshSharedPtr shared)
      : m_inner(std::move(inner)), m_segments(segments), m_shared(std::move(shared)) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    const auto found = m_shared->long_boundaries.find(face.get());
    if (found == m_shared->long_boundaries.end()) {
      m_inner->Perform(face, parameters, range);
      return;
    }
    IMeshTools_Parameters own = parameters;
    const double wider =
        0.5 * small_circle_angle(found->second, 2.0 * face->GetDeflection(), 2.0 * parameters.Angle, m_segments);
    if (wider > parameters.Angle) {
      own.Angle = wider;
      own.AngleInterior = std::max(parameters.AngleInterior, wider);
    }
    m_inner->Perform(face, own, range);
  }

private:
  occ::handle<IMeshTools_MeshAlgo> m_inner;
  int m_segments;
  MeshSharedPtr m_shared;
};

// use_fast_plane_algorithms_for_tests: null for Delabella's.
std::mutex g_fastPlanesMutex;
occ::handle<IMeshTools_MeshAlgoFactory> g_fastPlanesForTests;
// use_face_algorithms_for_tests: null for the default (CSF_MeshAlgo).
occ::handle<IMeshTools_MeshAlgoFactory> g_facesForTests;

occ::handle<IMeshTools_MeshAlgoFactory> fast_plane_algorithms() {
  const std::lock_guard<std::mutex> lock(g_fastPlanesMutex);
  if (!g_fastPlanesForTests.IsNull()) {
    return g_fastPlanesForTests;
  }
  return new BRepMesh_DelabellaMeshAlgoFactory();
}

// Whether CSF_MeshAlgo makes Delabella's the default base triangulation.
bool delabella_by_default() {
  TCollection_AsciiString algorithm = OSD_Environment("CSF_MeshAlgo").Value();
  algorithm.LowerCase();
  return algorithm == "delabella" || algorithm == "1";
}

occ::handle<IMeshTools_MeshAlgoFactory> default_algorithms() {
  {
    const std::lock_guard<std::mutex> lock(g_fastPlanesMutex);
    if (!g_facesForTests.IsNull()) {
      return g_facesForTests;
    }
  }
  if (delabella_by_default()) {
    return new BRepMesh_DelabellaMeshAlgoFactory();
  }
  return new BRepMesh_MeshAlgoFactory();
}

// The base algorithm a face that is not a plane is triangulated by when its
// own fails (OtherBaseAlgo): the default insertion where that was
// Delabella's (the tori, or CSF_MeshAlgo), else Delabella's;
// use_face_algorithms_for_tests' when it gives some.
occ::handle<IMeshTools_MeshAlgoFactory> other_algorithms(bool tori) {
  {
    const std::lock_guard<std::mutex> lock(g_fastPlanesMutex);
    if (!g_facesForTests.IsNull()) {
      return g_facesForTests;
    }
  }
  if (tori || delabella_by_default()) {
    return new BRepMesh_MeshAlgoFactory();
  }
  return new BRepMesh_DelabellaMeshAlgoFactory();
}

// The tori's algorithms (mitcad#1624): Delabella's base triangulation of the
// boundary's and the inside's nodes together (OCCT's
// BRepMesh_DelabellaMeshAlgoFactory, its signs exact since OCCT port patch
// 1070), whatever CSF_MeshAlgo says for the other faces;
// use_face_algorithms_for_tests' instead when it gives some. BRepMesh's
// torus range splitter puts the inside's nodes on a grid of the edges'
// parameters: round a rounding of 0.25 mm on a circle of 10 mm, columns
// 1.3 mm apart and rows 0.13 mm apart (its seam's 30 degree steps, a small
// circle's, mitcad#879) in the face's scaled parameters, every cell's four
// corners on one circle. The default's
// Watson insertion (BRepMesh_Delaun) left many of those nodes out, inserted
// after the boundary's triangulation or with it, and spanned triangles over
// the whole rounding from one of its edges to the other: a funnel's rim
// rounding was 0.12 mm off at its body's 0.04 mm, its triangles' normals
// up to 64 degrees off the surface's, and its outline in the view showed
// saw teeth. Delabella's triangulation of the same nodes keeps every one
// (0.025 mm off; 565 triangles for the 503 of the default).
occ::handle<IMeshTools_MeshAlgoFactory> torus_algorithms() {
  {
    const std::lock_guard<std::mutex> lock(g_fastPlanesMutex);
    if (!g_facesForTests.IsNull()) {
      return g_facesForTests;
    }
  }
  return new BRepMesh_DelabellaMeshAlgoFactory();
}

// A triangulation's points, placed as the face is, and its triangles, with
// the surface's parameters at the points when `parameters` (it must have
// them).
FaceTriangles placed_triangles(const Poly_Triangulation& triangulation, const TopLoc_Location& location,
                               bool parameters) {
  const gp_Trsf placement = location.Transformation();
  FaceTriangles own;
  own.points.reserve(static_cast<std::size_t>(triangulation.NbNodes()));
  for (int i = 1; i <= triangulation.NbNodes(); ++i) {
    gp_Pnt p = triangulation.Node(i);
    if (!location.IsIdentity()) {
      p.Transform(placement);
    }
    own.points.push_back(p);
    if (parameters) {
      own.parameters.push_back(triangulation.UVNode(i));
    }
  }
  own.triangles.reserve(static_cast<std::size_t>(triangulation.NbTriangles()));
  for (int t = 1; t <= triangulation.NbTriangles(); ++t) {
    std::array<int, 3> corners{};
    triangulation.Triangle(t).Get(corners[0], corners[1], corners[2]);
    own.triangles.push_back({corners[0] - 1, corners[1] - 1, corners[2] - 1});
  }
  return own;
}

// A free-form face's triangulation kept on its surface (mitcad#8095). OCCT's
// mesher can end with triangles straight across a face: a pipe of 2.6 mm
// along a Projected Curve, whose spline has a knot at least every 0.25 mm,
// came out pinched to 0.07 mm at the Medium preset, 1.2 mm off where 0.03 mm
// was asked for, and right at Low and High. Where some of the surface lies
// more than twice the face's deviation from the triangles (surface_left), they
// are split onto it at that deviation (hold_deviation), to about `most`
// triangles. Every other triangulation stays as OCCT made it. The points there
// were keep their numbers, which the edges' polygons go by. The face and its
// triangulation then record the deviation asked for, or how far off the
// triangles still are when `most` ended the splitting.
class OnSurfaceAlgo : public IMeshTools_MeshAlgo {
public:
  OnSurfaceAlgo(occ::handle<IMeshTools_MeshAlgo> inner, std::size_t most) : m_inner(std::move(inner)), m_most(most) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    // (Taken before, as HeldFaceAlgo does.)
    const double asked = face->GetDeflection();
    m_inner->Perform(face, parameters, range);
    if (!(asked > 0.0) || face->IsSet(IMeshData_Failure) || range.UserBreak()) {
      return;
    }
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> made = BRep_Tool::Triangulation(face->GetFace(), location);
    if (made.IsNull() || !made->HasUVNodes()) {
      return;
    }
    FaceTriangles mesh = placed_triangles(*made, location, true);
    double off = asked;
    try {
      if (!surface_left(face->GetFace(), mesh, 2.0 * asked) ||
          hold_deviation(face->GetFace(), mesh, asked, m_most) == 0) {
        return;
      }
      off = std::max(asked, triangles_deviation(face->GetFace(), mesh));
    } catch (const Standard_Failure&) {
      return; // a surface that cannot be evaluated: as OCCT made it
    }
    const int before = made->NbNodes();
    const int nodes = static_cast<int>(mesh.points.size());
    const int triangles = static_cast<int>(mesh.triangles.size());
    const gp_Trsf back = location.Transformation().Inverted();
    const occ::handle<Poly_Triangulation> held = new Poly_Triangulation(nodes, triangles, true, false);
    for (int i = 1; i <= nodes; ++i) {
      const auto index = static_cast<std::size_t>(i - 1);
      held->SetNode(i, i <= before ? made->Node(i) : mesh.points[index].Transformed(back));
      held->SetUVNode(i, mesh.parameters[index]);
    }
    for (int i = 1; i <= triangles; ++i) {
      const std::array<int, 3>& t = mesh.triangles[static_cast<std::size_t>(i - 1)];
      held->SetTriangle(i, Poly_Triangle(t[0] + 1, t[1] + 1, t[2] + 1));
    }
    held->Deflection(off);
    held->Parameters(made->Parameters());
    BRep_Builder().UpdateFace(face->GetFace(), held);
    face->SetDeflection(off);
    if (mesh_tracing()) {
      std::fprintf(stderr, "mesh-trace: %s face split onto its surface at %.3g mm: %d -> %d triangles, now %.3g off\n",
                   surface_name(face->GetSurface()->GetType()), asked, made->NbTriangles(), triangles, off);
    }
  }

private:
  occ::handle<IMeshTools_MeshAlgo> m_inner;
  std::size_t m_most;
};

// The algorithms of `inner`, those of free-form faces with their triangles
// kept on the surface (OnSurfaceAlgo). Planes, cylinders, cones, spheres and
// tori are left to OCCT and to torus_algorithms.
class OnSurfaceFactory : public IMeshTools_MeshAlgoFactory {
public:
  OnSurfaceFactory(occ::handle<IMeshTools_MeshAlgoFactory> inner, std::size_t most)
      : m_inner(std::move(inner)), m_most(most) {}

  occ::handle<IMeshTools_MeshAlgo> GetAlgo(const GeomAbs_SurfaceType type,
                                           const IMeshTools_Parameters& parameters) const override {
    occ::handle<IMeshTools_MeshAlgo> algorithm = m_inner->GetAlgo(type, parameters);
    const bool own = type == GeomAbs_Plane || type == GeomAbs_Cylinder || type == GeomAbs_Cone ||
                     type == GeomAbs_Sphere || type == GeomAbs_Torus;
    if (!own && !algorithm.IsNull()) {
      algorithm = new OnSurfaceAlgo(algorithm, m_most);
    }
    return algorithm;
  }

private:
  occ::handle<IMeshTools_MeshAlgoFactory> m_inner;
  std::size_t m_most;
};

// How many triangles OnSurfaceAlgo may split a face to under `options`: where
// the face bound is held, one more than it, so that HeldFaceAlgo sees the face
// over it and takes a larger deviation; with the bound only estimated (the
// exports' presets) four times it; else hold_deviation's own most. 0, no
// splitting, for a body meshed by its section (MeshOptions::section), whose
// parameters are kept apart on purpose.
std::size_t most_on_surface(const MeshOptions& options) {
  if (options.section > 0.0) {
    return 0;
  }
  if (options.face_triangles == 0) {
    return kMostHeldTriangles;
  }
  return options.hold_face_triangles ? options.face_triangles + 1 : 4 * options.face_triangles;
}

// `algorithms` with free-form faces kept on their surface unless `most` is 0.
occ::handle<IMeshTools_MeshAlgoFactory> on_surface_algorithms(occ::handle<IMeshTools_MeshAlgoFactory> algorithms,
                                                              std::size_t most) {
  if (most > 0) {
    algorithms = new OnSurfaceFactory(algorithms, most);
  }
  return algorithms;
}

// What is wrong with a face's new triangulation, null when it is right: it
// covers the parameters its boundary encloses (within kPlaneAreaRelative, a
// fold counting as too much), and no triangle lies more than twice `asked`,
// the face's deviation, off the surface (surface_left, as OnSurfaceAlgo).
const char* triangulation_fault(const IMeshData::IFaceHandle& face, double asked) {
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> made = BRep_Tool::Triangulation(face->GetFace(), location);
  if (face->IsSet(IMeshData_Failure) || made.IsNull() || made->NbTriangles() < 1) {
    return "failed";
  }
  if (!made->HasUVNodes()) {
    return "has no parameters to check";
  }
  const double boundary = boundary_area(face);
  if (!(boundary > 0.0) || !(std::abs(covered_area(*made) - boundary) <= kPlaneAreaRelative * boundary)) {
    return "does not cover the face";
  }
  try {
    if (!(asked > 0.0) || surface_left(face->GetFace(), placed_triangles(*made, location, true), 2.0 * asked)) {
      return "is off the surface";
    }
  } catch (const Standard_Failure&) {
    return "cannot be measured";
  }
  return nullptr;
}

// A face that is not a plane, whose base triangulation failed, triangulated
// by the other base algorithm (mitcad#8122): the same boundary, deviation and
// angles. The result is kept only when it is right (triangulation_fault);
// else the face is left failed, as before. The parameters are not raised here:
// a face coarser than asked would pass for one that is not (the view's
// coarser attempts are CoarserFaceAlgo's). A face given up for its time or a stopped meshing is not tried
// again, and an exception goes on to FaceWork::process. A face the healer
// marked failed (wires that cross) never comes here: no algorithm runs on it
// (trace_faces_failed_before).
class OtherBaseAlgo : public IMeshTools_MeshAlgo {
public:
  OtherBaseAlgo(occ::handle<IMeshTools_MeshAlgo> first, occ::handle<IMeshTools_MeshAlgoFactory> other,
                MeshSharedPtr shared)
      : m_first(std::move(first)), m_other(std::move(other)), m_shared(std::move(shared)) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    // (Taken before, as HeldFaceAlgo does.)
    const double asked = face->GetDeflection();
    m_first->Perform(face, parameters, range);
    if ((!face->IsSet(IMeshData_Failure) && triangles_of(face->GetFace()) > 0) || ended(range)) {
      return;
    }
    const occ::handle<IMeshTools_MeshAlgo> other = m_other->GetAlgo(face->GetSurface()->GetType(), parameters);
    if (other.IsNull()) {
      return;
    }
    BRepMesh_ShapeTool::NullifyFace(face->GetFace());
    face->UnsetStatus(IMeshData_Failure);
    face->SetDeflection(asked);
    other->Perform(face, parameters, range);
    if (ended(range)) {
      return;
    }
    const char* const fault = triangulation_fault(face, asked);
    if (mesh_tracing()) {
      std::fprintf(stderr,
                   "mesh-trace: %s face failed at deviation %.3g, angles %.3g and %.3g: the other base algorithm's "
                   "triangulation %s (%d triangles)\n",
                   surface_name(face->GetSurface()->GetType()), asked, parameters.Angle, parameters.AngleInterior,
                   fault == nullptr ? "is kept" : fault, triangles_of(face->GetFace()));
    }
    if (fault != nullptr) {
      BRepMesh_ShapeTool::NullifyFace(face->GetFace());
      face->SetStatus(IMeshData_Failure);
      return;
    }
    const std::lock_guard<std::mutex> lock(m_shared->mutex);
    m_shared->other_base.insert(face.get());
  }

private:
  // Whether the meshing was stopped, or gave this face up for its time.
  bool ended(const Message_ProgressRange& range) const {
    return m_shared->ended(range);
  }

  occ::handle<IMeshTools_MeshAlgo> m_first;
  occ::handle<IMeshTools_MeshAlgoFactory> m_other;
  MeshSharedPtr m_shared;
};

// The algorithms of `first`, each followed by `other`'s where it fails
// (OtherBaseAlgo).
class OtherBaseFactory : public IMeshTools_MeshAlgoFactory {
public:
  OtherBaseFactory(occ::handle<IMeshTools_MeshAlgoFactory> first, occ::handle<IMeshTools_MeshAlgoFactory> other,
                   MeshSharedPtr shared)
      : m_first(std::move(first)), m_other(std::move(other)), m_shared(std::move(shared)) {}

  occ::handle<IMeshTools_MeshAlgo> GetAlgo(const GeomAbs_SurfaceType type,
                                           const IMeshTools_Parameters& parameters) const override {
    occ::handle<IMeshTools_MeshAlgo> algorithm = m_first->GetAlgo(type, parameters);
    if (!algorithm.IsNull()) {
      algorithm = new OtherBaseAlgo(algorithm, m_other, m_shared);
    }
    return algorithm;
  }

private:
  occ::handle<IMeshTools_MeshAlgoFactory> m_first;
  occ::handle<IMeshTools_MeshAlgoFactory> m_other;
  MeshSharedPtr m_shared;
};

// How a curved face that no base algorithm triangulates as asked is tried
// again for the view (CoarserFaceAlgo): at most this many times, each with
// the deviation raised by the step and the angles by its square root, the
// angles to at most kHoldLargestAngle.
constexpr int kCoarserAttempts = 3;
constexpr double kCoarserStep = 2.0;

// A face that is not a plane and that neither base algorithm triangulated at
// the deviation and angles asked for, triangulated more coarsely
// (MeshOptions::coarser_on_failure, mitcad#8122): the view's only, whose
// other choice is a hole. The points on the face's edges stay as they are, so
// it still meets its neighbours. Each attempt is one of `again` (both base
// algorithms) and is kept only when it covers the face and lies within twice
// its own deviation of the surface (triangulation_fault). The triangulation
// records what it was made at (BoundedContext::recordCoarser), never what was
// asked for: a later meshing in place that asks for the finer one does not
// take it for that. A face given up for its time or a stopped meshing is not tried again.
class CoarserFaceAlgo : public IMeshTools_MeshAlgo {
public:
  CoarserFaceAlgo(occ::handle<IMeshTools_MeshAlgo> first, occ::handle<IMeshTools_MeshAlgoFactory> again,
                  MeshSharedPtr shared)
      : m_first(std::move(first)), m_again(std::move(again)), m_shared(std::move(shared)) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    // (Taken before, as HeldFaceAlgo does.)
    const double asked = face->GetDeflection();
    if (triangulated(*m_first, face, parameters, range) || m_shared->ended(range)) {
      return;
    }
    double deviation = asked;
    IMeshTools_Parameters coarser = parameters;
    const auto wider = [](double angle) {
      return std::max(angle, std::min(kHoldLargestAngle, angle * std::sqrt(kCoarserStep)));
    };
    for (int attempt = 1; attempt <= kCoarserAttempts; ++attempt) {
      deviation *= kCoarserStep;
      coarser.Angle = wider(coarser.Angle);
      coarser.AngleInterior = wider(coarser.AngleInterior);
      // (With the deviation, as HeldFaceAlgo does.)
      coarser.MinSize *= kCoarserStep;
      coarser.Deflection = std::max(coarser.Deflection, deviation);
      coarser.DeflectionInterior = std::max(coarser.DeflectionInterior, deviation);
      const occ::handle<IMeshTools_MeshAlgo> algorithm = m_again->GetAlgo(face->GetSurface()->GetType(), coarser);
      if (algorithm.IsNull()) {
        break;
      }
      BRepMesh_ShapeTool::NullifyFace(face->GetFace());
      face->UnsetStatus(IMeshData_Failure);
      face->SetDeflection(deviation);
      triangulated(*algorithm, face, coarser, range);
      if (m_shared->ended(range)) {
        // Not checked: left as a face the meshing did not reach.
        BRepMesh_ShapeTool::NullifyFace(face->GetFace());
        face->SetStatus(IMeshData_UserBreak);
        return;
      }
      const char* const fault = triangulation_fault(face, deviation);
      if (mesh_tracing()) {
        std::fprintf(stderr,
                     "mesh-trace: %s face not triangulated at deviation %.3g: attempt %d at %.3g, angles %.3g and %.3g, "
                     "%s (%d triangles)\n",
                     surface_name(face->GetSurface()->GetType()), asked, attempt, deviation, coarser.Angle,
                     coarser.AngleInterior, fault == nullptr ? "is kept" : fault, triangles_of(face->GetFace()));
      }
      if (fault == nullptr) {
        const std::lock_guard<std::mutex> lock(m_shared->mutex);
        // (Not one at the deviation asked for, whichever algorithm made it.)
        m_shared->other_base.erase(face.get());
        m_shared->coarser[face.get()] = MeshShared::Coarser{deviation, coarser.Angle, coarser.MinSize};
        return;
      }
    }
    BRepMesh_ShapeTool::NullifyFace(face->GetFace());
    face->SetStatus(IMeshData_Failure);
    face->SetDeflection(asked);
  }

private:
  // Whether `algorithm` left the face a triangulation. An exception is a
  // failure like another, except an allocation's, which the meshing reports
  // (FaceWork::process).
  static bool triangulated(IMeshTools_MeshAlgo& algorithm, const IMeshData::IFaceHandle& face,
                           const IMeshTools_Parameters& parameters, const Message_ProgressRange& range) {
    try {
      algorithm.Perform(face, parameters, range);
    } catch (const Standard_OutOfMemory&) {
      throw;
    } catch (const Standard_Failure&) {
      face->SetStatus(IMeshData_Failure);
    }
    return !face->IsSet(IMeshData_Failure) && triangles_of(face->GetFace()) > 0;
  }

  occ::handle<IMeshTools_MeshAlgo> m_first;
  occ::handle<IMeshTools_MeshAlgoFactory> m_again;
  MeshSharedPtr m_shared;
};

// The faces' algorithms: BRepMesh_Context's default (CSF_MeshAlgo), its
// free-form faces kept on their surface when `on_surface` is not 0
// (OnSurfaceAlgo, mitcad#8095: inside the bound's hold, which then counts the
// triangles split), with planes through Delabella's base triangulation when `fast_planes`
// (MeshOptions::fast_planes), checked and made again by the default when
// `check_planes` too (CheckedPlaneAlgo, counted in the shared `redone`),
// tori through Delabella's base triangulation always (torus_algorithms),
// a face that is not a plane through the other base algorithm when its own
// fails (OtherBaseAlgo, mitcad#8122), and with `coarser` more coarsely when
// that fails too (CoarserFaceAlgo, MeshOptions::coarser_on_failure),
// the other faces held within `held` triangles when that is not 0
// (HeldFaceAlgo, MeshOptions::hold_face_triangles), each on a private copy
// of its face (PrivateFaceAlgo), cones, tori and spheres with their angles
// widened by their size when `small_circles` is above 0 (SmallRoundFaceAlgo,
// MeshOptions::small_circle_segments), and with both a face whose boundary
// alone is over the bound with its angles widened by its edges' size
// (BoundaryFaceAlgo, mitcad#4726), each timed when the meshing is.
class FaceAlgoFactory : public IMeshTools_MeshAlgoFactory {
public:
  FaceAlgoFactory(bool fast_planes, bool check_planes, std::size_t held, std::size_t on_surface, int small_circles,
                  bool coarser, MeshSharedPtr shared)
      : m_default(on_surface_algorithms(default_algorithms(), on_surface)),
        m_curved(new OtherBaseFactory(m_default, on_surface_algorithms(other_algorithms(false), on_surface), shared)),
        m_tori(new OtherBaseFactory(torus_algorithms(), other_algorithms(true), shared)),
        m_check(fast_planes && check_planes), m_held(held), m_smallCircles(small_circles),
        m_coarser(coarser), m_shared(std::move(shared)) {
    m_planes = fast_planes ? fast_plane_algorithms() : m_default;
  }

  occ::handle<IMeshTools_MeshAlgo> GetAlgo(const GeomAbs_SurfaceType type,
                                           const IMeshTools_Parameters& parameters) const override {
    const occ::handle<IMeshTools_MeshAlgoFactory>& own = type == GeomAbs_Torus ? m_tori : m_curved;
    occ::handle<IMeshTools_MeshAlgo> algorithm = (type == GeomAbs_Plane ? m_planes : own)->GetAlgo(type, parameters);
    if (algorithm.IsNull()) {
      return algorithm;
    }
    if (m_check && type == GeomAbs_Plane) {
      algorithm = new CheckedPlaneAlgo(algorithm, m_default, m_shared);
    }
    if (m_held > 0 && type != GeomAbs_Plane) {
      algorithm = new HeldFaceAlgo(algorithm, own, m_held);
    }
    if (m_coarser && type != GeomAbs_Plane) {
      algorithm = new CoarserFaceAlgo(algorithm, own, m_shared);
    }
    algorithm = new PrivateFaceAlgo(algorithm, m_shared);
    if (m_held > 0 && m_smallCircles > 0 && type != GeomAbs_Plane) {
      algorithm = new BoundaryFaceAlgo(algorithm, m_smallCircles, m_shared);
    }
    if (m_smallCircles > 0 && (type == GeomAbs_Cone || type == GeomAbs_Torus || type == GeomAbs_Sphere)) {
      algorithm = new SmallRoundFaceAlgo(algorithm, m_smallCircles);
    }
    if (m_shared->timed) {
      algorithm = new TimedAlgo(algorithm, m_shared);
    }
    return algorithm;
  }

private:
  occ::handle<IMeshTools_MeshAlgoFactory> m_default; // the planes' second, too
  occ::handle<IMeshTools_MeshAlgoFactory> m_curved;
  occ::handle<IMeshTools_MeshAlgoFactory> m_tori;
  occ::handle<IMeshTools_MeshAlgoFactory> m_planes;
  bool m_check;
  std::size_t m_held;
  int m_smallCircles;
  bool m_coarser;
  MeshSharedPtr m_shared;
};

// The stop of a face's triangulation on a worker of StoppableFaceDiscret:
// the meshing's (MeshShared::stop), which the meshing's own thread sets
// from its range. The workers never read that range: it may be gone once
// the meshing is abandoned.
class SharedStop : public Message_ProgressIndicator {
public:
  explicit SharedStop(MeshSharedPtr shared) : m_shared(std::move(shared)) {}
  bool UserBreak() override { return m_shared->stop.load(); }
  void Show(const Message_ProgressScope&, const bool) override {}

private:
  MeshSharedPtr m_shared;
};

// The workers of abandoned meshings still running (abandoned_faces).
std::atomic<std::size_t> g_abandonedWorkers{0};

// The faces of one meshing, triangulated one at a time by each worker, as
// BRepMesh_FaceDiscret triangulates them.
struct FaceWork {
  FaceWork(occ::handle<IMeshData_Model> model_, occ::handle<IMeshTools_MeshAlgoFactory> factory_,
           const IMeshTools_Parameters& parameters_, MeshSharedPtr shared_)
      : model(std::move(model_)), factory(std::move(factory_)), parameters(parameters_), shared(std::move(shared_)) {}

  // BRepMesh_FaceDiscret::process, which catches OCCT's exceptions only:
  // here any exception leaves the face failed (mitcad#936). On a worker of
  // its own, one that escaped would end the process (std::terminate); on
  // OCCT's pool, it was thrown again on the meshing's thread. A failed
  // allocation (OCCT's own allocations throw Standard_OutOfMemory, plain
  // C++ ones std::bad_alloc: Delabella's, the plane check's) is noted for
  // the meshing to report.
  void process(int index, const Message_ProgressRange& range) const {
    const IMeshData::IFaceHandle& face = model->GetFace(index);
    if (face->IsSet(IMeshData_Failure) || face->IsSet(IMeshData_Reused)) {
      return;
    }
    try {
      OCC_CATCH_SIGNALS
      const occ::handle<IMeshTools_MeshAlgo> algorithm =
          factory->GetAlgo(face->GetSurface()->GetType(), parameters);
      if (algorithm.IsNull()) {
        face->SetStatus(IMeshData_Failure);
        return;
      }
      if (shared->stop.load() || !range.More()) {
        face->SetStatus(IMeshData_UserBreak);
        return;
      }
      algorithm->Perform(face, parameters, range);
    } catch (const Standard_OutOfMemory&) {
      shared->out_of_memory = true;
      face->SetStatus(IMeshData_Failure);
    } catch (const Standard_Failure&) {
      face->SetStatus(IMeshData_Failure);
    } catch (const std::bad_alloc&) {
      shared->out_of_memory = true;
      face->SetStatus(IMeshData_Failure);
    } catch (const std::exception&) {
      face->SetStatus(IMeshData_Failure);
    } catch (...) {
      face->SetStatus(IMeshData_Failure);
    }
  }

  // A worker: the next face not taken, until none is left. Returns whether
  // the meshing abandoned it meanwhile (counted in g_abandonedWorkers). An
  // exception outside a face (its stop's allocation) ends the worker; the
  // others take the faces left.
  bool run() {
    try {
      OSD::SetThreadLocalSignal(OSD::SignalMode(), catch_fpe);
      const occ::handle<SharedStop> stop = new SharedStop(shared);
      for (int index = next++; index < model->FacesNb(); index = next++) {
        {
          const std::lock_guard<std::mutex> lock(mutex);
          under_way[index] = Clock::now();
        }
        process(index, stop->Start());
        {
          const std::lock_guard<std::mutex> lock(mutex);
          under_way.erase(index);
          late.erase(index); // ended late, before the meshing gave it up
        }
      }
    } catch (const Standard_OutOfMemory&) {
      shared->out_of_memory = true;
    } catch (const std::bad_alloc&) {
      shared->out_of_memory = true;
    } catch (...) {
      // The faces it did not take are the other workers'.
    }
    const std::lock_guard<std::mutex> lock(mutex);
    --running;
    idle.notify_all();
    return abandoned;
  }

  const occ::handle<IMeshData_Model> model;
  const occ::handle<IMeshTools_MeshAlgoFactory> factory;
  const IMeshTools_Parameters parameters;
  const MeshSharedPtr shared;
  const bool catch_fpe = OSD::ToCatchFloatingSignals();
  std::atomic<int> next{0};
  std::mutex mutex;
  std::condition_variable idle;
  int running = 0;
  // Set, under `mutex`, when the meshing gives up the workers still
  // running; each of them counts in g_abandonedWorkers until it ends.
  bool abandoned = false;
  // Under `mutex`: the faces being triangulated, by index, with when each
  // started, and those of them past MeshOptions::face_seconds (mitcad#3031).
  std::map<int, Clock::time_point> under_way;
  std::set<int> late;
};

// A detached worker of StoppableFaceDiscret (mitcad#936): its faces, then
// the meshing's data released (the mesher's model, freed inside OCCT when
// this is the last holder, as for an abandoned meshing) while the worker
// still counts as abandoned, if it was.
void work_on_faces(std::shared_ptr<FaceWork> work) {
  const bool abandoned = work->run();
  work.reset();
  if (abandoned) {
    --g_abandonedWorkers;
  }
}

// BRepMesh's face discretization (BRepMesh_FaceDiscret) whose stop does not
// wait for a face that does not end (mitcad#846). OCCT's algorithms test
// the stop between faces, and inside one only in a part of the default
// insertion; BRepMesh_Delaun::frontierAdjust (mitcad#589) and Delabella's
// base triangulation not at all, and OCCT's thread pool waits for every
// face it started. With a range that can be stopped, the faces are taken
// one at a time by detached workers of the meshing's own, which hold what
// they need (FaceWork, MeshShared), while this thread watches the range.
// Once stopped, the workers take no other face and the faces under way get
// MeshOptions::abandon_seconds to end; then the meshing is abandoned: the
// faces still under way are counted (MeshShared::left), their results
// discarded when they end (PrivateFaceAlgo), and this returns as stopped; the workers
// still running count in abandoned_faces until they end (mitcad#936).
// With MeshOptions::face_seconds, a face under way longer than that is
// late: another worker takes the faces not taken yet in place of its own,
// and once every worker still running is on a late face, those faces are
// abandoned the same way without a stop (mitcad#3031).
// Without such a range, BRepMesh's own parallel loop.
class StoppableFaceDiscret : public IMeshTools_ModelAlgo {
public:
  StoppableFaceDiscret(occ::handle<IMeshTools_MeshAlgoFactory> factory, MeshSharedPtr shared)
      : m_factory(std::move(factory)), m_shared(std::move(shared)) {}

protected:
  bool performInternal(const occ::handle<IMeshData_Model>& model, const IMeshTools_Parameters& parameters,
                       const Message_ProgressRange& range) override {
    if (model.IsNull()) {
      return false;
    }
    const int faces = model->FacesNb();
    const auto work = std::make_shared<FaceWork>(model, m_factory, parameters, m_shared);
    if (!range.IsActive()) {
      OSD_Parallel::For(
          0, faces, [&work](int index) { work->process(index, Message_ProgressRange()); },
          !parameters.InParallel || faces <= 1);
      return true;
    }
    if (!range.More()) {
      return false; // stopped before any face, as BRepMesh_FaceDiscret
    }
    const int threads = parameters.InParallel ? std::max(1, std::min(faces, OSD_Parallel::NbLogicalProcessors())) : 1;
    {
      const std::lock_guard<std::mutex> lock(work->mutex);
      work->running = threads;
    }
    int started = 0;
    for (int i = 0; i < threads; ++i) {
      try {
        std::thread(work_on_faces, work).detach();
        ++started;
      } catch (const std::system_error&) {
        const std::lock_guard<std::mutex> lock(work->mutex);
        --work->running;
      }
    }
    if (started == 0) {
      {
        const std::lock_guard<std::mutex> lock(work->mutex);
        work->running = 1;
      }
      work->run(); // no thread to be had: here, to the end
    }
    const auto grace =
        std::chrono::duration_cast<Clock::duration>(std::chrono::duration<double>(m_shared->abandon_seconds));
    const auto face_limit =
        std::chrono::duration_cast<Clock::duration>(std::chrono::duration<double>(m_shared->face_seconds));
    bool stopped = false;
    bool overdue = false;
    Clock::time_point deadline;
    std::unique_lock<std::mutex> lock(work->mutex);
    while (work->running > 0) {
      work->idle.wait_for(lock, std::chrono::milliseconds(20));
      if (work->running == 0) {
        break;
      }
      if (!stopped) {
        lock.unlock();
        stopped = !range.More();
        lock.lock();
        if (stopped) {
          m_shared->stop = true;
          deadline = Clock::now() + grace;
        } else if (m_shared->face_seconds > 0.0 && lateFaces(work, face_limit)) {
          overdue = true; // every worker left is on a face past its time
          break;
        }
      } else if (Clock::now() >= deadline) {
        break;
      }
    }
    const bool abandon = work->running > 0;
    const std::size_t late = work->late.size();
    std::vector<int> givenUp;
    if (abandon && overdue) {
      givenUp.assign(work->late.begin(), work->late.end());
    }
    if (abandon) {
      // Counted before any of them can end (under the work's mutex, which
      // each takes to end; work_on_faces counts it off).
      work->abandoned = true;
      g_abandonedWorkers += static_cast<std::size_t>(work->running);
    }
    lock.unlock();
    if (abandon) {
      const std::lock_guard<std::mutex> guard(m_shared->mutex);
      m_shared->abandoned = true;
      m_shared->overdue = overdue;
      m_shared->left = overdue ? late : m_shared->busy;
      m_shared->given_up = std::move(givenUp);
      // Given up for their time, not stopped: BRepMesh goes on as after a
      // face it failed on, without its post-processing (the faces' edges'
      // polygons on their triangulations), which would read the faces
      // still under way. The stop is not set: the given-up faces' status
      // is not marked as a user break, so the meshing reads as not stopped.
      return false;
    }
    return range.More();
  }

  // With MeshOptions::face_seconds (mitcad#3031), under the work's mutex:
  // marks the faces under way past `limit` as late, starts a worker in
  // place of each one's, for the faces not taken yet, and returns whether
  // every worker still running is on a late face (so every other face is
  // done or was never taken by a worker that failed).
  static bool lateFaces(const std::shared_ptr<FaceWork>& work, Clock::duration limit) {
    const Clock::time_point now = Clock::now();
    for (const auto& [index, since] : work->under_way) {
      if (now - since < limit || !work->late.insert(index).second) {
        continue;
      }
      ++work->running;
      try {
        std::thread(work_on_faces, work).detach();
      } catch (const std::system_error&) {
        --work->running;
      }
    }
    return !work->late.empty() && static_cast<std::size_t>(work->running) == work->late.size();
  }

private:
  occ::handle<IMeshTools_MeshAlgoFactory> m_factory;
  MeshSharedPtr m_shared;
};

// Whether a face's triangulation from before the meshing meets the face's
// edges as the meshing has cut them in the end (mitcad#3490): its polygon
// for each edge of its wires lies on the edge's points (same_boundary). A
// face without a triangulation does; so does an edge that is degenerate,
// failed or without points, which the meshing does not draw a boundary
// from. A polygon missing for an edge does not.
bool meets_its_edges(const IMeshData::IFaceHandle& face) {
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation>& triangulation = BRep_Tool::Triangulation(face->GetFace(), location);
  if (triangulation.IsNull()) {
    return true;
  }
  for (int w = 0; w < face->WiresNb(); ++w) {
    const IMeshData::IWireHandle& wire = face->GetWire(w);
    for (int e = 0; e < wire->EdgesNb(); ++e) {
      const IMeshData::IEdgePtr& edge = wire->GetEdge(e);
      if (edge->GetDegenerated() || edge->IsSet(IMeshData_Failure)) {
        continue;
      }
      const IMeshData::ICurveHandle& curve = edge->GetCurve();
      const int count = curve->ParametersNb();
      if (count < 2) {
        continue;
      }
      const TopoDS_Edge oriented = TopoDS::Edge(edge->GetEdge().Oriented(wire->GetEdgeOrientation(e)));
      const occ::handle<Poly_PolygonOnTriangulation>& polygon =
          BRep_Tool::PolygonOnTriangulation(oriented, triangulation, location);
      if (polygon.IsNull()) {
        return false;
      }
      std::vector<gp_Pnt> cut;
      cut.reserve(static_cast<std::size_t>(count));
      for (int i = 0; i < count; ++i) {
        cut.push_back(curve->GetPoint(i));
      }
      if (!same_boundary(polygon_points(*triangulation, *polygon, location), cut)) {
        return false;
      }
    }
  }
  return true;
}

// The faces a meshing would keep with the triangulations they have but
// whose boundary is not their edges' points as the meshing has cut them in
// the end (meets_its_edges, mitcad#3490), marked outdated: BRepMesh's
// pre-processor then drops their triangulations and polygons, and they are
// triangulated on those points, as their neighbours are. BRepMesh outdates
// a face only when its polygon for an edge misses the edge's deviation or
// the edge was outdated before its healer, and takes an edge's points from
// the finest polygon its faces have; but its healer cuts the edges of a
// face whose wires cross more finely (its amplification) or takes points
// out at a cusp after that, separate_close_wires cuts edges again after
// the healer, and a face may bring a triangulation from another meshing (a
// face the shape shares with a body meshed before, reuse_triangulations)
// beside a neighbour whose polygon for the edge is finer. Such a face was
// kept, its neighbours meshed anew along the edge's points, and the view
// showed a gap along the edge: a committed Circular Pattern's fins joined
// to a revolved base, the faces the body shared with the body before the
// pattern kept beside the base face meshed anew (cloud report #1190). Run
// after everything that cuts the edges (the healer, separate_close_wires),
// before the pre-processor. Each task writes only its own face's status;
// a face whose check throws is left to BRepMesh. How many were marked.
std::size_t outdate_torn_faces(const occ::handle<IMeshData_Model>& model, const IMeshTools_Parameters& parameters) {
  if (model.IsNull()) {
    return 0;
  }
  std::vector<char> torn(static_cast<std::size_t>(model->FacesNb()), 0);
  OSD_Parallel::For(
      0, model->FacesNb(),
      [&model, &torn](int i) {
        const IMeshData::IFaceHandle& face = model->GetFace(i);
        if (face->IsSet(IMeshData_Outdated) || face->IsSet(IMeshData_Failure)) {
          return;
        }
        try {
          if (!meets_its_edges(face)) {
            face->SetStatus(IMeshData_Outdated);
            torn[static_cast<std::size_t>(i)] = 1;
          }
        } catch (const Standard_Failure&) {
          // As BRepMesh has the face.
        }
      },
      !parameters.InParallel || model->FacesNb() < 8);
  return static_cast<std::size_t>(std::count(torn.begin(), torn.end(), 1));
}

// Under MITCAD_MESH_TRACE, a line for each face that is failed before any
// algorithm triangulates it (mitcad#8122): BRepMesh's healer marks a face so
// whose wires' polygons still cross after it cut their edges more finely, and
// FaceWork::process then passes over it.
void trace_faces_failed_before(const occ::handle<IMeshData_Model>& model) {
  if (!mesh_tracing() || model.IsNull()) {
    return;
  }
  for (int i = 0; i < model->FacesNb(); ++i) {
    const IMeshData::IFaceHandle& face = model->GetFace(i);
    if (!face->IsSet(IMeshData_Failure)) {
      continue;
    }
    int points = 0;
    for (int w = 0; w < face->WiresNb(); ++w) {
      const IMeshData::IWireHandle& wire = face->GetWire(w);
      for (int e = 0; e < wire->EdgesNb(); ++e) {
        points += std::max(0, wire->GetEdge(e)->GetCurve()->ParametersNb() - 1);
      }
    }
    std::fprintf(stderr, "mesh-trace: %s face %d failed before its triangulation (%s): %d wires, %d points, deviation %.3g\n",
                 surface_name(face->GetSurface()->GetType()), i,
                 face->IsSet(IMeshData_SelfIntersectingWire) ? "its wires cross" : "not healed", face->WiresNb(), points,
                 face->GetDeflection());
  }
}

// BRepMesh's own context, with small circles' edges cut by their size when
// the options say so (widen_small_circle_edges, mitcad#879), the edges of
// large cylinders and cones discretized at their faces' floor
// (coarsen_round_edges), the curved edges of faces whose boundary alone is
// over the face bound cut by their size (bound_long_boundaries,
// mitcad#4726, with `hold_face_triangles` and small circles by their
// size) and each face's
// deviation raised to its floor once the healer has computed the
// deviations from the edges' (BRepMesh's pre-processor then keeps a
// triangulation that meets it). The floors are computed over the faces in
// parallel when the meshing is (each task only reads its own face and sets
// its own deviation); a face whose floor cannot be computed keeps
// BRepMesh's deviation. Planes through Delabella with `fast_planes`,
// checked with `check_planes`, other faces held within the bound with
// `hold_face_triangles` (MeshOptions). A meshing whose deviation is the
// shape's by its size (the parameters' above `linear_deflection`,
// MeshOptions::size_deviation) records `linear_deflection` in the
// triangulations of the faces it made at that deviation (not those a floor
// or their edges made coarser). With a report, each phase is timed and so
// is each face (MeshReport). A face whose triangulation from before is not
// on its edges' points as cut in the end is triangulated again
// (outdate_torn_faces, mitcad#3490).
class BoundedContext : public BRepMesh_Context {
public:
  BoundedContext(const MeshOptions& options, MeshReport* report)
      : m_faceTriangles(options.face_triangles),
        m_heldTriangles(options.hold_face_triangles ? options.face_triangles : 0),
        m_smallCircles(options.small_circle_segments), m_asked(options.linear_deflection), m_record(options.size_deviation > 0.0 || options.hold_face_triangles),
        m_report(report), m_shared(std::make_shared<MeshShared>()) {
    m_shared->timed = m_report != nullptr;
    m_shared->face_seconds = options.face_seconds;
    m_shared->abandon_seconds = options.abandon_seconds;
    SetFaceDiscret(new StoppableFaceDiscret(
        new FaceAlgoFactory(options.fast_planes, options.check_planes, m_heldTriangles, most_on_surface(options),
                            m_smallCircles, options.coarser_on_failure, m_shared),
        m_shared));
  }

  bool BuildModel() override {
    const Clock::time_point start = Clock::now();
    const bool done = BRepMesh_Context::BuildModel();
    add(&MeshReport::build, start);
    return done;
  }

  bool DiscretizeEdges() override {
    const Clock::time_point start = Clock::now();
    if (!BRepMesh_Context::DiscretizeEdges()) {
      return false;
    }
    widen_small_circle_edges(GetModel(), GetParameters(), m_smallCircles);
    coarsen_round_edges(GetModel(), GetParameters(), m_faceTriangles);
    bound_long_boundaries(GetModel(), GetParameters(), m_heldTriangles, m_smallCircles, m_shared->long_boundaries);
    add(&MeshReport::edges, start);
    return true;
  }

  bool HealModel() override {
    const Clock::time_point start = Clock::now();
    if (!BRepMesh_Context::HealModel()) {
      return false;
    }
    const occ::handle<IMeshData_Model>& model = GetModel();
    trace_faces_failed_before(model);
    separate_close_wires(model, GetParameters());
    // (Every edge is cut as it will be: the faces kept must meet them.)
    const std::size_t torn = outdate_torn_faces(model, GetParameters());
    if (m_report != nullptr) {
      m_report->torn += torn;
    }
    m_floored.assign(model.IsNull() ? 0 : static_cast<std::size_t>(model->FacesNb()), 0);
    if (m_faceTriangles == 0 || model.IsNull()) {
      add(&MeshReport::heal, start);
      return true;
    }
    const std::size_t limit = m_faceTriangles;
    std::vector<char>& floored = m_floored;
    OSD_Parallel::For(
        0, model->FacesNb(),
        [&model, &floored, limit](int i) {
          const IMeshData::IFaceHandle& face = model->GetFace(i);
          try {
            const double floor = face_deviation_floor(face->GetFace(), face->GetDeflection(), limit);
            if (floor > face->GetDeflection()) {
              face->SetDeflection(floor);
              floored[static_cast<std::size_t>(i)] = 1;
            }
          } catch (const Standard_Failure&) {
            // BRepMesh's own deviation.
          }
        },
        !GetParameters().InParallel || model->FacesNb() < 8);
    add(&MeshReport::heal, start);
    return true;
  }

  bool PreProcessModel() override {
    const Clock::time_point start = Clock::now();
    const bool done = BRepMesh_Context::PreProcessModel();
    add(&MeshReport::check, start);
    return done;
  }

  bool DiscretizeFaces(const Message_ProgressRange& range) override {
    const Clock::time_point start = Clock::now();
    const bool done = BRepMesh_Context::DiscretizeFaces(range);
    add(&MeshReport::triangulate, start);
    if (m_report != nullptr) {
      const std::lock_guard<std::mutex> lock(m_shared->mutex);
      if (m_shared->abandoned) {
        (m_shared->overdue ? m_report->overdue : m_report->abandoned) += m_shared->left;
      }
    }
    return done;
  }

  bool PostProcessModel() override {
    const Clock::time_point start = Clock::now();
    const bool done = BRepMesh_Context::PostProcessModel();
    recordAsked();
    recordCoarser();
    add(&MeshReport::write, start);
    count();
    return done;
  }

  // Whether an allocation failed in a face's triangulation (mitcad#936).
  bool outOfMemory() const { return m_shared->out_of_memory.load(); }

  // The faces given up for their time (MeshShared::given_up), by their
  // index in the model, sorted.
  std::vector<int> givenUp() const {
    const std::lock_guard<std::mutex> lock(m_shared->mutex);
    std::vector<int> faces = m_shared->given_up;
    std::sort(faces.begin(), faces.end());
    return faces;
  }

private:
  void add(double MeshReport::*phase, Clock::time_point start) {
    if (m_report != nullptr) {
      m_report->*phase += milliseconds_since(start);
    }
  }

  // The deviation asked for (MeshOptions::linear_deflection) in the
  // triangulations this meshing made with the view's options (by size or
  // held), except those of the faces a floor raised or
  // that failed as asked and are coarser (CoarserFaceAlgo): the shape's deviation
  // by its size, the hold and BRepMesh's own raises (tolerances) are the
  // view's meshing of what was asked. Their edges' polygons keep the
  // deviation they were cut at.
  void recordAsked() {
    const occ::handle<IMeshData_Model>& model = GetModel();
    if (!m_record || model.IsNull() || GetParameters().Relative) {
      return;
    }
    const std::lock_guard<std::mutex> lock(m_shared->mutex);
    for (int i = 0; i < model->FacesNb(); ++i) {
      const IMeshData::IFaceHandle& face = model->GetFace(i);
      const auto index = static_cast<std::size_t>(i);
      if (face->IsSet(IMeshData_Reused) || face->IsSet(IMeshData_Failure) ||
          (index < m_floored.size() && m_floored[index] != 0) || m_shared->coarser.count(face.get()) != 0) {
        continue;
      }
      TopLoc_Location location;
      const occ::handle<Poly_Triangulation>& made = BRep_Tool::Triangulation(face->GetFace(), location);
      if (!made.IsNull() && made->Deflection() > m_asked) {
        made->Deflection(m_asked);
      }
    }
  }

  // The deviation, angle and least size that the coarser faces
  // (CoarserFaceAlgo) were made at, in their triangulations. Written here and
  // not by the algorithm: BRepMesh's post-processing sets every
  // triangulation's deviation to what it measures and its parameters to the
  // meshing's own, so a later meshing at those kept the coarser face as one
  // made as asked (mitcad#8122).
  void recordCoarser() {
    const std::lock_guard<std::mutex> lock(m_shared->mutex);
    const occ::handle<IMeshData_Model>& model = GetModel();
    if (model.IsNull() || m_shared->coarser.empty()) {
      return;
    }
    for (int i = 0; i < model->FacesNb(); ++i) {
      const IMeshData::IFaceHandle& face = model->GetFace(i);
      const auto found = m_shared->coarser.find(face.get());
      if (found == m_shared->coarser.end()) {
        continue;
      }
      TopLoc_Location location;
      const occ::handle<Poly_Triangulation>& made = BRep_Tool::Triangulation(face->GetFace(), location);
      if (!made.IsNull()) {
        const MeshShared::Coarser& used = found->second;
        made->Deflection(std::max(made->Deflection(), used.deviation));
        made->Parameters(new Poly_TriangulationParameters(used.deviation, used.angle, used.min_size));
      }
    }
  }

  // The faces kept, meshed and failed, by surface kind, and the slowest
  // (added to what the report has: one meshing per deviation,
  // mesh_all_in_place).
  void count() {
    const occ::handle<IMeshData_Model>& model = GetModel();
    if (m_report == nullptr || model.IsNull()) {
      return;
    }
    std::map<std::string, std::size_t> surfaces;
    for (int i = 0; i < model->FacesNb(); ++i) {
      const IMeshData::IFaceHandle& face = model->GetFace(i);
      ++m_report->faces;
      TopLoc_Location location;
      if (face->IsSet(IMeshData_Reused)) {
        ++m_report->kept;
      } else if (face->IsSet(IMeshData_Failure) || BRep_Tool::Triangulation(face->GetFace(), location).IsNull()) {
        ++m_report->failed;
      } else {
        ++m_report->meshed;
        ++surfaces[surface_name(face->GetSurface()->GetType())];
      }
    }
    for (const auto& [surface, count] : surfaces) {
      bool known = false;
      for (std::pair<std::string, std::size_t>& entry : m_report->meshed_by_surface) {
        if (entry.first == surface) {
          entry.second += count;
          known = true;
        }
      }
      if (!known) {
        m_report->meshed_by_surface.emplace_back(surface, count);
      }
    }
    m_report->planes_redone += m_shared->redone.load();
    const std::lock_guard<std::mutex> lock(m_shared->mutex);
    m_report->faces_redone += m_shared->other_base.size();
    m_report->faces_coarser += m_shared->coarser.size();
    const std::vector<MeshReport::FaceTime>& times = m_shared->times;
    if (m_report->every_face) {
      m_report->every_face_time.insert(m_report->every_face_time.end(), times.begin(), times.end());
    }
    std::vector<MeshReport::FaceTime>& slowest = m_report->slowest;
    slowest.insert(slowest.end(), times.begin(), times.end());
    std::sort(slowest.begin(), slowest.end(), [](const MeshReport::FaceTime& a, const MeshReport::FaceTime& b) {
      return a.milliseconds > b.milliseconds;
    });
    if (slowest.size() > 5) {
      slowest.resize(5);
    }
  }

  std::size_t m_faceTriangles;
  // MeshOptions::face_triangles when MeshOptions::hold_face_triangles, else 0.
  std::size_t m_heldTriangles;
  int m_smallCircles; // MeshOptions::small_circle_segments
  double m_asked; // MeshOptions::linear_deflection
  // Whether the faces made record m_asked (recordAsked: the view's options),
  // and which faces a floor raised (HealModel), which do not.
  bool m_record;
  std::vector<char> m_floored;
  MeshReport* m_report;
  MeshSharedPtr m_shared; // with the faces' workers and algorithms
};

// Faces the presentations' algorithm triangulated (presentation_faces_meshed).
std::atomic<std::size_t> g_presentationFaces{0};

// BRepMesh_IncrementalMesh with that context. A presentation's meshing
// (BoundedFactory) counts the faces it meshed and traces itself. An
// allocation that failed in a face's triangulation (the face is left
// failed) makes the meshing throw Error "triangulation: out of memory" once
// it ends (mitcad#936; geometry's operations report such failures alike),
// except a presentation's, which OCCT's viewer runs on the UI thread and
// which draws the faces it has.
class BoundedMesh : public BRepMesh_IncrementalMesh {
public:
  explicit BoundedMesh(const MeshOptions& options, MeshReport* report = nullptr, bool presentation = false)
      : m_options(options), m_report(report), m_presentation(presentation) {}

  using BRepMesh_IncrementalMesh::Perform;
  void Perform(const Message_ProgressRange& range = Message_ProgressRange()) override {
    MeshReport own;
    MeshReport* report = m_presentation ? &own : m_report;
    const Clock::time_point start = Clock::now();
    BoundedContext* context = new BoundedContext(m_options, report);
    const occ::handle<IMeshTools_Context> held = context;
    performWith(held, *context, range);
    if (report != nullptr) {
      report->total += milliseconds_since(start);
    }
    if (m_presentation) {
      // The view's meshes have a node at an apex for each triangle there
      // (apex_mesh.hpp, mitcad#5624), as mesh_in_place's.
      if ((GetStatusFlags() & IMeshData_UserBreak) == 0) {
        split_apex_nodes(Shape());
      }
      g_presentationFaces += own.meshed;
      if (mesh_tracing()) {
        std::fprintf(stderr, "mesh-trace: presentation %s\n", own.line().c_str());
      }
      return;
    }
    if (context->outOfMemory()) {
      throw Error("triangulation: out of memory");
    }
  }

private:
  // BRepMesh_IncrementalMesh::Perform with a context, except that the faces
  // the meshing gave up for their time (MeshOptions::face_seconds) count as
  // failed in the status flags instead of having theirs read (mitcad#3066):
  // a given-up face's thread goes on in the background and may still write
  // its face's flags (a failure, a stop), and BRepMesh read them on this
  // thread meanwhile. Their wires' flags are read as before: only the
  // model's healing, done before any face's triangulation, writes them.
  void performWith(const occ::handle<IMeshTools_Context>& held, const BoundedContext& context,
                   const Message_ProgressRange& range) {
    // BRepMesh_IncrementalMesh::initParameters.
    if (myParameters.Deflection < Precision::Confusion() || myParameters.Angle < Precision::Angular()) {
      throw Standard_NumericError("BRepMesh_IncrementalMesh::initParameters : invalid parameter value");
    }
    if (myParameters.DeflectionInterior < Precision::Confusion()) {
      myParameters.DeflectionInterior = myParameters.Deflection;
    }
    if (myParameters.MinSize < Precision::Confusion()) {
      myParameters.MinSize =
          std::max(IMeshTools_Parameters::RelMinSize() *
                       std::min(myParameters.Deflection, myParameters.DeflectionInterior),
                   Precision::Confusion());
    }
    if (myParameters.AngleInterior < Precision::Angular()) {
      myParameters.AngleInterior = 2.0 * myParameters.Angle;
    }
    held->SetShape(Shape());
    held->ChangeParameters() = myParameters;
    held->ChangeParameters().CleanModel = false;
    Message_ProgressScope scope(range, "Perform incmesh", 10);
    IMeshTools_MeshBuilder builder(held);
    builder.Perform(scope.Next(9));
    if (!scope.More()) {
      myStatus = IMeshData_UserBreak;
      return;
    }
    myStatus = IMeshData_NoError;
    const occ::handle<IMeshData_Model>& model = held->GetModel();
    if (!model.IsNull()) {
      const std::vector<int> givenUp = context.givenUp();
      for (int i = 0; i < model->FacesNb(); ++i) {
        const IMeshData::IFaceHandle& face = model->GetFace(i);
        if (std::binary_search(givenUp.begin(), givenUp.end(), i)) {
          myStatus |= IMeshData_Failure;
        } else {
          myStatus |= face->GetStatusMask();
        }
        for (int w = 0; w < face->WiresNb(); ++w) {
          myStatus |= face->GetWire(w)->GetStatusMask();
        }
      }
    }
    scope.Next(1);
    setDone();
  }

  MeshOptions m_options;
  MeshReport* m_report;
  bool m_presentation;
};

// A meshing's parameters for `options` at `deviation` (the shape's,
// shape_deviation).
IMeshTools_Parameters parameters_of(const MeshOptions& options, double deviation) {
  if (!(options.linear_deflection > 0.0) || !(options.angular_deflection > 0.0)) {
    throw Error("mesh deflections must be greater than zero");
  }
  IMeshTools_Parameters parameters;
  parameters.Deflection = std::max(deviation, options.linear_deflection);
  parameters.Angle = options.angular_deflection;
  if (options.interior_angle > 0.0) {
    parameters.AngleInterior = options.interior_angle;
  }
  parameters.Relative = options.relative;
  parameters.InParallel = true;
  if (options.section > 0.0 && !options.relative) {
    parameters.DeflectionInterior = std::max(parameters.Deflection, kSectionDeviation * options.section);
    parameters.MinSize = kSectionStep * options.section;
  }
  return parameters;
}

// The presentations' meshing algorithm (use_bounded_presentation_meshes):
// the drawer's deviation as the options' linear_deflection, its angle not
// taken (its curves'), planes by the default insertion.
class BoundedFactory : public BRepMesh_DiscretAlgoFactory {
public:
  static constexpr const char* kName = "MitcadBounded";

  explicit BoundedFactory(const MeshOptions& options) : BRepMesh_DiscretAlgoFactory(kName), m_options(options) {
    m_options.fast_planes = false;
    m_options.check_planes = false;
  }

  occ::handle<BRepMesh_DiscretRoot> CreateAlgorithm(const TopoDS_Shape& shape, double deviation,
                                                    double /*angle*/) override {
    MeshOptions options = m_options;
    if (deviation > 0.0) {
      options.linear_deflection = deviation;
    }
    occ::handle<BoundedMesh> mesher = new BoundedMesh(options, nullptr, true);
    try {
      mesher->ChangeParameters() = parameters_of(options, shape_deviation(shape, options));
    } catch (const Error&) {
      mesher->ChangeParameters().Deflection = deviation;
      mesher->ChangeParameters().Angle = options.angular_deflection;
    }
    mesher->ChangeParameters().InParallel = BRepMesh_IncrementalMesh::IsParallelDefault();
    mesher->SetShape(shape);
    return mesher;
  }

private:
  MeshOptions m_options;
};

} // namespace

bool mesh_tracing() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_MESH_TRACE") != 0 || value == nullptr) {
      return false;
    }
    std::free(value);
    return true;
#else
    return std::getenv("MITCAD_MESH_TRACE") != nullptr;
#endif
  }();
  return on;
}

std::size_t presentation_faces_meshed() { return g_presentationFaces.load(); }

std::size_t abandoned_faces() { return g_abandonedWorkers.load(); }

std::string MeshReport::line() const {
  char text[256];
  std::snprintf(text, sizeof text,
                "faces=%zu kept=%zu meshed=%zu failed=%zu build=%.1f edges=%.1f heal=%.1f check=%.1f "
                "triangulate=%.1f write=%.1f total=%.1f ms",
                faces, kept, meshed, failed, build, edges, heal, check, triangulate, write, total);
  std::string out = text;
  if (!meshed_by_surface.empty()) {
    out += "; meshed";
    for (std::size_t i = 0; i < meshed_by_surface.size(); ++i) {
      out += (i == 0 ? " " : ", ") + meshed_by_surface[i].first + " " + std::to_string(meshed_by_surface[i].second);
    }
  }
  if (!slowest.empty()) {
    out += "; slowest";
    for (std::size_t i = 0; i < slowest.size(); ++i) {
      std::snprintf(text, sizeof text, "%s %s wires=%d points=%d %.1f ms", i == 0 ? "" : ",",
                    slowest[i].surface.c_str(), slowest[i].wires, slowest[i].points, slowest[i].milliseconds);
      out += text;
    }
  }
  if (planes_redone > 0) {
    out += "; planes redone " + std::to_string(planes_redone);
  }
  if (faces_redone > 0) {
    out += "; faces redone " + std::to_string(faces_redone);
  }
  if (faces_coarser > 0) {
    out += "; faces coarser " + std::to_string(faces_coarser);
  }
  if (abandoned > 0) {
    out += "; abandoned " + std::to_string(abandoned);
  }
  if (overdue > 0) {
    out += "; overdue " + std::to_string(overdue);
  }
  if (torn > 0) {
    out += "; torn " + std::to_string(torn);
  }
  return out;
}

bool plane_area_fits(double triangulated, double boundary) {
  return std::isfinite(triangulated) && std::isfinite(boundary) &&
         std::abs(triangulated - boundary) <= std::max(kPlaneAreaRelative * std::abs(boundary), kPlaneAreaAbsolute);
}

PlaneMeshArea plane_mesh_area(const TopoDS_Face& face) {
  PlaneMeshArea area;
  if (face.IsNull() || BRepAdaptor_Surface(face, false).GetType() != GeomAbs_Plane) {
    return area;
  }
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> triangulation = BRep_Tool::Triangulation(face, location);
  if (triangulation.IsNull() || !triangulation->HasUVNodes()) {
    return area;
  }
  // Each wire's edges in the face's orientation, as the mesher links them
  // (a reversed face's wires run the other way round, which the areas'
  // own signs do not mind).
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  LoopAreas loops;
  for (TopExp_Explorer wires(forward, TopAbs_WIRE); wires.More(); wires.Next()) {
    loops.start_wire();
    for (TopExp_Explorer edges(wires.Current(), TopAbs_EDGE); edges.More(); edges.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
      if (edge.Orientation() != TopAbs_FORWARD && edge.Orientation() != TopAbs_REVERSED) {
        continue;
      }
      const occ::handle<Poly_PolygonOnTriangulation> polygon =
          BRep_Tool::PolygonOnTriangulation(edge, triangulation, location);
      if (polygon.IsNull()) {
        return PlaneMeshArea{};
      }
      const bool reversed = edge.Orientation() == TopAbs_REVERSED;
      for (int i = 1; i < polygon->NbNodes(); ++i) {
        const gp_XY p = triangulation->UVNode(polygon->Node(i)).XY();
        const gp_XY q = triangulation->UVNode(polygon->Node(i + 1)).XY();
        if (reversed) {
          loops.add(q, p);
        } else {
          loops.add(p, q);
        }
      }
    }
  }
  area.boundary = loops.area();
  area.triangles = covered_area(*triangulation);
  return area;
}

void use_fast_plane_algorithms_for_tests(const occ::handle<IMeshTools_MeshAlgoFactory>& factory) {
  const std::lock_guard<std::mutex> lock(g_fastPlanesMutex);
  g_fastPlanesForTests = factory;
}

void use_face_algorithms_for_tests(const occ::handle<IMeshTools_MeshAlgoFactory>& factory) {
  const std::lock_guard<std::mutex> lock(g_fastPlanesMutex);
  g_facesForTests = factory;
}

double face_deviation_floor(const TopoDS_Face& face, double deviation, std::size_t face_triangles) {
  if (face_triangles == 0 || face.IsNull()) {
    return 0.0;
  }
  // A cylinder or a cone: a turn round it in the bound's pieces (mitcad#438),
  // whatever its size, so that the faces of one cylinder agree.
  try {
    const double radius = round_radius(face);
    if (radius > 0.0) {
      const double floor = turn_deviation(radius, face_triangles);
      return floor > deviation ? floor : 0.0;
    }
  } catch (const Standard_Failure&) {
    return 0.0;
  }
  const auto limit = static_cast<double>(face_triangles);
  Bnd_Box box;
  BRepBndLib::Add(face, box, true);
  if (box.IsVoid() || box.IsOpen()) {
    return 0.0;
  }
  if (kTrianglesPerCurvature * kCurvaturePerDiagonal * std::sqrt(box.SquareExtent()) / limit <= deviation) {
    return 0.0;
  }
  return kTrianglesPerCurvature * curvature_integral(face) / limit;
}

double shape_deviation(const TopoDS_Shape& shape, const MeshOptions& options) {
  const double asked = options.linear_deflection;
  if (!(options.size_deviation > 0.0) || options.relative || !(asked > 0.0) || shape.IsNull()) {
    return asked;
  }
  Bnd_Box box;
  try {
    // From the geometry, not the triangulations: the same before and after
    // the shape is meshed.
    BRepBndLib::Add(shape.Located(TopLoc_Location()), box, false);
  } catch (const Standard_Failure&) {
    return asked;
  }
  if (box.IsVoid() || box.IsOpen()) {
    return asked;
  }
  const double sized = options.size_deviation * std::sqrt(box.SquareExtent());
  if (!std::isfinite(sized) || !(sized > asked)) {
    return asked;
  }
  if (options.size_deviation_max > 0.0 && sized >= options.size_deviation_max) {
    return std::max(asked, options.size_deviation_max);
  }
  // Steps of the square root of 2 up from the deviation asked for.
  const double steps = std::floor(2.0 * std::log2(sized / asked) + 1e-9);
  return asked * std::pow(2.0, steps / 2.0);
}

double small_circle_angle(double radius, double deviation, double angle, int segments) {
  if (segments <= 0 || !(radius > 0.0) || !(deviation > 0.0) || !std::isfinite(radius) || !std::isfinite(deviation)) {
    return angle;
  }
  // BRepMesh's step for the deviation (GCPnts_TangentialDeflection's arc
  // step at half the edge's deviation); a sag of the whole radius or more
  // allows any step.
  const double sag = 0.5 * deviation / radius;
  const double step = sag < 1.0 ? 2.0 * std::acos(1.0 - sag) : kPi;
  if (!(step > 0.5 * angle)) {
    return angle; // the deviation cuts it finer than the angle: as it is
  }
  // A hair over the step of `segments` pieces, so that a turn divided by it
  // rounds up to `segments` and not one more.
  const double least = 2.0 * kPi / static_cast<double>(segments) * (1.0 + 1e-9);
  return 2.0 * std::min(step, least);
}

bool has_triangulation(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    if (BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location).IsNull()) {
      return false;
    }
  }
  return true;
}

std::vector<gp_Pnt> polygon_points(const Poly_Triangulation& triangulation, const Poly_PolygonOnTriangulation& polygon,
                                   const TopLoc_Location& location) {
  std::vector<gp_Pnt> points;
  points.reserve(static_cast<std::size_t>(std::max(0, polygon.NbNodes())));
  const bool placed = !location.IsIdentity();
  const gp_Trsf placement = placed ? location.Transformation() : gp_Trsf();
  for (int i = 1; i <= polygon.NbNodes(); ++i) {
    const int node = polygon.Node(i);
    if (node < 1 || node > triangulation.NbNodes()) {
      // Not a polygon on this triangulation: no boundary of it.
      return {};
    }
    const gp_Pnt point = triangulation.Node(node);
    points.push_back(placed ? point.Transformed(placement) : point);
  }
  return points;
}

bool same_boundary(const std::vector<gp_Pnt>& a, const std::vector<gp_Pnt>& b) {
  if (a.size() != b.size() || a.empty()) {
    return false;
  }
  const std::size_t n = a.size();
  const auto along = [&a, &b, n](bool reversed) {
    for (std::size_t i = 0; i < n; ++i) {
      if (!(a[i].Distance(b[reversed ? n - 1 - i : i]) <= kBoundaryTolerance)) {
        return false;
      }
    }
    return true;
  };
  return along(false) || along(true);
}

double edges_apart(const TopoDS_Edge& first, const TopoDS_Edge& second) {
  try {
    if (!measurable(first) || !measurable(second)) {
      return 0.0;
    }
    const double touching = 2.0 * std::max(BRep_Tool::Tolerance(first), BRep_Tool::Tolerance(second));
    double distance = 0.0;
    if (many_curve_pieces(first, second)) {
      distance = distance_by_pieces(first, second, touching);
    } else {
      const BRepExtrema_DistShapeShape extrema(first, second);
      if (extrema.IsDone() && extrema.NbSolution() > 0) {
        distance = extrema.Value();
      }
    }
    return distance > touching ? distance : 0.0;
  } catch (const Standard_Failure&) {
    return 0.0;
  }
}

std::size_t torn_edges(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return 0;
  }
  // Each edge's boundaries on the triangulations of the faces it bounds.
  NCollection_DataMap<TopoDS_Shape, std::size_t, TopTools_ShapeMapHasher> index;
  std::vector<std::vector<std::vector<gp_Pnt>>> boundaries;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  for (int f = 1; f <= faces.Extent(); ++f) {
    const TopoDS_Face& face = TopoDS::Face(faces(f));
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation>& triangulation = BRep_Tool::Triangulation(face, location);
    if (triangulation.IsNull()) {
      continue;
    }
    std::vector<TopoDS_Shape> seen; // a seam's second use is the same boundary
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (BRep_Tool::Degenerated(edge) ||
          std::any_of(seen.begin(), seen.end(), [&edge](const TopoDS_Shape& known) { return known.IsSame(edge); })) {
        continue;
      }
      seen.push_back(edge);
      const occ::handle<Poly_PolygonOnTriangulation>& polygon =
          BRep_Tool::PolygonOnTriangulation(edge, triangulation, location);
      if (polygon.IsNull()) {
        continue;
      }
      const std::size_t* at = index.Seek(edge);
      if (at == nullptr) {
        at = index.Bound(edge, boundaries.size());
        boundaries.emplace_back();
      }
      boundaries[*at].push_back(polygon_points(*triangulation, *polygon, location));
    }
  }
  std::size_t torn = 0;
  for (const std::vector<std::vector<gp_Pnt>>& edge : boundaries) {
    for (std::size_t i = 1; i < edge.size(); ++i) {
      if (!same_boundary(edge.front(), edge[i])) {
        ++torn;
        break;
      }
    }
  }
  return torn;
}

namespace {

// What makes a face's triangulation valid for another face
// (reuse_triangulations): its surface and each edge's geometry, compared
// by identity (the copies an operation makes share them), and the edges'
// end points by value.
struct EdgeKey {
  // Which edge it is in its face (not compared): an edge may bound a face
  // twice in other placements (a prism's side between its base's edge
  // and the same edge moved to the top), with a polygon for each.
  const TopoDS_TShape* tshape = nullptr;
  TopLoc_Location placement; // compared
  TopAbs_Orientation orientation = TopAbs_FORWARD;
  const Geom_Curve* curve = nullptr;
  TopLoc_Location location;
  double first = 0.0;
  double last = 0.0;
  const Geom2d_Curve* pcurve = nullptr;
  const Geom2d_Curve* pcurve2 = nullptr; // a seam's other
  gp_Pnt start;
  gp_Pnt end;
  bool degenerated = false;

  bool same(const EdgeKey& other) const {
    return orientation == other.orientation && placement.IsEqual(other.placement) && curve == other.curve &&
           location.IsEqual(other.location) &&
           first == other.first && last == other.last && pcurve == other.pcurve && pcurve2 == other.pcurve2 &&
           start.X() == other.start.X() && start.Y() == other.start.Y() && start.Z() == other.start.Z() &&
           end.X() == other.end.X() && end.Y() == other.end.Y() && end.Z() == other.end.Z() &&
           degenerated == other.degenerated;
  }
};

struct FaceKey {
  TopoDS_Face face; // located as explored
  const Geom_Surface* surface = nullptr;
  TopLoc_Location location;
  bool natural = false;
  std::vector<EdgeKey> edges; // in the face's order, each sub-shape once

  bool same(const FaceKey& other) const {
    if (surface != other.surface || !location.IsEqual(other.location) || natural != other.natural ||
        edges.size() != other.edges.size()) {
      return false;
    }
    for (std::size_t i = 0; i < edges.size(); ++i) {
      if (!edges[i].same(other.edges[i])) {
        return false;
      }
    }
    return true;
  }
};

FaceKey face_key(const TopoDS_Face& face) {
  FaceKey key;
  key.face = face;
  TopLoc_Location location;
  key.surface = BRep_Tool::Surface(face, location).get();
  key.location = location;
  key.natural = BRep_Tool::NaturalRestriction(face);
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (std::any_of(key.edges.begin(), key.edges.end(), [&edge](const EdgeKey& seen) {
          return seen.tshape == edge.TShape().get() && seen.placement.IsEqual(edge.Location());
        })) {
      continue; // a seam's second use
    }
    EdgeKey e;
    e.tshape = edge.TShape().get();
    e.placement = edge.Location();
    e.orientation = edge.Orientation();
    TopLoc_Location curve_location;
    e.curve = BRep_Tool::Curve(edge, curve_location, e.first, e.last).get();
    e.location = curve_location;
    // The edge's parameter curve on the face; none on a plane, where it is
    // the curve's, compared already (OCCT makes one anew from it when the
    // edge stores none, and a copy may store it).
    const bool plane = key.surface != nullptr && key.surface->IsKind(STANDARD_TYPE(Geom_Plane));
    const auto stored = [&edge, &face, plane](TopAbs_Orientation orientation) -> const Geom2d_Curve* {
      if (plane) {
        return nullptr;
      }
      double f = 0.0;
      double l = 0.0;
      bool kept = false;
      const occ::handle<Geom2d_Curve> pcurve =
          BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Oriented(orientation)), face, f, l, &kept);
      return kept ? pcurve.get() : nullptr;
    };
    e.pcurve = stored(TopAbs_FORWARD);
    e.pcurve2 = BRep_Tool::IsClosed(edge, face) ? stored(TopAbs_REVERSED) : nullptr;
    TopoDS_Vertex v1;
    TopoDS_Vertex v2;
    TopExp::Vertices(edge, v1, v2);
    if (!v1.IsNull()) {
      e.start = BRep_Tool::Pnt(v1);
    }
    if (!v2.IsNull()) {
      e.end = BRep_Tool::Pnt(v2);
    }
    e.degenerated = BRep_Tool::Degenerated(edge);
    key.edges.push_back(e);
  }
  return key;
}

// The edge's polygons on the triangulation of the face (two for a seam),
// or false when it has none there.
bool polygons_of(const TopoDS_Edge& edge, const occ::handle<Poly_Triangulation>& triangulation,
                 const TopLoc_Location& location, occ::handle<Poly_PolygonOnTriangulation>& first,
                 occ::handle<Poly_PolygonOnTriangulation>& second) {
  const auto* tedge = static_cast<const BRep_TEdge*>(edge.TShape().get());
  const TopLoc_Location relative = location.Predivided(edge.Location());
  for (const occ::handle<BRep_CurveRepresentation>& representation : tedge->Curves()) {
    if (representation->IsPolygonOnTriangulation(triangulation, relative)) {
      first = representation->PolygonOnTriangulation();
      if (representation->IsPolygonOnClosedTriangulation()) {
        second = representation->PolygonOnTriangulation2();
      }
      return !first.IsNull();
    }
  }
  return false;
}

// A copy of what a triangulation holds of the face (nodes, parameters,
// triangles, deviation), without the normals a presentation may be adding
// to the original meanwhile, its nodes moved by `move` (from the donor
// face's frame to the target's, mitcad#1243). Null for a move that mirrors
// or scales: the copy's triangles would turn the other way round, or its
// deviation would not be the donor's.
occ::handle<Poly_Triangulation> copy_triangulation(const occ::handle<Poly_Triangulation>& source,
                                                   const TopLoc_Location& move) {
  const bool moved = !move.IsIdentity();
  const gp_Trsf trsf = moved ? move.Transformation() : gp_Trsf();
  if (moved && (trsf.IsNegative() || std::abs(std::abs(trsf.ScaleFactor()) - 1.0) > 1e-12)) {
    return occ::handle<Poly_Triangulation>();
  }
  occ::handle<Poly_Triangulation> copy =
      new Poly_Triangulation(source->NbNodes(), source->NbTriangles(), source->HasUVNodes(), false);
  for (int i = 1; i <= source->NbNodes(); ++i) {
    copy->SetNode(i, moved ? source->Node(i).Transformed(trsf) : source->Node(i));
    if (source->HasUVNodes()) {
      copy->SetUVNode(i, source->UVNode(i));
    }
  }
  for (int i = 1; i <= source->NbTriangles(); ++i) {
    copy->SetTriangle(i, source->Triangle(i));
  }
  copy->Deflection(source->Deflection());
  copy->Parameters(source->Parameters());
  return copy;
}

// How many nodes of a triangulation triangulation_lies_on checks at most
// (spread over them, and the last).
constexpr int kCheckedNodes = 64;

// Whether a triangulation, given to the face, lies on it: each node checked
// (kCheckedNodes), placed by the face's location as the view places it, on
// the face's surface at the node's parameters, within twice the largest
// tolerance of the face, its edges and its vertices (an edge's nodes lie
// on its curve); a triangulation without parameters, its nodes inside the
// face's bounds so widened. One without nodes or triangles does not.
bool triangulation_lies_on(const TopoDS_Face& face, const Poly_Triangulation& triangulation) {
  const int nodes = triangulation.NbNodes();
  if (nodes <= 0 || triangulation.NbTriangles() <= 0) {
    return false;
  }
  double tolerance = std::max(BRep_Tool::Tolerance(face), Precision::Confusion());
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
  }
  for (TopExp_Explorer it(face, TopAbs_VERTEX); it.More(); it.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
  }
  tolerance *= 2.0;
  std::vector<int> checked;
  const int step = std::max(1, nodes / kCheckedNodes);
  for (int i = 1; i <= nodes; i += step) {
    checked.push_back(i);
  }
  if (checked.back() != nodes) {
    checked.push_back(nodes);
  }
  TopLoc_Location placed;
  const occ::handle<Geom_Surface>& surface = BRep_Tool::Surface(face, placed);
  // A mesh body's face has no surface: its UV nodes are texture
  // coordinates (mitcad#1862), not parameters, and its nodes are checked
  // against its bounds.
  if (triangulation.HasUVNodes() && !surface.IsNull()) {
    // The surface's points in the triangulation's frame, the face's.
    const gp_Trsf to_nodes = placed.Predivided(face.Location()).Transformation();
    for (const int i : checked) {
      const gp_Pnt2d uv = triangulation.UVNode(i);
      const gp_Pnt on = surface->Value(uv.X(), uv.Y()).Transformed(to_nodes);
      if (!(on.Distance(triangulation.Node(i)) <= tolerance)) {
        return false;
      }
    }
    return true;
  }
  Bnd_Box bounds;
  BRepBndLib::Add(face, bounds, false);
  if (bounds.IsVoid()) {
    return false;
  }
  bounds.Enlarge(tolerance);
  const gp_Trsf placement = face.Location().Transformation();
  for (const int i : checked) {
    if (bounds.IsOut(triangulation.Node(i).Transformed(placement))) {
      return false;
    }
  }
  return true;
}

// Gives `face` a copy of the donor face's triangulation and of its edges'
// polygons; false (nothing written) when an edge has no polygon there, or
// when the copy, in the target face's frame, does not lie on the target
// face (triangulation_lies_on): the meshing that follows meshes it then.
bool reuse_face(const FaceKey& target, const FaceKey& donor) {
  TopLoc_Location donor_location;
  const occ::handle<Poly_Triangulation>& source = BRep_Tool::Triangulation(donor.face, donor_location);
  if (source.IsNull()) {
    return false;
  }
  struct Polygons {
    occ::handle<Poly_PolygonOnTriangulation> first;
    occ::handle<Poly_PolygonOnTriangulation> second;
  };
  std::vector<Polygons> polygons(donor.edges.size());
  std::vector<TopoDS_Edge> donor_edges(donor.edges.size());
  std::vector<TopoDS_Edge> target_edges(target.edges.size());
  const auto edges_of = [](const FaceKey& key, std::vector<TopoDS_Edge>& edges) {
    for (TopExp_Explorer it(key.face, TopAbs_EDGE); it.More(); it.Next()) {
      for (std::size_t i = 0; i < key.edges.size(); ++i) {
        const EdgeKey& e = key.edges[i];
        const TopoDS_Shape& edge = it.Current();
        if (e.tshape == edge.TShape().get() && e.placement.IsEqual(edge.Location()) && edges[i].IsNull()) {
          edges[i] = TopoDS::Edge(it.Current());
        }
      }
    }
  };
  edges_of(donor, donor_edges);
  edges_of(target, target_edges);
  for (std::size_t i = 0; i < donor_edges.size(); ++i) {
    if (donor_edges[i].IsNull() || target_edges[i].IsNull() ||
        !polygons_of(donor_edges[i], source, donor_location, polygons[i].first, polygons[i].second)) {
      return false;
    }
  }
  // A triangulation's nodes are in its face's frame (the face's location
  // places them), and the same surface placed alike may be placed by the
  // face in the donor and by the surface in the target (mitcad#1243): a
  // prism's top is its base's face moved up by its location, and a
  // boolean that rebuilds it keeps the move in the surface's placement.
  // Copied as they were, the top's nodes stayed where the base is: the top
  // was drawn and picked there, over the bottom, and missing above. Moved
  // from the donor's frame into the target's, they lie on the face.
  const TopLoc_Location move = donor_location.Predivided(target.face.Location());
  const occ::handle<Poly_Triangulation> copy = copy_triangulation(source, move);
  if (copy.IsNull() || !triangulation_lies_on(target.face, *copy)) {
    return false;
  }
  BRep_Builder builder;
  builder.UpdateFace(target.face, copy);
  TopLoc_Location location;
  BRep_Tool::Triangulation(target.face, location);
  for (std::size_t i = 0; i < target_edges.size(); ++i) {
    if (polygons[i].second.IsNull()) {
      builder.UpdateEdge(target_edges[i], polygons[i].first->Copy(), copy, location);
    } else {
      builder.UpdateEdge(target_edges[i], polygons[i].first->Copy(), polygons[i].second->Copy(), copy, location);
    }
  }
  return true;
}

} // namespace

std::size_t reuse_triangulations(const TopoDS_Shape& shape, const std::vector<TopoDS_Shape>& donors) {
  if (shape.IsNull() || donors.empty()) {
    return 0;
  }
  std::vector<FaceKey> wanted;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (BRep_Tool::Triangulation(face, location).IsNull() && !BRep_Tool::Surface(face, location).IsNull()) {
      wanted.push_back(face_key(face));
    }
  }
  if (wanted.empty()) {
    return 0;
  }
  // The donors' meshed faces by their surface.
  std::unordered_map<const Geom_Surface*, std::vector<FaceKey>> offered;
  std::unordered_map<const Geom_Surface*, bool> needed;
  for (const FaceKey& key : wanted) {
    needed[key.surface] = true;
  }
  for (const TopoDS_Shape& donor : donors) {
    if (donor.IsNull()) {
      continue;
    }
    for (TopExp_Explorer it(donor, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Current());
      TopLoc_Location location;
      const Geom_Surface* surface = BRep_Tool::Surface(face, location).get();
      if (surface != nullptr && needed.count(surface) > 0 && !BRep_Tool::Triangulation(face, location).IsNull()) {
        offered[surface].push_back(face_key(face));
      }
    }
  }
  std::size_t reused = 0;
  std::vector<const TopoDS_TShape*> done;
  for (const FaceKey& key : wanted) {
    if (std::find(done.begin(), done.end(), key.face.TShape().get()) != done.end()) {
      continue; // the same face again in another placement
    }
    const auto found = offered.find(key.surface);
    if (found == offered.end()) {
      continue;
    }
    for (const FaceKey& candidate : found->second) {
      if (key.same(candidate) && reuse_face(key, candidate)) {
        done.push_back(key.face.TShape().get());
        ++reused;
        break;
      }
    }
  }
  return reused;
}

std::size_t reusable_faces(const TopoDS_Shape& shape, const std::vector<TopoDS_Shape>& donors) {
  if (shape.IsNull()) {
    return 0;
  }
  const auto surface_of = [](const TopoDS_Face& face) -> const Geom_Surface* {
    TopLoc_Location location;
    return BRep_Tool::Surface(face, location).get();
  };
  std::unordered_set<const Geom_Surface*> needed;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    if (const Geom_Surface* surface = surface_of(TopoDS::Face(it.Current())); surface != nullptr) {
      needed.insert(surface);
    }
  }
  // The donors' meshed faces on those surfaces, by their first edge's curve:
  // a plane that thousands of a drawing's islands lie on is one surface, and
  // same faces have the same curves in the same order.
  const auto first_curve = [](const FaceKey& key) -> const Geom_Curve* {
    return key.edges.empty() ? nullptr : key.edges.front().curve;
  };
  std::unordered_set<const Geom_Surface*> on_offer;
  std::unordered_map<const Geom_Curve*, std::vector<FaceKey>> offered;
  for (const TopoDS_Shape& donor : donors) {
    if (donor.IsNull()) {
      continue;
    }
    for (TopExp_Explorer it(donor, TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Current());
      const Geom_Surface* surface = surface_of(face);
      TopLoc_Location location;
      if (needed.count(surface) > 0 && !BRep_Tool::Triangulation(face, location).IsNull()) {
        on_offer.insert(surface);
        FaceKey key = face_key(face);
        const Geom_Curve* curve = first_curve(key);
        offered[curve].push_back(std::move(key));
      }
    }
  }
  std::size_t reusable = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More() && !on_offer.empty(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    if (on_offer.count(surface_of(face)) == 0) {
      continue;
    }
    const FaceKey key = face_key(face);
    const auto found = offered.find(first_curve(key));
    if (found != offered.end() && std::any_of(found->second.begin(), found->second.end(),
                                              [&key](const FaceKey& other) { return key.same(other); })) {
      ++reusable;
    }
  }
  return reusable;
}

bool triangulation_on_face(const TopoDS_Face& face) {
  if (face.IsNull()) {
    return false;
  }
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation>& triangulation = BRep_Tool::Triangulation(face, location);
  return !triangulation.IsNull() && triangulation_lies_on(face, *triangulation);
}

void use_bounded_presentation_meshes(const MeshOptions& options) {
  BRepMesh_DiscretAlgoFactory::UnregisterFactory(BoundedFactory::kName);
  BRepMesh_DiscretAlgoFactory::RegisterFactory(new BoundedFactory(options), true);
  BRepMesh_DiscretFactory::Get().SetDefaultName(BoundedFactory::kName);
}

namespace {

bool has_surfaceless_face(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    if (BRep_Tool::Surface(TopoDS::Face(it.Current()), location).IsNull()) {
      return true;
    }
  }
  return false;
}

} // namespace

bool is_mesh(const TopoDS_Shape& shape) {
  bool any = false;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    TopLoc_Location location;
    if (!BRep_Tool::Surface(TopoDS::Face(it.Current()), location).IsNull()) {
      return false;
    }
    any = true;
  }
  return any;
}

TopoDS_Shape triangulate(const TopoDS_Shape& shape, const MeshOptions& options, const Message_ProgressRange& range) {
  if (shape.IsNull()) {
    throw Error("cannot triangulate a null shape");
  }
  IMeshTools_Parameters parameters = parameters_of(options, options.linear_deflection);
  if (has_surfaceless_face(shape)) {
    return shape;
  }
  parameters = parameters_of(options, shape_deviation(shape, options));
  // A topology copy without triangulations: the original keeps its own.
  const TopoDS_Shape copy = BRepBuilderAPI_Copy(shape, false, false).Shape();
  BoundedMesh mesher(options);
  mesher.SetShape(copy);
  mesher.ChangeParameters() = parameters;
  mesher.Perform(range);
  if ((mesher.GetStatusFlags() & IMeshData_UserBreak) != 0) {
    throw Cancelled();
  }
  if (!mesher.IsDone()) {
    throw Error("triangulation failed");
  }
  return copy;
}

bool mesh_in_place(const TopoDS_Shape& shape, const MeshOptions& options, const Message_ProgressRange& range,
                   MeshReport* report) {
  if (shape.IsNull()) {
    throw Error("cannot triangulate a null shape");
  }
  IMeshTools_Parameters parameters = parameters_of(options, options.linear_deflection);
  if (has_surfaceless_face(shape)) {
    return true;
  }
  parameters = parameters_of(options, shape_deviation(shape, options));
  BoundedMesh mesher(options, report);
  mesher.SetShape(shape);
  mesher.ChangeParameters() = parameters;
  mesher.Perform(range);
  if ((mesher.GetStatusFlags() & IMeshData_UserBreak) != 0) {
    return false;
  }
  // A node at an apex for each triangle there, for the view's shading
  // (apex_mesh.hpp, mitcad#5624); after the meshing ended, when no face's
  // thread writes into the shape any more.
  split_apex_nodes(shape);
  return true;
}

std::size_t mesh_all_in_place(const std::vector<TopoDS_Shape>& shapes, const MeshOptions& options,
                              const Message_ProgressRange& range, MeshReport* report) {
  parameters_of(options, options.linear_deflection); // throws for options that mesh nothing
  std::size_t meshed = 0;
  // The shapes by the deviation they mesh with (shape_deviation,
  // mitcad#1275), the finest first, each deviation's in one compound: it
  // holds their own sub-shapes (TShapes), so BRepMesh triangulates the
  // shapes' faces themselves, each face once (BRepMesh_ShapeExplorer skips
  // a face met again in another placement, and commits the edges' polygons
  // on one thread); a face shared with a shape of a coarser deviation keeps
  // the finer triangulation it has by then.
  std::vector<const TopoDS_Shape*> joined;
  std::map<double, std::vector<const TopoDS_Shape*>> groups;
  for (const TopoDS_Shape& shape : shapes) {
    if (shape.IsNull()) {
      continue;
    }
    if (has_surfaceless_face(shape)) {
      ++meshed; // left as it is, as mesh_in_place leaves it
      continue;
    }
    joined.push_back(&shape);
    groups[shape_deviation(shape, options)].push_back(&shape);
  }
  if (joined.empty()) {
    return meshed;
  }
  Message_ProgressScope scope(range, nullptr, static_cast<double>(groups.size() + 1));
  std::vector<const TopoDS_Shape*> left; // of the meshings that threw
  bool stopped = false;
  BRep_Builder builder;
  for (const auto& [deviation, members] : groups) {
    if (scope.UserBreak()) {
      stopped = true;
      break;
    }
    TopoDS_Compound all;
    builder.MakeCompound(all);
    for (const TopoDS_Shape* shape : members) {
      builder.Add(all, *shape);
    }
    try {
      BoundedMesh mesher(options, report);
      mesher.SetShape(all);
      mesher.ChangeParameters() = parameters_of(options, deviation);
      mesher.Perform(scope.Next());
      if ((mesher.GetStatusFlags() & IMeshData_UserBreak) != 0 || scope.UserBreak()) {
        stopped = true;
        break;
      }
      // As mesh_in_place (apex_mesh.hpp, mitcad#5624).
      for (const TopoDS_Shape* shape : members) {
        split_apex_nodes(*shape);
      }
    } catch (const Standard_Failure&) {
      left.insert(left.end(), members.begin(), members.end());
    } catch (const std::exception&) {
      left.insert(left.end(), members.begin(), members.end());
    }
  }
  if (stopped) {
    // The shapes whose faces were all meshed by then.
    for (const TopoDS_Shape* shape : joined) {
      meshed += has_triangulation(*shape) ? 1 : 0;
    }
    return meshed;
  }
  meshed += joined.size() - left.size();
  if (left.empty()) {
    return meshed;
  }
  // A joint meshing threw: the shapes it did not finish one by one, so that
  // one shape OCCT fails on leaves only itself without triangulations.
  Message_ProgressScope each(scope.Next(), nullptr, static_cast<double>(left.size()));
  for (const TopoDS_Shape* shape : left) {
    if (each.UserBreak()) {
      break;
    }
    const Message_ProgressRange step = each.Next();
    if (has_triangulation(*shape)) {
      ++meshed;
      continue;
    }
    try {
      if (mesh_in_place(*shape, options, step)) {
        ++meshed;
      }
    } catch (const Standard_Failure&) {
      // Left as it is.
    } catch (const std::exception&) {
    }
  }
  return meshed;
}

MeshStats mesh_stats(const TopoDS_Shape& shape) {
  MeshStats stats;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    ++stats.faces;
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> mesh =
        BRep_Tool::Triangulation(TopoDS::Face(it.Current()), location);
    if (!mesh.IsNull()) {
      stats.triangles += static_cast<std::size_t>(mesh->NbTriangles());
      stats.nodes += static_cast<std::size_t>(mesh->NbNodes());
    }
  }
  return stats;
}

TopoDS_Shape mesh_body(const occ::handle<Poly_Triangulation>& triangulation) {
  if (triangulation.IsNull() || triangulation->NbTriangles() == 0) {
    throw Error("empty triangulation");
  }
  TopoDS_Face face;
  BRep_Builder().MakeFace(face, triangulation);
  return face;
}

namespace {

// Vertices merged within a tolerance: each goes into a grid cell of the
// tolerance's size and is looked up in the cells around its own.
class VertexMerger {
public:
  VertexMerger(double tolerance, std::vector<std::array<double, 3>>& vertices)
      : m_tolerance(tolerance), m_vertices(vertices) {}

  std::uint32_t add(const gp_Pnt& p) {
    const Cell cell{key(p.X()), key(p.Y()), key(p.Z())};
    for (std::int64_t dx = -1; dx <= 1; ++dx) {
      for (std::int64_t dy = -1; dy <= 1; ++dy) {
        for (std::int64_t dz = -1; dz <= 1; ++dz) {
          const auto found = m_cells.find(Cell{cell.x + dx, cell.y + dy, cell.z + dz});
          if (found == m_cells.end()) {
            continue;
          }
          for (const std::uint32_t index : found->second) {
            const std::array<double, 3>& q = m_vertices[index];
            const double d2 = (p.X() - q[0]) * (p.X() - q[0]) + (p.Y() - q[1]) * (p.Y() - q[1]) +
                              (p.Z() - q[2]) * (p.Z() - q[2]);
            if (d2 <= m_tolerance * m_tolerance) {
              return index;
            }
          }
        }
      }
    }
    const auto index = static_cast<std::uint32_t>(m_vertices.size());
    m_vertices.push_back({p.X(), p.Y(), p.Z()});
    m_cells[cell].push_back(index);
    return index;
  }

private:
  struct Cell {
    std::int64_t x;
    std::int64_t y;
    std::int64_t z;
    bool operator==(const Cell& other) const { return x == other.x && y == other.y && z == other.z; }
  };
  struct CellHash {
    std::size_t operator()(const Cell& c) const {
      const auto mix = [](std::uint64_t h, std::int64_t v) {
        return (h ^ static_cast<std::uint64_t>(v)) * 0x100000001b3ull;
      };
      return static_cast<std::size_t>(mix(mix(mix(0xcbf29ce484222325ull, c.x), c.y), c.z));
    }
  };

  std::int64_t key(double v) const { return static_cast<std::int64_t>(std::floor(v / m_tolerance)); }

  double m_tolerance;
  std::vector<std::array<double, 3>>& m_vertices;
  std::unordered_map<Cell, std::vector<std::uint32_t>, CellHash> m_cells;
};

} // namespace

FaceError::FaceError(int index, std::string surface)
    : Error(face_error_message("face " + std::to_string(index), surface)), m_index(index),
      m_surface(std::move(surface)) {}

std::string face_error_message(const std::string& face, const std::string& surface) {
  return "a face could not be triangulated: " + face + " (" + surface + ")";
}

FaceError untriangulated_face(const TopoDS_Shape& shape, const TopoDS_Face& face) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  std::string surface = "unknown";
  try {
    surface = surface_name(BRepAdaptor_Surface(face, false).GetType());
  } catch (const Standard_Failure&) {
    // Its kind cannot be told.
  }
  return FaceError(faces.FindIndex(face) - 1, surface);
}

namespace {

// Whether the face has a surface: a mesh body's has none.
bool has_surface(const TopoDS_Face& face) {
  TopLoc_Location location;
  return !BRep_Tool::Surface(face, location).IsNull();
}

} // namespace

IndexedMesh indexed_mesh(const TopoDS_Shape& shape, const MeshOptions& options, const Message_ProgressRange& range) {
  const TopoDS_Shape meshed = triangulate(shape, options, range);
  IndexedMesh mesh;
  VertexMerger merger(1e-6, mesh.vertices);
  std::vector<std::uint32_t> nodes;
  // The faces' indices (mitcad#2385): the copy's faces are in the shape's
  // order.
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(meshed, TopAbs_FACE, faces);
  for (TopExp_Explorer it(meshed, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    const int found = faces.FindIndex(face);
    const std::uint32_t index = found > 0 ? static_cast<std::uint32_t>(found - 1) : 0U;
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> triangulation = BRep_Tool::Triangulation(face, location);
    if (triangulation.IsNull()) {
      throw untriangulated_face(meshed, face);
    }
    const gp_Trsf placement = location.Transformation();
    const bool measured = options.measured && triangulation->HasUVNodes() && has_surface(face);
    FaceTriangles own = placed_triangles(*triangulation, location, measured);
    if (measured) {
      const std::size_t added = hold_deviation(face, own, options.linear_deflection);
      if (added > 0 && mesh_tracing()) {
        std::fprintf(stderr, "mesh-trace: face %u held to %.4g mm: %zu points added to %d\n", index,
                     options.linear_deflection, added, triangulation->NbNodes());
      }
    }
    nodes.clear();
    for (const gp_Pnt& p : own.points) {
      nodes.push_back(merger.add(p));
    }
    // A face's triangles follow its surface's normal: turned round where
    // the face is reversed, or mirrored by its placement.
    const bool turned = (face.Orientation() == TopAbs_REVERSED) != placement.IsNegative();
    for (auto [a, b, c] : own.triangles) {
      if (turned) {
        std::swap(b, c);
      }
      const std::array<std::uint32_t, 3> triangle{nodes[static_cast<std::size_t>(a)],
                                                  nodes[static_cast<std::size_t>(b)],
                                                  nodes[static_cast<std::size_t>(c)]};
      if (triangle[0] == triangle[1] || triangle[1] == triangle[2] || triangle[2] == triangle[0]) {
        continue; // collapsed by the merge
      }
      mesh.triangles.push_back(triangle);
      mesh.faces.push_back(index);
    }
  }
  return mesh;
}

} // namespace mitcad::io
