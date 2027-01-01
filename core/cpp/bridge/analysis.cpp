// SPDX-License-Identifier: MIT
#include "bridge/analysis.hpp"

#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <exception>
#include <functional>
#include <limits>
#include <map>
#include <memory>
#include <mutex>
#include <numeric>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <Extrema_ExtPC.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <gp.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Extrema_GenLocateExtPS.hxx>
#include <Extrema_POnSurf.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepClass_FClassifier.hxx>
#include <BRepClass_FaceExplorer.hxx>
#include <BRepGProp_Face.hxx>
#include <IntCurvesFace_Intersector.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Lin.hxx>
#include <gp_Circ.hxx>
#include <ElCLib.hxx>
#include <ElSLib.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Builder.hxx>
#include <Poly_Triangulation.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Tool.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pnt2d.hxx>
#include <IntCurveSurface_TransitionOnCurve.hxx>
#include <Precision.hxx>
#include <TopAbs_State.hxx>
#include <OSD_Parallel.hxx>
// OSD_Parallel.hxx brings in windows.h on Windows, whose empty near and far
// macros would remove those names below.
#ifdef near
#undef near
#endif
#ifdef far
#undef far
#endif

#include "mitcad/analysis/compare.hpp"
#include "mitcad/analysis/measure.hpp"
#include "mitcad/analysis/properties.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/datum.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/reference.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/transform.hpp"
#include "mitcad/io/mesh.hpp"
#include "mitcad/io/step.hpp"
#include "mitcad_bridge/kernel/analysis.h"

namespace mitcad::bridge {
namespace {

// A point this near a face is on the boundary (boundary_distances).
constexpr double kOnBoundary = 1.0e-6;

// A point this near a face has its distance to that face, though another
// may be nearer still (boundary_distances): the import tells points on
// the boundary from others by 1e-4 mm and more.
constexpr double kNearBoundary = 1.0e-5;

std::array<double, 3> xyz(const analysis::Vec3& v) { return {v.x, v.y, v.z}; }

analysis::Vec3 vec(const std::array<double, 3>& v) { return {v[0], v[1], v[2]}; }

TopoDS_Shape compound(const std::vector<TopoDS_Shape>& shapes) {
  if (shapes.size() == 1) {
    return shapes.front();
  }
  BRep_Builder builder;
  TopoDS_Compound result;
  builder.MakeCompound(result);
  for (const TopoDS_Shape& shape : shapes) {
    builder.Add(result, shape);
  }
  return result;
}

// What a selection resolves to: one sub-shape, or a compound of all the
// pieces a name means.
struct Selected {
  TopoDS_Shape shape;
  std::string kind;
  std::size_t count = 1;
  // The edge's index in the body, of one edge selected by its name; -1 else.
  int edge = -1;
};

const char* kind_of(const TopoDS_Shape& shape) {
  switch (shape.ShapeType()) {
  case TopAbs_FACE:
    return "face";
  case TopAbs_EDGE:
    return "edge";
  case TopAbs_VERTEX:
    return "vertex";
  default:
    return "body";
  }
}

Selected select(const geometry::Shape& shape, const std::string& name) {
  if (shape.occt().IsNull()) {
    throw std::runtime_error("the body has no shape");
  }
  if (name.empty()) {
    return {shape.occt(), kind_of(shape.occt()), 1, -1};
  }
  Selected result;
  std::vector<TopoDS_Shape> found;
  if (name.rfind("E{", 0) == 0) {
    result.kind = "edge";
    const std::vector<int> edges = shape.find_edges(name);
    for (const int i : edges) {
      found.push_back(shape.edge(i));
    }
    result.edge = edges.size() == 1 ? edges.front() : -1;
  } else if (name.rfind("V{", 0) == 0) {
    result.kind = "vertex";
    for (const int i : shape.find_vertices(name)) {
      found.push_back(shape.vertex(i));
    }
  } else {
    result.kind = "face";
    for (const int i : shape.find_faces(name)) {
      found.push_back(shape.face(i));
    }
  }
  if (found.empty()) {
    throw std::runtime_error("the body has no " + result.kind + " " + name);
  }
  result.count = found.size();
  result.shape = compound(found);
  return result;
}

// The circle of one measured face or edge: the stored one, or the one
// MitCad recognises within 1e-6 mm in a face or edge stored as another type
// (mitcad#6252: the B-spline walls and rims of holes showed no diameter), as
// face_geometry and edge_geometry read it.
std::optional<analysis::Circle> measured_circle(const TopoDS_Shape& shape) {
  if (const std::optional<analysis::Circle> stored = analysis::circle(shape)) {
    return stored;
  }
  if (shape.ShapeType() == TopAbs_EDGE) {
    const std::optional<geometry::EdgeCircle> found = geometry::edge_circle(TopoDS::Edge(shape));
    if (!found) {
      return std::nullopt;
    }
    const gp_Pnt center = found->circle.Location();
    const gp_Dir axis = found->circle.Axis().Direction();
    analysis::Circle result;
    result.center = {center.X(), center.Y(), center.Z()};
    result.axis = {axis.X(), axis.Y(), axis.Z()};
    result.radius = found->circle.Radius();
    result.sweep = found->sweep;
    return result;
  }
  if (shape.ShapeType() != TopAbs_FACE) {
    return std::nullopt;
  }
  // The kind is kept by the face: a large free-form face is looked at once.
  const TopoDS_Face& face = TopoDS::Face(shape);
  const char* found = geometry::analytic_kind(face);
  const std::string kind = found != nullptr ? found : "";
  if (kind != "cylinder" && kind != "sphere") {
    return std::nullopt;
  }
  return analysis::circle(face, geometry::analytic_surface(face));
}

analysis::Plane plane_of(const AnalysisPlane& plane) {
  analysis::Plane result;
  result.origin = vec(plane.origin);
  result.normal = vec(plane.normal);
  return result;
}

// The list's shapes (their measures kept with each, mitcad#658).
std::vector<const geometry::Shape*> shapes_of(const ShapeList& list) {
  std::vector<const geometry::Shape*> shapes;
  for (const auto& shape : list.items()) {
    if (!shape || shape->occt().IsNull()) {
      throw std::runtime_error("a body has no shape");
    }
    shapes.push_back(shape.get());
  }
  return shapes;
}

std::vector<TopoDS_Shape> occt(const ShapeList& list) {
  std::vector<TopoDS_Shape> shapes;
  for (const auto& shape : list.items()) {
    if (!shape || shape->occt().IsNull()) {
      throw std::runtime_error("a body has no shape");
    }
    shapes.push_back(shape->occt());
  }
  return shapes;
}

bool is_index(const std::string& text) {
  return !text.empty() && text.size() < 10 &&
         std::all_of(text.begin(), text.end(), [](char c) { return c >= '0' && c <= '9'; });
}

// The points of a free-form surface's grid at most, and per direction.
constexpr std::size_t kGridPoints = 40000;
constexpr int kGridSide = 400;
// The size of a spline's projection search grid (points) above which the
// projection is let go after each query and points are placed on it by a
// local search only (see BoundaryIndex::Probe::large): a body of a few
// dozen coils otherwise held gigabytes in such grids.
constexpr double kLargeSpline = 20000.0;
// The local searches at most that place a point on a free-form face (see
// BoundaryIndex::free_form_distance).
constexpr std::size_t kSeeds = 64;

// How many times OCCT's distance query measured a point against a face
// (analysis_whole_face_searches).
std::atomic<std::size_t> whole_face_searches{0};

// How many endless rays RayClassifier has cast (analysis_endless_rays).
std::atomic<std::size_t> endless_rays{0};

// What boundary_distances keeps of a shape between calls: its faces with
// their boxes, each face's projection and classifier once a point near it
// asks for them, and the distance query with the faces loaded. Used under
// its lock: OCCT's projections keep state of their own.
struct BoundaryIndex {
  // A point on the boundary (most points asked about are) is found on a
  // face whose box holds it: projected onto its surface and classified in
  // its parameter space, without measuring the other faces.
  struct Probe {
    TopoDS_Face face;
    Bnd_Box box;
    // Planes, cylinders, cones, spheres and tori project directly; they
    // are asked first.
    bool analytic = false;
    Handle(ShapeAnalysis_Surface) surface;
    std::unique_ptr<BRepTopAdaptor_FClass2d> inside;
    // Other surfaces: points over the face's parameter range (with their
    // parameters), from the nearest of which a point is projected (the
    // general projection searches the whole surface for every point:
    // ten milliseconds and more on a stored thread's splines), and how far
    // a point of the surface can be from the nearest of them.
    std::vector<gp_Pnt> grid;
    std::vector<gp_Pnt2d> grid_uv;
    double reach = 0.0;
    // The grid's points in u and in v (grid[i * grid_v + j]).
    int grid_u = 0;
    int grid_v = 0;
    // The grid is made (the projection may have been let go since).
    bool prepared = false;
    // A spline of many knot spans: its projection's own search grid (one
    // point per span and degree in each direction, held for the shape's
    // life) takes megabytes and more, so it is never searched as a whole
    // and is let go after each query (a thread or coil swept along a
    // sampled helix).
    bool large = false;
    // A plane, cylinder or sphere: the projection onto the surface is the
    // nearest point of the whole surface, and the distance has no other
    // local minimum on it, so a point whose projection is off the face is
    // nearest to the face's boundary (see nearest).
    bool simple = false;
    // The face's index in the Shape.
    int index = -1;
    // The face's edges with their boxes, once a point off the face asks.
    std::vector<std::pair<TopoDS_Edge, Bnd_Box>> edges;
    bool edges_listed = false;
    // OCCT's exact classifier's view of the face, set up once (`inside`
    // works on polygons of the edges, which can be off by more than the
    // distances asked about: a point 5e-4 inside a cylinder's face came
    // out outside).
    std::unique_ptr<BRepClass_FaceExplorer> explorer;
    // The face's parameter range {u0, u1, v0, v1}, with the explorer.
    std::array<double, 4> bounds{};
  };

  explicit BoundaryIndex(const geometry::Shape& shape) {
    // The faces only, so that a point inside a solid has its distance to
    // the boundary, not zero. A face without a surface (a mesh body's
    // triangles, or a face whose surface is missing) has no probe: it has
    // nothing to project onto or to grid, and the shape is measured by its
    // other faces; a point only it could measure has the infinite distance,
    // "could not be measured" (mitcad#2294: its projection was set up on a
    // null surface and crashed). Every probe's face has a surface.
    for (int i = 0; i < shape.face_count(); ++i) {
      Probe probe;
      probe.face = shape.face(i);
      probe.index = i;
      if (BRep_Tool::Surface(probe.face).IsNull()) {
        continue;
      }
      // From the surface and the edges' curves, not a display mesh
      // (mitcad#4310): the window meshes its bodies for display into their
      // own faces, and a triangulation's box ends at its nodes, which OCCT
      // widens by the deviation it measured over the triangles, zero on a
      // plane. A plane's box then ends up to the display deviation inside
      // a circular rim, and a point on the face just inside the rim missed
      // both the probe here and, as a lower bound, nearest's measurement
      // (1 µm instead of 0 in the window; mitcad-cli makes no display
      // meshes).
      BRepBndLib::Add(probe.face, probe.box, false);
      probe.box.Enlarge(kNearBoundary);
      switch (BRepAdaptor_Surface(probe.face, false).GetType()) {
      case GeomAbs_Plane:
      case GeomAbs_Cylinder:
      case GeomAbs_Sphere:
        probe.simple = true;
        probe.analytic = true;
        break;
      case GeomAbs_Cone:
      case GeomAbs_Torus:
        probe.analytic = true;
        break;
      default:
        break;
      }
      probes.push_back(std::move(probe));
    }
    std::stable_partition(probes.begin(), probes.end(),
                          [](const Probe& probe) { return probe.analytic; });
    by_face.assign(static_cast<std::size_t>(shape.face_count()), -1);
    for (std::size_t k = 0; k < probes.size(); ++k) {
      by_face[static_cast<std::size_t>(probes[k].index)] = static_cast<int>(k);
    }
  }

  // The index kept with the shape, made by the first call.
  static std::shared_ptr<BoundaryIndex> of(const geometry::Shape& shape) {
    std::shared_ptr<BoundaryIndex> index = std::static_pointer_cast<BoundaryIndex>(shape.boundary_index());
    if (!index) {
      index = std::make_shared<BoundaryIndex>(shape);
      shape.set_boundary_index(index);
    }
    return index;
  }

  // Where a simple face's surface is nearest to `p`, when that lies on the
  // face (inside it, or on its boundary within kOnBoundary).
  static std::optional<gp_Pnt2d> projection_on_face(Probe& probe, const gp_Pnt& p) {
    if (!probe.prepared) {
      prepare(probe);
    }
    const gp_Pnt2d uv = probe.surface->ValueOfUV(p, kOnBoundary);
    // On an edge of the face (see analysis_boundary_distances), or inside
    // by OCCT's exact classifier (as its distance query classifies, with
    // the face's tolerance), its view of the face kept.
    if (boundary_distance(probe, probe.surface->Value(uv), kNearBoundary) < kNearBoundary) {
      return uv;
    }
    if (!on_face(probe, uv)) {
      return std::nullopt;
    }
    return uv;
  }

  // Whether the surface's point at `uv` is on the face (inside it or on its
  // boundary), by OCCT's exact classifier as its distance query classifies
  // (with the face's tolerance), its view of the face kept.
  static bool on_face(Probe& probe, const gp_Pnt2d& uv) {
    if (!probe.explorer) {
      // The bounds first: a set explorer means both are set (a crash
      // between leaves both to the next call).
      BRepTools::UVBounds(probe.face, probe.bounds[0], probe.bounds[1], probe.bounds[2], probe.bounds[3]);
      probe.explorer = std::make_unique<BRepClass_FaceExplorer>(probe.face);
    }
    // A periodic surface's parameters in the face's period (the projection
    // gives the surface's own).
    const GeomAdaptor_Surface& surface = *probe.surface->Adaptor3d();
    const auto in_period = [](double t, bool periodic, double period, double low) {
      return periodic && period > 0.0 ? low + std::fmod(std::fmod(t - low, period) + period, period) : t;
    };
    const gp_Pnt2d at(in_period(uv.X(), surface.IsUPeriodic(), surface.IsUPeriodic() ? surface.UPeriod() : 0.0,
                                probe.bounds[0] - 1e-9),
                      in_period(uv.Y(), surface.IsVPeriodic(), surface.IsVPeriodic() ? surface.VPeriod() : 0.0,
                                probe.bounds[2] - 1e-9));
    BRepClass_FClassifier classifier;
    classifier.Perform(*probe.explorer, at, BRep_Tool::Tolerance(probe.face));
    return classifier.State() != TopAbs_OUT;
  }

  // The distance from `p` to the edges of the face, those whose boxes are
  // nearer than `bound` only (`bound` when none is nearer). An edge without
  // a curve (neither a 3D curve nor one on a surface) is left out: the
  // face's other edges measure (mitcad#2294).
  static double boundary_distance(Probe& probe, const gp_Pnt& p, double bound) {
    if (!probe.edges_listed) {
      // (Listed anew after a crash halfway.)
      probe.edges.clear();
      for (TopExp_Explorer it(probe.face, TopAbs_EDGE); it.More(); it.Next()) {
        if (!BRep_Tool::IsGeometric(TopoDS::Edge(it.Current()))) {
          continue;
        }
        // From the curve, not a display mesh: the box bounds the edge.
        Bnd_Box box;
        BRepBndLib::Add(it.Current(), box, false);
        box.Enlarge(kNearBoundary);
        probe.edges.emplace_back(TopoDS::Edge(it.Current()), box);
      }
      probe.edges_listed = true;
    }
    double best = bound;
    for (const auto& [edge, box] : probe.edges) {
      if (box_distance(box, p) >= best) {
        continue;
      }
      for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
        best = std::min(best, p.Distance(BRep_Tool::Pnt(TopoDS::Vertex(v.Current()))));
      }
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      best = std::min({best, p.Distance(curve.Value(curve.FirstParameter())),
                       p.Distance(curve.Value(curve.LastParameter()))});
      const Extrema_ExtPC extrema(p, curve);
      if (extrema.IsDone()) {
        for (int i = 1; i <= extrema.NbExt(); ++i) {
          if (extrema.IsMin(i)) {
            best = std::min(best, std::sqrt(extrema.SquareDistance(i)));
          }
        }
      }
    }
    return best;
  }

  // The distance from `p` to the face (`bound` or less when it is nearer
  // than `bound`): a simple face's projection where it lies on the face,
  // or its edges where nearer (an edge's curve may lie off the surface
  // within its tolerance, and OCCT's distance query measures it too);
  // free-form faces from their grids (free_form_distance); cones and tori
  // measured by OCCT's distance query.
  static double face_distance(Probe& probe, const gp_Pnt& p, double bound) {
    if (probe.simple) {
      double d = bound;
      if (const std::optional<gp_Pnt2d> uv = projection_on_face(probe, p)) {
        d = std::min(d, p.Distance(probe.surface->Value(*uv)));
      }
      return boundary_distance(probe, p, d);
    }
    if (!probe.analytic) {
      if (const std::optional<double> d = free_form_distance(probe, p, bound)) {
        return *d;
      }
    }
    return whole_face_distance(probe, p);
  }

  // OCCT's distance query from `p` to the face. On a free-form face it
  // builds a search grid over the whole surface and classifies every
  // extremum it finds (one a turn on a thread's flank) with a classifier set
  // up anew, for every point: tens of milliseconds a point on a stored
  // thread's splines (mitcad#442).
  static double whole_face_distance(Probe& probe, const gp_Pnt& p) {
    ++whole_face_searches;
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), probe.face);
    return distance.IsDone() && distance.NbSolution() > 0 ? distance.Value()
                                                          : std::numeric_limits<double>::infinity();
  }

  // The distance from `p` to a free-form face (`bound` or less when it is
  // nearer than `bound`) from what the probe keeps of the face (its grid,
  // surface, edges and classifier), as OCCT's distance query measures it:
  // the nearer of the face's edges and the surface's extrema on the face.
  // Any extremum nearer than the edges has a grid point within `reach` of
  // it, so each region of grid points nearer than the edges plus `reach`
  // holds a grid point nearer than its neighbours: the extrema are searched
  // locally from those only, the nearest first. None when the regions hold
  // more such points than kSeeds (a point about as far from much of the
  // face, e.g. on a surface of revolution's axis): the distance query
  // measures it.
  static std::optional<double> free_form_distance(Probe& probe, const gp_Pnt& p, double bound) {
    if (!probe.prepared) {
      prepare(probe);
    } else if (probe.surface.IsNull()) {
      probe.surface = new ShapeAnalysis_Surface(BRep_Tool::Surface(probe.face));
    }
    const std::size_t nu = static_cast<std::size_t>(probe.grid_u);
    const std::size_t nv = static_cast<std::size_t>(probe.grid_v);
    if (probe.grid.empty() || nu * nv != probe.grid.size()) {
      return std::nullopt;
    }
    double best = boundary_distance(probe, p, bound);
    std::vector<double> squared(probe.grid.size());
    for (std::size_t k = 0; k < probe.grid.size(); ++k) {
      squared[k] = p.SquareDistance(probe.grid[k]);
    }
    const double limit = best + probe.reach;
    std::vector<std::pair<double, std::size_t>> seeds;
    for (std::size_t i = 0; i < nu; ++i) {
      for (std::size_t j = 0; j < nv; ++j) {
        const std::size_t k = i * nv + j;
        if (!(std::sqrt(squared[k]) < limit)) {
          continue;
        }
        bool lowest = true;
        for (std::size_t a = i > 0 ? i - 1 : 0; lowest && a <= std::min(i + 1, nu - 1); ++a) {
          for (std::size_t b = j > 0 ? j - 1 : 0; b <= std::min(j + 1, nv - 1); ++b) {
            if (squared[a * nv + b] < squared[k]) {
              lowest = false;
              break;
            }
          }
        }
        if (lowest) {
          seeds.emplace_back(squared[k], k);
          if (seeds.size() > kSeeds) {
            return std::nullopt;
          }
        }
      }
    }
    std::sort(seeds.begin(), seeds.end());
    const GeomAdaptor_Surface& surface = *probe.surface->Adaptor3d();
    for (const auto& [squared_distance, k] : seeds) {
      if (std::sqrt(squared_distance) >= best + probe.reach) {
        break;
      }
      Extrema_GenLocateExtPS locate(surface);
      locate.Perform(p, probe.grid_uv[k].X(), probe.grid_uv[k].Y());
      if (!locate.IsDone()) {
        continue;
      }
      const double d = std::sqrt(locate.SquareDistance());
      if (d >= best) {
        continue;
      }
      double u = 0.0;
      double v = 0.0;
      locate.Point().Parameter(u, v);
      if (on_face(probe, gp_Pnt2d(u, v))) {
        best = d;
      }
    }
    return best;
  }

  // The distance from `p` to the nearest face, the faces taken by the
  // distance of their boxes: those farther than the nearest face found so
  // far are not measured. (OCCT's distance query over all faces builds a
  // classifier of every face whose box holds the point, for every point: a
  // face of a thousand holes took a second a point.)
  double nearest(const gp_Pnt& p) {
    std::vector<std::pair<double, std::size_t>> order;
    order.reserve(probes.size());
    for (std::size_t k = 0; k < probes.size(); ++k) {
      order.emplace_back(box_distance(probes[k].box, p), k);
    }
    std::sort(order.begin(), order.end());
    double best = std::numeric_limits<double>::infinity();
    for (const auto& [lower, k] : order) {
      if (lower >= best) {
        break;
      }
      best = std::min(best, face_distance(probes[k], p, best));
    }
    return best;
  }

  // How far `p` is from the box (0 inside it, or for a void box).
  static double box_distance(const Bnd_Box& box, const gp_Pnt& p) {
    if (box.IsVoid()) {
      return 0.0;
    }
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    const double dx = std::max({x0 - p.X(), 0.0, p.X() - x1});
    const double dy = std::max({y0 - p.Y(), 0.0, p.Y() - y1});
    const double dz = std::max({z0 - p.Z(), 0.0, p.Z() - z1});
    return std::sqrt(dx * dx + dy * dy + dz * dz);
  }

  // The face's projection, classifier and (not analytic) grid. The probe
  // is prepared once all are made: a crash halfway (a query runs guarded,
  // mitcad#2294) leaves it to be prepared anew by the next query.
  static void prepare(Probe& probe) {
    probe.surface = new ShapeAnalysis_Surface(BRep_Tool::Surface(probe.face));
    probe.inside = std::make_unique<BRepTopAdaptor_FClass2d>(probe.face, kOnBoundary);
    probe.grid.clear();
    probe.grid_uv.clear();
    probe.grid_u = 0;
    probe.grid_v = 0;
    probe.reach = 0.0;
    if (probe.analytic) {
      probe.prepared = true;
      return;
    }
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(probe.face, u0, u1, v0, v1);
    const GeomAdaptor_Surface& surface = *probe.surface->Adaptor3d();
    // A spline's knot spans, each sampled by its degree; else a fixed grid.
    int nu = 32;
    int nv = 32;
    if (surface.GetType() == GeomAbs_BSplineSurface) {
      nu = std::clamp((surface.NbUKnots() - 1) * (surface.UDegree() + 1) + 1, 9, kGridSide);
      nv = std::clamp((surface.NbVKnots() - 1) * (surface.VDegree() + 1) + 1, 9, kGridSide);
      // The search grid's size: the knot spans times the degree, at least
      // 44, in each direction (OCCT's Extrema_GenExtPS).
      const double grid_u = std::max(44.0, static_cast<double>(surface.NbUKnots()) * surface.UDegree());
      const double grid_v = std::max(44.0, static_cast<double>(surface.NbVKnots()) * surface.VDegree());
      probe.large = grid_u * grid_v > kLargeSpline;
    }
    while (static_cast<std::size_t>(nu) * static_cast<std::size_t>(nv) > kGridPoints) {
      if (nu >= nv) {
        nu = std::max(9, nu * 3 / 4);
      } else {
        nv = std::max(9, nv * 3 / 4);
      }
    }
    probe.grid_u = nu;
    probe.grid_v = nv;
    probe.grid.reserve(static_cast<std::size_t>(nu) * static_cast<std::size_t>(nv));
    for (int i = 0; i < nu; ++i) {
      for (int j = 0; j < nv; ++j) {
        const double u = u0 + (u1 - u0) * static_cast<double>(i) / static_cast<double>(nu - 1);
        const double v = v0 + (v1 - v0) * static_cast<double>(j) / static_cast<double>(nv - 1);
        probe.grid_uv.emplace_back(u, v);
        probe.grid.push_back(surface.Value(u, v));
      }
    }
    // A point of a cell is about as near one of its corners as its
    // diagonals are long (half again, for its curvature).
    const auto at = [&](int i, int j) -> const gp_Pnt& {
      return probe.grid[static_cast<std::size_t>(i) * static_cast<std::size_t>(nv) +
                        static_cast<std::size_t>(j)];
    };
    double diagonal = 0.0;
    for (int i = 0; i + 1 < nu; ++i) {
      for (int j = 0; j + 1 < nv; ++j) {
        diagonal = std::max({diagonal, at(i, j).Distance(at(i + 1, j + 1)),
                             at(i + 1, j).Distance(at(i, j + 1))});
      }
    }
    probe.reach = 1.5 * diagonal + kNearBoundary;
    probe.prepared = true;
  }

  std::mutex mutex;
  std::vector<Probe> probes;
  // The Shape's face index -> its probe.
  std::vector<int> by_face;
  // The distances found, by point: the import asks about the same points
  // (the edges of a body it did not change) for several items.
  std::map<std::array<double, 3>, double> known;
};

AnalysisDeviation deviation(const analysis::Deviation& d) {
  AnalysisDeviation result;
  result.max = d.max;
  result.rms = d.rms;
  result.at = xyz(d.at);
  result.samples = d.samples;
  result.points = d.points;
  result.every_face = d.every_face;
  result.seconds = d.seconds;
  result.searched = d.searched;
  result.searched_seconds = d.searched_seconds;
  result.free_form_seconds = d.free_form_seconds;
  result.classified_seconds = d.classified_seconds;
  return result;
}

// Runs an analysis the application asks for (Section Analysis, Measure,
// Interference, Physical Properties) as an operation of the geometry
// library: a crash inside OCCT is an error, also on the UI thread, where
// Section Analysis clips the bodies shown (mitcad#392). The import's
// queries (the comparisons, boundary distances, points inside, segment
// crossings, edge middles, face points and boxes, new faces, changed
// volume) run in it too, so that a crash inside OCCT is the item's error
// and the import goes on (mitcad#2294). It opens the input check itself.
// A crash may go back to the operation without unwinding the frames
// between (guard.hpp; always on Linux and macOS): a lock `work` takes is
// held by an object outside it, which the error does unwind.
template <class Work>
auto guarded(const char* operation, Work&& work) -> decltype(work()) {
  std::optional<decltype(work())> result;
  geometry::run_operation(operation, [&] { result.emplace(work()); });
  return std::move(*result);
}

// The plane passes this much farther from a body than its tolerances
// before its section is taken as empty without a boolean.
constexpr double kSectionMargin = 1.0e-6;

// The body's exact box, kept with it once measured (geometry::bounding_box:
// Section Analysis asks again at every distance); none for an empty one.
std::optional<analysis::Bounds> kept_bounds(const geometry::Shape& shape) {
  const geometry::BoundingBox box = geometry::bounding_box(shape);
  if (box.empty) {
    return std::nullopt;
  }
  analysis::Bounds bounds;
  bounds.min = {box.min.X(), box.min.Y(), box.min.Z()};
  bounds.max = {box.max.X(), box.max.Y(), box.max.Z()};
  bounds.empty = false;
  return bounds;
}

// The largest tolerance of the shape's vertices, edges and faces: a
// boolean meets the plane within it.
double max_tolerance(const TopoDS_Shape& shape) {
  double tolerance = 0.0;
  for (TopExp_Explorer it(shape, TopAbs_VERTEX); it.More(); it.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
  }
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
  }
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Face(it.Current())));
  }
  return tolerance;
}

// max_tolerance of a body, kept with it once worked out: the plane's reach is
// asked of every body at every distance (mitcad#8164).
double tolerance_of(const geometry::Shape& shape) {
  if (const std::optional<double> kept = shape.kept_tolerance()) {
    return *kept;
  }
  const double tolerance = max_tolerance(shape.occt());
  shape.keep_tolerance(tolerance);
  return tolerance;
}

// The section of a body as analysis::section takes it; an empty one,
// without a boolean, when the plane passes the body's box farther than its
// tolerances (mitcad#438: Section Analysis measures every body shown, and
// most lie on one side of the plane).
// Whether the plane passes the body's box farther than the body's
// tolerances: its section is empty, and its clip keeps or removes it whole.
bool plane_passes(const geometry::Shape& shape, const analysis::Bounds& box, const analysis::Plane& plane) {
  const analysis::PlaneReach reach = analysis::plane_reach(box, plane);
  const double gap = std::max(reach.min, -reach.max);
  return gap > kSectionMargin && gap > tolerance_of(shape) + kSectionMargin &&
         analysis::clip_side(box, plane) != analysis::ClipSide::Cut;
}

analysis::Section section_of(const geometry::Shape& shape, const analysis::Plane& plane) {
  if (const std::optional<analysis::Bounds> box = kept_bounds(shape)) {
    if (plane_passes(shape, *box, plane)) {
      analysis::Section none;
      BRep_Builder builder;
      TopoDS_Compound curves;
      builder.MakeCompound(curves);
      none.curves = curves;
      TopoDS_Compound faces;
      builder.MakeCompound(faces);
      none.faces = faces;
      return none;
    }
  }
  return guarded("section", [&] { return analysis::section(shape.occt(), plane); });
}

// A copy of `shape` that shares no face, edge or vertex with it
// (geometry::independent_copy: the same names, the same order) with copies
// of its meshes: its mesh faces' triangles (a mesh body has no surfaces to
// mesh again) and the display meshes of its faces on surfaces
// (io::reuse_triangulations, mitcad#3086), and its box. Only reads `shape`.
std::shared_ptr<geometry::Shape> copy_with_meshes(const geometry::Shape& shape) {
  const std::shared_ptr<geometry::Shape> copy = geometry::independent_copy(shape);
  BRep_Builder builder;
  for (int i = 0; i < shape.face_count() && i < copy->face_count(); ++i) {
    TopLoc_Location location;
    const TopoDS_Face& face = shape.face(i);
    if (!BRep_Tool::Surface(face, location).IsNull()) {
      continue;
    }
    const occ::handle<Poly_Triangulation>& triangles = BRep_Tool::Triangulation(face, location);
    if (!triangles.IsNull()) {
      builder.UpdateFace(copy->face(i), triangles->Copy());
    }
  }
  io::reuse_triangulations(copy->occt(), {shape.occt()});
  if (const auto bounds = shape.bounds()) {
    copy->set_bounds(*bounds);
  }
  return copy;
}

// What Section Analysis' worker may read of a body on another thread
// (mitcad#438), made on the thread that owns the body: nothing of its shape
// when the plane passes it (section_passes), its box now kept with it, so
// that its clip and section are told from that box alone; else a copy
// (section_copy_of) that shares no face, edge or vertex with it
// (geometry::independent_copy: the same names, the same order), its box set
// from the body's, and its mesh faces' triangles copied (a mesh body has no
// surfaces to mesh again). Nothing the view or a model job writes into the
// body (triangulations, polygons, flags) is then read on the other thread.
//
// The copy is made once per body and kept with it (Shape::kept_section_copy,
// mitcad#3086): a new distance, as each step of a drag, copied every body
// the plane reached again on the UI thread. It takes copies of the body's
// display meshes too (io::reuse_triangulations, read here on the thread
// that owns the body), so that a round's clip keeps them for the faces the
// plane leaves as they are, instead of meshing every face of each body cut
// anew at every distance. Nothing writes into the kept copy after this:
// a round clips a copy of its own of it (clip_in_round).
bool section_passes(const geometry::Shape& shape, const analysis::Plane& plane) {
  const std::optional<analysis::Bounds> box = kept_bounds(shape);
  return box && plane_passes(shape, *box, plane);
}

// The kept copy of a body the plane reaches, made when it has none.
std::shared_ptr<geometry::Shape> section_copy_of(const geometry::Shape& shape) {
  if (std::shared_ptr<geometry::Shape> kept = shape.kept_section_copy()) {
    return kept;
  }
  return guarded("copy", [&] {
    const std::shared_ptr<geometry::Shape> copy = copy_with_meshes(shape);
    copy->set_section_source();
    shape.keep_section_copy(copy);
    return copy;
  });
}

// How a clip that needed more than the plain cut was made (mitcad#1230),
// kept as the clipped shape's information (geometry::Shape::infos), which
// the application logs: "clipped at attempt 2, with a fuzzy value of
// 1e-06 mm (plain cut: the boolean failed)".
std::string clip_note(const analysis::ClipReport& report) {
  char text[128];
  if (report.attempt == analysis::ClipAttempt::Fuzzy) {
    std::snprintf(text, sizeof text, "clipped at attempt 2, with a fuzzy value of %g mm", report.fuzzy);
  } else {
    std::snprintf(text, sizeof text, "clipped at attempt 3, with the plane moved by %g mm along its normal",
                  report.shift);
  }
  return std::string(text) + " (" + report.failed + ")";
}

// Names the clip's edges and vertices as those of `shape` they are pieces
// of (mitcad#6991): each that `shape` has itself, and the pieces the clip
// tells of. The names a clip derives from its own faces count its pieces: a
// circle cut into two arcs gave `#0` and `#1`, and one of two edges between
// the same faces, the other cut away, lost its number. The cut's own edges
// and vertices, round the caps, have no name.
void name_as_pieces(geometry::Shape& clip, const geometry::Shape& shape,
                    const std::vector<analysis::ClippedPart>& parts) {
  std::vector<std::string> edges(static_cast<std::size_t>(clip.edge_count()));
  std::vector<std::string> vertices(static_cast<std::size_t>(clip.vertex_count()));
  for (int i = 0; i < clip.edge_count(); ++i) {
    if (const int own = shape.edge_index(clip.edge(i)); own >= 0) {
      edges[static_cast<std::size_t>(i)] = shape.edge_name(own);
    }
  }
  for (int i = 0; i < clip.vertex_count(); ++i) {
    if (const int own = shape.vertex_index(clip.vertex(i)); own >= 0) {
      vertices[static_cast<std::size_t>(i)] = shape.vertex_name(own);
    }
  }
  for (const analysis::ClippedPart& part : parts) {
    const bool edge = part.part.ShapeType() == TopAbs_EDGE;
    const int own = edge ? shape.edge_index(part.part) : shape.vertex_index(part.part);
    if (own < 0) {
      continue;
    }
    const std::string& name = edge ? shape.edge_name(own) : shape.vertex_name(own);
    for (const TopoDS_Shape& piece : part.pieces) {
      const int at = edge ? clip.edge_index(piece) : clip.vertex_index(piece);
      if (at < 0) {
        continue;
      }
      std::string& given = (edge ? edges : vertices)[static_cast<std::size_t>(at)];
      if (given.empty()) { // two the cut made one: the first's
        given = name;
      }
    }
  }
  clip.set_clipped_names(std::move(edges), std::move(vertices));
}

// What Section Analysis shows of a body cut at the plane: null when the
// plane leaves it whole, for the caller to show the body's own Shape (the
// same B-rep, which the view keeps drawn as it is, mitcad#438), and no
// faces when the plane removes all of it. A body the plane does not reach
// is told from its box, without a boolean. What is left of each face keeps
// the body's names, and so do the edges and vertices (name_as_pieces): picks
// on the clipped view refer to the body (mitcad#233). The caps have none
// and cannot be picked.
// The body's kept box is the clip's (analysis::clip_in_box, mitcad#3086):
// not measured again face by face at every distance.
std::shared_ptr<geometry::Shape> clip_of(const geometry::Shape& shape, const analysis::Plane& plane) {
  const std::optional<analysis::Bounds> box = kept_bounds(shape);
  if (box) {
    switch (analysis::clip_side(*box, plane)) {
    case analysis::ClipSide::Kept:
      return nullptr;
    case analysis::ClipSide::Removed: {
      // One empty shape for every body taken away at every distance
      // (mitcad#8164): the view keeps what it has drawn of it instead of
      // drawing each anew. Never freed: the shapes' own records may go first
      // at the process' end.
      static const auto* const nothing = [] {
        TopoDS_Compound empty;
        BRep_Builder().MakeCompound(empty);
        return new std::shared_ptr<geometry::Shape>(std::make_shared<geometry::Shape>(empty));
      }();
      return *nothing;
    }
    case analysis::ClipSide::Cut:
      break;
    }
  }
  return guarded("clip", [&]() -> std::shared_ptr<geometry::Shape> {
    std::vector<analysis::ClippedFace> faces;
    analysis::ClipReport report;
    TopoDS_Shape clipped = box ? analysis::clip_in_box(shape.occt(), *box, plane, &faces, &report)
                               : analysis::clip(shape.occt(), plane, &faces, &report);
    if (clipped.IsEqual(shape.occt())) {
      return nullptr;
    }
    std::vector<geometry::Shape::NamedFace> named;
    for (const analysis::ClippedFace& face : faces) {
      const int i = shape.face_index(face.face);
      if (i < 0 || shape.face_names(i).empty()) {
        continue;
      }
      for (const TopoDS_Shape& piece : face.pieces) {
        named.push_back({piece, shape.face_names(i)});
      }
    }
    auto result = std::make_shared<geometry::Shape>(std::move(clipped), named);
    // Which face each is a piece of, also of those without a name
    // (mitcad#6956); the caps are none's.
    std::vector<int> from(static_cast<std::size_t>(result->face_count()), -1);
    for (const analysis::ClippedFace& face : faces) {
      const int i = shape.face_index(face.face);
      for (const TopoDS_Shape& piece : face.pieces) {
        if (const int at = result->face_index(piece); i >= 0 && at >= 0) {
          from[static_cast<std::size_t>(at)] = i;
        }
      }
    }
    result->set_clipped_from(std::move(from));
    name_as_pieces(*result, shape, report.parts);
    if (report.attempt != analysis::ClipAttempt::Plain) {
      result->add_info(clip_note(report));
    }
    return result;
  });
}

// clip_of of what a section round reads (mitcad#3086): a kept section copy
// (section_copy_of) is clipped as a copy of the round's own with its meshes,
// which the clip and the meshes made of it may share and write into while
// later rounds and the view read the kept copy; that copy is what is left
// when the plane leaves it whole. Any other shape as clip_of clips it.
std::shared_ptr<geometry::Shape> clip_in_round(const geometry::Shape& shape, const analysis::Plane& plane) {
  if (!shape.section_source()) {
    return clip_of(shape, plane);
  }
  const std::shared_ptr<geometry::Shape> own = guarded("copy", [&] { return copy_with_meshes(shape); });
  std::shared_ptr<geometry::Shape> clipped = clip_of(*own, plane);
  if (clipped) {
    return clipped;
  }
  // Left whole: each face is its own piece (mitcad#6956).
  std::vector<int> from(static_cast<std::size_t>(own->face_count()));
  std::iota(from.begin(), from.end(), 0);
  own->set_clipped_from(std::move(from));
  return own;
}

// Runs work(i) for each of `count` items on all cores (OCCT's thread
// pool), each item's work an operation of its own (clip_of, section_of):
// its error, also a crash inside OCCT, is its own, and the other items go
// on. What tells the calling thread's operations to stop tells each
// item's too (mitcad#438: Section Analysis off the UI thread stops for a
// newer plane), and an item not started by then fails as cancelled.
// Returns the errors, empty for the items that worked.
template <class Work>
std::vector<std::string> each_on_all_cores(std::size_t count, Work&& work) {
  std::vector<std::string> errors(count);
  const geometry::CancelSource* source = geometry::cancel_source();
  OSD_Parallel::For(
      0, static_cast<int>(count),
      [&](int i) {
        const auto k = static_cast<std::size_t>(i);
        try {
          if (source != nullptr) {
            const geometry::CancelScope scope(*source);
            geometry::throw_if_cancelled();
            work(k);
          } else {
            work(k);
          }
        } catch (const std::exception& error) {
          errors[k] = error.what();
          if (errors[k].empty()) {
            errors[k] = "failed";
          }
        } catch (...) {
          errors[k] = "failed";
        }
      },
      count < 2);
  return errors;
}

std::vector<analysis::Plane> planes_of(const ShapeList& shapes, rust::Slice<const AnalysisPlane> planes) {
  if (planes.size() != shapes.size()) {
    throw std::invalid_argument("one plane per shape is needed");
  }
  std::vector<analysis::Plane> result;
  result.reserve(planes.size());
  for (const AnalysisPlane& plane : planes) {
    result.push_back(plane_of(plane));
  }
  return result;
}

// Whether two planes in one body's coordinates are the same but for the
// rounding of the placements they were brought there by, wherever on it their
// origins lie: a cut at either is the same cut.
bool same_plane(const analysis::Plane& a, const analysis::Plane& b) {
  constexpr double kTurned = 1.0e-13; // of the normals' coordinates
  constexpr double kApart = 1.0e-9;   // mm, along the normal
  const analysis::Vec3& n = a.normal;
  if (std::abs(n.x - b.normal.x) > kTurned || std::abs(n.y - b.normal.y) > kTurned ||
      std::abs(n.z - b.normal.z) > kTurned) {
    return false;
  }
  const double along = (b.origin.x - a.origin.x) * n.x + (b.origin.y - a.origin.y) * n.y +
                       (b.origin.z - a.origin.z) * n.z;
  return std::abs(along) <= kApart * std::sqrt(n.x * n.x + n.y * n.y + n.z * n.z);
}

// For each item the first one with the same shape and plane, itself when
// there is none before (mitcad#8164): an assembly places one screw many
// times, and a plane across a row of them cuts each alike.
std::vector<std::size_t> first_alike(const ShapeList& shapes, const std::vector<analysis::Plane>& planes) {
  std::vector<std::size_t> first(planes.size());
  std::unordered_map<const geometry::Shape*, std::vector<std::size_t>> of_shape;
  for (std::size_t k = 0; k < planes.size(); ++k) {
    first[k] = k;
    const geometry::Shape* shape = shapes.at(k).get();
    if (shape == nullptr) {
      continue;
    }
    std::vector<std::size_t>& before = of_shape[shape];
    const auto same = std::find_if(before.begin(), before.end(),
                                   [&](std::size_t i) { return same_plane(planes[i], planes[k]); });
    if (same != before.end()) {
      first[k] = *same;
    } else {
      before.push_back(k);
    }
  }
  return first;
}

// each_on_all_cores for the items that are their own first (first_alike),
// each error given to all its like.
template <class Work>
std::vector<std::string> each_alike_once(const std::vector<std::size_t>& first, Work&& work) {
  std::vector<std::size_t> once;
  for (std::size_t k = 0; k < first.size(); ++k) {
    if (first[k] == k) {
      once.push_back(k);
    }
  }
  const std::vector<std::string> found = each_on_all_cores(once.size(), [&](std::size_t i) { work(once[i]); });
  std::vector<std::string> errors(first.size());
  for (std::size_t i = 0; i < once.size(); ++i) {
    errors[once[i]] = found[i];
  }
  for (std::size_t k = 0; k < first.size(); ++k) {
    errors[k] = errors[first[k]];
  }
  return errors;
}

} // namespace

std::shared_ptr<geometry::Shape> AnalysisInterferences::shape(std::size_t index) const {
  return std::make_shared<geometry::Shape>(m_found.pairs.at(index).common);
}

std::shared_ptr<geometry::Shape> AnalysisSection::curves() const {
  return std::make_shared<geometry::Shape>(m_section.curves);
}

std::shared_ptr<geometry::Shape> AnalysisSection::faces() const {
  return std::make_shared<geometry::Shape>(m_section.faces);
}

namespace {

// What stops this thread's operations, as the analysis asks it (from the
// threads it works on too); empty when nothing does.
analysis::StopAsked thread_stop() {
  const geometry::CancelSource* source = geometry::cancel_source();
  if (source == nullptr) {
    return {};
  }
  return [source] { return source->cancel_requested(); };
}

// A body's properties without its bounds, from the integrals kept with the
// shape (analysis::BodyIntegrals, mitcad#7910): stopped, the next call goes
// on with the faces left. This thread has them alone meanwhile; another one
// that measures the body at the same time makes its own.
analysis::PhysicalProperties body_properties(const geometry::Shape& shape, double density) {
  auto integrals = std::static_pointer_cast<analysis::BodyIntegrals>(shape.take_integrals());
  if (!integrals || !integrals->of(shape.occt())) {
    integrals = std::make_shared<analysis::BodyIntegrals>(shape.occt());
  }
  // A rigid copy of a body measured already takes its integrals, moved
  // (mitcad#8051).
  if (!integrals->sums()) {
    if (const auto shared = shape.shared_integrals()) {
      integrals = std::make_shared<analysis::BodyIntegrals>(
          shape.occt(), std::static_pointer_cast<const analysis::detail::BodySums>(shared->sums), shared->motion);
    }
  }
  try {
    const analysis::PhysicalProperties found = integrals->properties(density, thread_stop());
    shape.share_integrals(integrals->sums());
    shape.keep_integrals(integrals);
    return found;
  } catch (const analysis::Stopped&) {
    shape.keep_integrals(integrals);
    throw geometry::Cancelled();
  }
}

double picked_area(const TopoDS_Shape& faces) {
  try {
    return analysis::area(faces, thread_stop());
  } catch (const analysis::Stopped&) {
    throw geometry::Cancelled();
  }
}

} // namespace

AnalysisProperties analysis_properties(const geometry::Shape& shape, double density) {
  if (!(density > 0.0)) {
    throw std::invalid_argument("the density must be greater than zero");
  }
  const analysis::PhysicalProperties p = guarded(
      "physical properties", [&] { return body_properties(shape, density); });
  AnalysisProperties result{};
  result.volume = p.volume;
  result.area = p.area;
  result.mass = p.mass;
  result.center = xyz(p.center_of_mass);
  for (std::size_t i = 0; i < 3; ++i) {
    for (std::size_t j = 0; j < 3; ++j) {
      result.inertia[3 * i + j] = p.inertia[i][j];
    }
    const std::array<double, 3> axis = xyz(p.principal_axes[i]);
    for (std::size_t k = 0; k < 3; ++k) {
      result.principal_axes[3 * i + k] = axis[k];
    }
  }
  result.principal_moments = {p.principal_moments[0], p.principal_moments[1],
                              p.principal_moments[2]};
  return result;
}

namespace {

// What analysis_measure_ahead measures of one shape.
struct Ahead {
  std::shared_ptr<geometry::Shape> shape;
  bool integrals = false;
  std::vector<geometry::Affine> turns; // whose boxes are not kept yet
  std::set<std::array<double, 9>> asked;
};

std::vector<Ahead> to_measure(const ShapeList& shapes, rust::Slice<const double> turns, bool boxes) {
  std::vector<Ahead> each;
  std::unordered_map<const geometry::Shape*, std::size_t> of_shape;
  std::set<const void*> bodies; // those whose integrals one of `each` makes
  for (std::size_t k = 0; k < shapes.size(); ++k) {
    const std::shared_ptr<geometry::Shape> shape = shapes.at(k);
    if (!shape || shape->occt().IsNull()) {
      continue;
    }
    const auto [at, fresh] = of_shape.emplace(shape.get(), each.size());
    if (fresh) {
      each.emplace_back();
      each.back().shape = shape;
      each.back().integrals = !shape->shared_integrals() && bodies.insert(shape->integrals_in_common()).second;
    }
    Ahead& one = each[at->second];
    if (!boxes) {
      continue;
    }
    std::array<double, 9> turn{};
    for (std::size_t i = 0; i < 9; ++i) {
      turn[i] = turns[9 * k + i] + 0.0; // (-0.0 is 0.0)
    }
    if (!one.asked.insert(turn).second) {
      continue;
    }
    const std::array<double, 9> none{1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0};
    if (turn == none ? shape->bounds().has_value() : shape->turned_bounds(turn).has_value()) {
      continue;
    }
    geometry::Affine map;
    for (std::size_t i = 0; i < 9; ++i) {
      map.linear[i / 3][i % 3] = turn[i];
    }
    one.turns.push_back(map);
  }
  each.erase(std::remove_if(each.begin(), each.end(),
                            [](const Ahead& one) { return !one.integrals && one.turns.empty(); }),
             each.end());
  return each;
}

void measure(const Ahead& one) {
  if (one.integrals) {
    guarded("physical properties", [&] { return body_properties(*one.shape, 1.0); });
  }
  for (const geometry::Affine& turn : one.turns) {
    geometry::placed_bounding_box(*one.shape, turn);
  }
}

} // namespace

// The bodies go on all cores, one on each, and a body's own faces then on
// that core alone. A body of more faces than a core's share of them all would
// be the one the others wait for: it goes first and alone, its faces on all
// cores.
void analysis_measure_ahead(const ShapeList& shapes, rust::Slice<const double> turns, bool boxes) {
  if (turns.size() != 9 * shapes.size()) {
    throw std::invalid_argument("nine numbers of a turn per shape are needed");
  }
  std::vector<Ahead> each = to_measure(shapes, turns, boxes);
  const auto faces = [](const Ahead& one) { return static_cast<std::size_t>(one.shape->face_count()); };
  std::stable_sort(each.begin(), each.end(),
                   [&](const Ahead& a, const Ahead& b) { return faces(a) > faces(b); });
  const std::size_t all = std::accumulate(each.begin(), each.end(), std::size_t{0},
                                          [&](std::size_t sum, const Ahead& one) { return sum + faces(one); });
  const std::size_t share = all / static_cast<std::size_t>(std::max(1, OSD_Parallel::NbLogicalProcessors()));
  std::size_t alone = 0;
  for (; alone < each.size() && faces(each[alone]) > share; ++alone) {
    each_on_all_cores(1, [&](std::size_t) { measure(each[alone]); });
    geometry::throw_if_cancelled();
  }
  each_on_all_cores(each.size() - alone, [&](std::size_t k) { measure(each[alone + k]); });
  geometry::throw_if_cancelled();
}

AnalysisMeasure analysis_measure(const geometry::Shape& shape, rust::Str name) {
  return guarded("measure", [&] {
    const Selected selected = select(shape, std::string(name));
    AnalysisMeasure result{};
    result.kind = rust::String(selected.kind);
    if (selected.kind == "body") {
      const analysis::PhysicalProperties p = body_properties(shape, 1.0);
      result.has_volume = true;
      result.volume = p.volume;
      result.has_area = true;
      result.area = p.area;
    } else if (selected.kind == "face") {
      result.has_area = true;
      result.area = picked_area(selected.shape);
      // One face's outer boundary and holes (mitcad#3551).
      if (selected.count == 1 && selected.shape.ShapeType() == TopAbs_FACE) {
        result.has_boundary_length = true;
        result.boundary_length = analysis::boundary_length(selected.shape);
        // A face's outline and holes apart (planar mitcad#4132, curved mitcad#4688).
        if (const std::optional<analysis::BoundarySplit> split = analysis::boundary_split(selected.shape)) {
          result.has_boundary_split = true;
          result.outer_boundary_length = split->outer;
          result.inner_boundary_length = split->inner;
        }
      }
    } else if (selected.kind == "edge") {
      result.has_length = true;
      result.length = analysis::length(selected.shape);
    } else if (selected.count == 1) {
      result.has_point = true;
      result.point = xyz(analysis::point(selected.shape));
    }
    if (selected.count == 1 && (selected.kind == "face" || selected.kind == "edge")) {
      if (const std::optional<analysis::Circle> circle = measured_circle(selected.shape)) {
        result.has_circle = true;
        result.center = xyz(circle->center);
        result.axis = xyz(circle->axis);
        result.radius = circle->radius;
        result.sweep = circle->sweep;
      } else if (selected.edge >= 0) {
        // A hole's rim that is no circle: the hole's wall (mitcad#6404).
        if (const std::optional<gp_Cylinder> wall = geometry::rim_cylinder(shape, selected.edge)) {
          result.has_wall = true;
          result.wall_radius = wall->Radius();
        }
      }
    }
    return result;
  });
}

AnalysisSeparation analysis_between(const geometry::Shape& a, rust::Str a_name,
                                    const geometry::Shape& b, rust::Str b_name) {
  return guarded("distance between", [&] {
    const Selected first = select(a, std::string(a_name));
    const Selected second = select(b, std::string(b_name));
    // A broken spline is refused in words before the extrema read it
    // (mitcad#4095).
    analysis::require_evaluable(first.shape, "the distance");
    analysis::require_evaluable(second.shape, "the distance");
    // Stopped when the job's monitor is cancelled (mitcad#2577: an assembly
    // path's probe in a model job, Kernel::interruptible); stops nothing
    // otherwise.
    geometry::CancelRange stop;
    const analysis::Distance distance = analysis::min_distance(first.shape, second.shape, stop.range());
    AnalysisSeparation result{};
    result.distance = distance.value;
    result.on_a = xyz(distance.on_a);
    result.on_b = xyz(distance.on_b);
    result.inside = distance.inside;
    try {
      result.angle = analysis::angle(first.shape, second.shape);
      result.has_angle = true;
    } catch (const analysis::Error&) {
      // Only planar faces and straight edges have an angle.
    }
    return result;
  });
}

AnalysisNearest analysis_nearest(const geometry::Shape& shape, rust::Str name, double x, double y, double z) {
  return guarded("nearest point", [&] {
    const Selected selected = select(shape, std::string(name));
    analysis::require_evaluable(selected.shape, "the nearest point");
    AnalysisNearest result{};
    result.point = xyz(analysis::nearest_point(selected.shape, analysis::Vec3{x, y, z}));
    return result;
  });
}

AnalysisFaceGap analysis_face_gap(const geometry::Shape& a, rust::Str a_name,
                                  const geometry::Shape& b, rust::Str b_name) {
  return guarded("maximum face gap", [&] {
    const Selected first = select(a, std::string(a_name));
    const Selected second = select(b, std::string(b_name));
    AnalysisFaceGap result{};
    if (first.kind != "face" || second.kind != "face" || first.count != 1 || second.count != 1) {
      return result;
    }
    const TopoDS_Face fa = TopoDS::Face(first.shape);
    const TopoDS_Face fb = TopoDS::Face(second.shape);
    const auto polygon = [](const TopoDS_Face& face, rust::Vec<double>& vertices) {
      if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane) {
        return false;
      }
      TopExp_Explorer wires(face, TopAbs_WIRE);
      if (!wires.More()) {
        return false;
      }
      const TopoDS_Wire wire = TopoDS::Wire(wires.Current());
      wires.Next();
      if (wires.More() || !wire.Closed()) {
        return false; // A hole or open boundary needs a different maximum solver.
      }
      std::size_t edges = 0;
      for (TopExp_Explorer it(wire, TopAbs_EDGE); it.More(); it.Next()) {
        ++edges;
      }
      std::size_t traversed = 0;
      for (BRepTools_WireExplorer it(wire, face); it.More(); it.Next()) {
        if (BRep_Tool::Degenerated(it.Current()) ||
            BRepAdaptor_Curve(it.Current()).GetType() != GeomAbs_Line || it.CurrentVertex().IsNull()) {
          return false;
        }
        const gp_Pnt p = BRep_Tool::Pnt(it.CurrentVertex());
        vertices.push_back(p.X());
        vertices.push_back(p.Y());
        vertices.push_back(p.Z());
        ++traversed;
      }
      return traversed >= 3 && traversed == edges;
    };
    if (!polygon(fa, result.vertices_a) || !polygon(fb, result.vertices_b)) {
      return result;
    }
    const auto gaps = [&result](const rust::Vec<double>& vertices, const TopoDS_Face& target) {
      for (std::size_t i = 0; i < vertices.size(); i += 3) {
        const TopoDS_Vertex vertex =
            BRepBuilderAPI_MakeVertex(gp_Pnt(vertices[i], vertices[i + 1], vertices[i + 2]));
        result.distances.push_back(analysis::min_distance(vertex, target).value);
      }
    };
    gaps(result.vertices_a, fb);
    gaps(result.vertices_b, fa);
    result.supported = true;
    return result;
  });
}

std::unique_ptr<AnalysisInterferences> analysis_interferences(const ShapeList& bodies,
                                                              double min_volume) {
  analysis::InterferenceOptions options;
  options.min_volume = min_volume;
  return guarded("interference", [&] {
    // Stopped when the job's monitor is cancelled (mitcad#2540: a live MCP
    // query in a model job, Kernel::interruptible), between pairs and
    // inside a pair's boolean.
    geometry::CancelRange stop;
    return std::make_unique<AnalysisInterferences>(
        analysis::check_interferences(occt(bodies), options, stop.range()));
  });
}

AnalysisWithoutRings analysis_without_rings(const geometry::Shape& overlap, rust::Slice<const AnalysisRing> rings) {
  std::vector<analysis::Ring> each;
  each.reserve(rings.size());
  for (const AnalysisRing& ring : rings) {
    analysis::Ring made;
    made.origin = {ring.origin[0], ring.origin[1], ring.origin[2]};
    made.axis = {ring.axis[0], ring.axis[1], ring.axis[2]};
    made.length = ring.length;
    made.inner = ring.inner;
    made.outer = ring.outer;
    each.push_back(made);
  }
  return guarded("interference", [&] {
    geometry::CancelRange stop;
    const analysis::WithoutRings left = analysis::without_rings(overlap.occt(), each, stop.range());
    AnalysisWithoutRings result{};
    result.excused = left.excused;
    result.remaining = left.remaining;
    result.shape = std::make_shared<geometry::Shape>(left.shape);
    return result;
  });
}

rust::Vec<AnalysisEndCone> analysis_end_cones(const geometry::Shape& shape, const std::array<double, 3>& origin,
                                              const std::array<double, 3>& direction, double radius, bool internal) {
  geometry::CylinderFace cylinder;
  cylinder.axis =
      gp_Ax1(gp_Pnt(origin[0], origin[1], origin[2]), gp_Dir(direction[0], direction[1], direction[2]));
  cylinder.radius = radius;
  cylinder.internal = internal;
  rust::Vec<AnalysisEndCone> found;
  for (const geometry::EndCone& cone : geometry::end_cones(shape, cylinder)) {
    AnalysisEndCone each{};
    each.junction = cone.junction;
    each.near_end = cone.near_end;
    each.far_end = cone.far_end;
    each.slope = cone.slope;
    found.push_back(each);
  }
  return found;
}

AnalysisSpan analysis_faces_along(const geometry::Shape& shape, rust::Slice<const rust::String> faces,
                                  const std::array<double, 3>& origin, const std::array<double, 3>& direction) {
  std::vector<std::string> names;
  names.reserve(faces.size());
  for (const rust::String& face : faces) {
    names.emplace_back(std::string(face));
  }
  const gp_Ax1 axis(gp_Pnt(origin[0], origin[1], origin[2]), gp_Dir(direction[0], direction[1], direction[2]));
  AnalysisSpan span{};
  if (const auto found = geometry::faces_along(shape, names, axis)) {
    span.found = true;
    span.low = found->first;
    span.high = found->second;
  }
  return span;
}

std::unique_ptr<AnalysisSection> analysis_section(const geometry::Shape& shape,
                                                  const AnalysisPlane& plane) {
  return std::make_unique<AnalysisSection>(section_of(shape, plane_of(plane)));
}

std::shared_ptr<geometry::Shape> analysis_clip(const geometry::Shape& shape,
                                               const AnalysisPlane& plane) {
  return clip_in_round(shape, plane_of(plane));
}

std::unique_ptr<AnalysisSection> AnalysisSections::section(std::size_t index) const {
  const std::optional<analysis::Section>& found = m_sections.at(index);
  return found ? std::make_unique<AnalysisSection>(*found) : nullptr;
}

std::unique_ptr<AnalysisSections> analysis_section_all(const ShapeList& shapes,
                                                       rust::Slice<const AnalysisPlane> planes) {
  const std::vector<analysis::Plane> each = planes_of(shapes, planes);
  const std::vector<std::size_t> first = first_alike(shapes, each);
  std::vector<std::optional<analysis::Section>> sections(each.size());
  std::vector<std::string> errors = each_alike_once(first, [&](std::size_t k) {
    const std::shared_ptr<geometry::Shape> shape = shapes.at(k);
    if (!shape) {
      throw std::invalid_argument("the body has no shape");
    }
    sections[k] = section_of(*shape, each[k]);
  });
  for (std::size_t k = 0; k < first.size(); ++k) {
    if (first[k] != k) {
      sections[k] = sections[first[k]];
    }
  }
  return std::make_unique<AnalysisSections>(std::move(sections), std::move(errors));
}

// Items of one shape at one plane get one clip (first_alike): the view then
// has one shape to mesh for all of them.
std::unique_ptr<AnalysisClips> analysis_clip_all(const ShapeList& shapes,
                                                 rust::Slice<const AnalysisPlane> planes) {
  const std::vector<analysis::Plane> each = planes_of(shapes, planes);
  const std::vector<std::size_t> first = first_alike(shapes, each);
  std::vector<std::shared_ptr<geometry::Shape>> clipped(each.size());
  std::vector<std::string> errors = each_alike_once(first, [&](std::size_t k) {
    const std::shared_ptr<geometry::Shape> shape = shapes.at(k);
    if (!shape) {
      throw std::invalid_argument("the body has no shape");
    }
    clipped[k] = clip_in_round(*shape, each[k]);
  });
  for (std::size_t k = 0; k < first.size(); ++k) {
    clipped[k] = clipped[first[k]];
  }
  return std::make_unique<AnalysisClips>(std::move(clipped), std::move(errors));
}

// One task per shape, not per item (mitcad#8164): the first section of an
// assembly copied a body once for each of its placements, as none of them
// found the copy another was making.
std::unique_ptr<AnalysisClips> analysis_detach_all(const ShapeList& shapes,
                                                   rust::Slice<const AnalysisPlane> planes) {
  const std::vector<analysis::Plane> each = planes_of(shapes, planes);
  std::vector<std::vector<std::size_t>> by_shape;
  std::unordered_map<const geometry::Shape*, std::size_t> of_shape;
  for (std::size_t k = 0; k < each.size(); ++k) {
    const auto [at, fresh] = of_shape.emplace(shapes.at(k).get(), by_shape.size());
    if (fresh) {
      by_shape.emplace_back();
    }
    by_shape[at->second].push_back(k);
  }
  std::vector<std::shared_ptr<geometry::Shape>> detached(each.size());
  std::vector<char> passed(each.size(), 0); // the plane passes the item: no copy, no error
  const std::vector<std::string> found = each_on_all_cores(by_shape.size(), [&](std::size_t i) {
    const std::vector<std::size_t>& items = by_shape[i];
    const std::shared_ptr<geometry::Shape> shape = shapes.at(items.front());
    if (!shape) {
      throw std::invalid_argument("the body has no shape");
    }
    bool reached = false;
    for (const std::size_t k : items) {
      passed[k] = static_cast<char>(section_passes(*shape, each[k]) ? 1 : 0);
      reached = reached || passed[k] == 0;
    }
    if (!reached) {
      return;
    }
    const std::shared_ptr<geometry::Shape> copy = section_copy_of(*shape);
    for (const std::size_t k : items) {
      if (passed[k] == 0) {
        detached[k] = copy;
      }
    }
  });
  std::vector<std::string> errors(each.size());
  for (std::size_t i = 0; i < by_shape.size(); ++i) {
    for (const std::size_t k : by_shape[i]) {
      if (passed[k] == 0) {
        errors[k] = found[i];
      }
    }
  }
  return std::make_unique<AnalysisClips>(std::move(detached), std::move(errors));
}

std::unique_ptr<ShapeList> analysis_independent_copies(const ShapeList& shapes) {
  return guarded("copy", [&] {
    for (const std::shared_ptr<geometry::Shape>& shape : shapes.items()) {
      if (!shape) {
        throw std::invalid_argument("the body has no shape");
      }
    }
    auto copies = std::make_unique<ShapeList>();
    for (std::shared_ptr<geometry::Shape>& copy : geometry::independent_copies(shapes.items())) {
      copies->push(std::move(copy));
    }
    return copies;
  });
}

AnalysisComparison analysis_compare_step(const ShapeList& bodies, rust::Str path,
                                         rust::Str step_body, std::size_t samples, double fuzzy,
                                         double seconds, double booleans_above) {
  return guarded("comparison with a STEP file", [&] {
    const std::vector<TopoDS_Shape> mine = occt(bodies);
    if (mine.empty()) {
      throw std::invalid_argument("there are no bodies to compare");
    }
    const std::vector<io::Body> file_bodies = io::read_step(std::string(path));
    if (file_bodies.empty()) {
      throw std::runtime_error("the STEP file has no bodies");
    }
    const std::string wanted(step_body);
    std::vector<const io::Body*> chosen;
    for (const io::Body& body : file_bodies) {
      if (wanted.empty() || body.name == wanted) {
        chosen.push_back(&body);
      }
    }
    if (chosen.empty() && is_index(wanted) && std::stoul(wanted) < file_bodies.size()) {
      chosen.push_back(&file_bodies[std::stoul(wanted)]);
    }
    if (chosen.empty()) {
      std::string names;
      for (const io::Body& body : file_bodies) {
        names += (names.empty() ? "" : ", ") + body.name;
      }
      throw std::runtime_error("the STEP file has no body '" + wanted + "' (it has " + names + ")");
    }
    std::vector<TopoDS_Shape> theirs;
    AnalysisComparison result{};
    for (const io::Body* body : chosen) {
      theirs.push_back(body->shape);
      result.step_bodies.push_back(rust::String(body->name));
    }
    analysis::CompareOptions options;
    options.samples = samples;
    options.fuzzy = fuzzy;
    // The caller's time limit and its leave-out of the volume booleans
    // (mitcad#2534: without them a body against its coincident mirror image
    // spent minutes in the booleans the query asked to leave out).
    options.seconds = seconds;
    options.booleans_above = booleans_above;
    const analysis::Comparison c = analysis::compare(compound(mine), compound(theirs), options);
    result.volume_a = c.volume_a;
    result.volume_b = c.volume_b;
    result.has_differences = c.a_minus_b.has_value() && c.b_minus_a.has_value();
    result.a_minus_b = c.a_minus_b.value_or(0.0);
    result.b_minus_a = c.b_minus_a.value_or(0.0);
    result.relative_difference = c.relative_difference.value_or(0.0);
    result.a_to_b = deviation(c.a_to_b);
    result.b_to_a = deviation(c.b_to_a);
    result.max_deviation = c.max_deviation;
    result.complete = c.complete;
    result.bounds_difference = c.bounds_difference;
    return result;
  });
}

// .f3d import (T1).

AnalysisComparison analysis_compare_shapes(const ShapeList& a, const ShapeList& b,
                                           std::size_t samples, double fuzzy, double seconds,
                                           double booleans_above, double b_sliver_width,
                                           double resolution, bool volumes) {
  return guarded("comparison", [&] {
    const std::vector<TopoDS_Shape> mine = occt(a);
    const std::vector<TopoDS_Shape> theirs = occt(b);
    if (mine.empty() || theirs.empty()) {
      throw std::invalid_argument("there are no bodies to compare");
    }
    analysis::CompareOptions options;
    options.samples = samples;
    options.fuzzy = fuzzy;
    options.seconds = seconds;
    options.booleans_above = booleans_above;
    options.b_sliver_width = b_sliver_width;
    // (A point within it of the other side is measured there, mitcad#5394.)
    options.resolution = resolution > 0.0 ? resolution : 0.0;
    // (Without them the result's volumes are 0, mitcad#6072.)
    options.volumes = volumes;
    const analysis::Comparison c = analysis::compare(compound(mine), compound(theirs), options);
    AnalysisComparison result{};
    result.volume_a = c.volume_a;
    result.volume_b = c.volume_b;
    result.has_differences = c.a_minus_b.has_value() && c.b_minus_a.has_value();
    result.a_minus_b = c.a_minus_b.value_or(0.0);
    result.b_minus_a = c.b_minus_a.value_or(0.0);
    result.relative_difference = c.relative_difference.value_or(0.0);
    result.a_to_b = deviation(c.a_to_b);
    result.b_to_a = deviation(c.b_to_a);
    result.max_deviation = c.max_deviation;
    result.complete = c.complete;
    result.bounds_difference = c.bounds_difference;
    return result;
  });
}

namespace {

// The shape's boundary index under its lock, for a guarded query: `lock`,
// outside the guarded work, holds it (guarded), so that a crash does not
// leave it locked. What a crash leaves half set up in a probe is set up
// again by the next query (BoundaryIndex::prepare, on_face,
// boundary_distance), so the index stays with the shape.
std::shared_ptr<BoundaryIndex> locked_index(const geometry::Shape& shape, std::unique_lock<std::mutex>& lock) {
  std::shared_ptr<BoundaryIndex> index = BoundaryIndex::of(shape);
  lock = std::unique_lock<std::mutex>(index->mutex);
  return index;
}

} // namespace

rust::Vec<double> analysis_boundary_distances(const geometry::Shape& shape,
                                              rust::Slice<const double> points) {
  if (points.size() % 3 != 0) {
    throw std::invalid_argument("points come as x, y, z triples");
  }
  // The shape's boundary index, made by the first call and kept with the
  // shape (it never changes): the import asks about the same history
  // states for item after item, and setting up the faces' projections
  // takes most of the time. A crash inside OCCT is the error
  // "boundary distances: ..." (mitcad#2294).
  std::unique_lock<std::mutex> lock;
  return guarded("boundary distances", [&] {
    const std::shared_ptr<BoundaryIndex> index = locked_index(shape, lock);
    std::vector<BoundaryIndex::Probe>& probes = index->probes;
    // The point's distance from the face's surface where it projects inside
    // the face, else none (also when it is far from a free-form surface's
    // grid, or the projection from the nearest grid point finds no nearer
    // point: BoundaryIndex::nearest then measures it).
    const auto gap = [](BoundaryIndex::Probe& probe, const gp_Pnt& p) -> std::optional<double> {
      if (!probe.prepared) {
        BoundaryIndex::prepare(probe);
      } else if (probe.surface.IsNull()) {
        probe.surface = new ShapeAnalysis_Surface(BRep_Tool::Surface(probe.face));
      }
      gp_Pnt2d uv;
      if (probe.analytic) {
        uv = probe.surface->ValueOfUV(p, kOnBoundary);
      } else {
        std::size_t nearest = 0;
        double best = std::numeric_limits<double>::infinity();
        for (std::size_t k = 0; k < probe.grid.size(); ++k) {
          const double d = p.SquareDistance(probe.grid[k]);
          if (d < best) {
            best = d;
            nearest = k;
          }
        }
        if (probe.grid.empty() || std::sqrt(best) > probe.reach) {
          return std::nullopt;
        }
        if (probe.large) {
          // A local search from the nearest grid point only: when it fails,
          // NextValueOfUV falls back to the general projection, whose
          // search grid on such a spline takes gigabytes (memory limits
          // then end the process in OCCT). BoundaryIndex::nearest measures a
          // point it does not place.
          Extrema_GenLocateExtPS locate(*probe.surface->Adaptor3d());
          locate.Perform(p, probe.grid_uv[nearest].X(), probe.grid_uv[nearest].Y());
          if (!locate.IsDone()) {
            return std::nullopt;
          }
          double u = 0.0;
          double v = 0.0;
          locate.Point().Parameter(u, v);
          uv.SetCoord(u, v);
        } else {
          uv = probe.surface->NextValueOfUV(probe.grid_uv[nearest], p, kOnBoundary, -1.0);
        }
      }
      const double g = p.Distance(probe.surface->Value(uv));
      if (g > kNearBoundary) {
        return std::nullopt;
      }
      // A point on one of the face's edges is on the face. (Most points
      // asked about are edges' middles: the classifier finds them on the
      // boundary only by OCCT's exact classifier, which it sets up for the
      // whole face every time, a second a point on a face of a thousand
      // holes.)
      if (BoundaryIndex::boundary_distance(probe, p, kNearBoundary) < kNearBoundary) {
        return g;
      }
      if (probe.inside->Perform(uv) == TopAbs_OUT) {
        return std::nullopt;
      }
      return g;
    };
    const auto measure = [&](const gp_Pnt& p) {
      // On a face: zero. Else near one (a stored surface that the replay's
      // approximates), or measured.
      double near = std::numeric_limits<double>::infinity();
      for (BoundaryIndex::Probe& probe : probes) {
        if (probe.box.IsOut(p)) {
          continue;
        }
        const std::optional<double> g = gap(probe, p);
        if (!g) {
          continue;
        }
        if (*g <= kOnBoundary) {
          return 0.0;
        }
        near = std::min(near, *g);
      }
      if (near <= kNearBoundary) {
        return near;
      }
      return index->nearest(p);
    };
    rust::Vec<double> out;
    for (std::size_t i = 0; i < points.size(); i += 3) {
      const std::array<double, 3> key{points[i], points[i + 1], points[i + 2]};
      const auto known = index->known.find(key);
      if (known != index->known.end()) {
        out.push_back(known->second);
        continue;
      }
      const double d = measure(gp_Pnt(key[0], key[1], key[2]));
      index->known.emplace(key, d);
      out.push_back(d);
    }
    for (BoundaryIndex::Probe& probe : probes) {
      if (probe.large) {
        probe.surface.Nullify();
      }
    }
    return out;
  });
}

std::size_t analysis_whole_face_searches() { return whole_face_searches.load(); }

std::size_t analysis_endless_rays() { return endless_rays.load(); }

bool analysis_face_point(const geometry::Shape& shape, const std::vector<int>& faces,
                         const std::array<double, 3>& near, std::array<double, 3>& point,
                         std::array<double, 3>& normal) {
  if (faces.empty()) {
    return false;
  }
  std::unique_lock<std::mutex> lock;
  const auto work = [&] {
    const std::shared_ptr<BoundaryIndex> index = locked_index(shape, lock);
    const gp_Pnt p(near[0], near[1], near[2]);
    double best = std::numeric_limits<double>::infinity();
    bool found = false;
    for (const int face : faces) {
      if (face < 0 || static_cast<std::size_t>(face) >= index->by_face.size() ||
          index->by_face[static_cast<std::size_t>(face)] < 0) {
        return false;
      }
      BoundaryIndex::Probe& probe = index->probes[static_cast<std::size_t>(index->by_face[static_cast<std::size_t>(face)])];
      if (!probe.simple) {
        return false;
      }
      // Off the face, the nearest point is on its boundary: the distance
      // query finds it.
      const std::optional<gp_Pnt2d> uv = BoundaryIndex::projection_on_face(probe, p);
      if (!uv) {
        return false;
      }
      const gp_Pnt on = probe.surface->Value(*uv);
      const double d = p.Distance(on);
      // An edge's curve nearer than the surface (off it within the edge's
      // tolerance): OCCT's distance query finds that point.
      if (BoundaryIndex::boundary_distance(probe, p, d) < d - 1e-9) {
        return false;
      }
      if (d >= best) {
        continue;
      }
      gp_Pnt at;
      gp_Vec direction;
      BRepGProp_Face(probe.face).Normal(uv->X(), uv->Y(), at, direction);
      if (direction.Magnitude() <= gp::Resolution()) {
        continue;
      }
      const gp_Dir unit(direction);
      best = d;
      point = {on.X(), on.Y(), on.Z()};
      normal = {unit.X(), unit.Y(), unit.Z()};
      found = true;
    }
    return found;
  };
  // An exception of OCCT's, or a crash inside it (mitcad#2294), leaves the
  // point to geometry::face_point_normal.
  try {
    return guarded("face point", work);
  } catch (const geometry::Cancelled&) {
    throw;
  } catch (const std::runtime_error&) {
    return false;
  }
}

namespace {

// Points inside a closed solid by rays (mitcad#4853). OCCT's solid
// classifier checks each ray it casts against every edge whose box the
// ray's line crosses, by an extremum between the line and the edge's curve:
// for a B-spline edge (where two cylinders meet, an edge of a stored body)
// that is a global search taking milliseconds, and the import's region
// tests ask it of thousands of points (one 17-face part took 51 s for one
// cut's regions). Here a ray from the point crosses the solid's faces
// (IntCurvesFace_Intersector: the line against each face's surface, the
// hits classified on the face in its parameters; only of the faces whose
// boxes the line passes), and an odd number of crossings is inside. A ray
// is used only when it is clean: every hit inside its face
// (not on a boundary within the faces' tolerance), none
// tangent, no two hits nearer along it than the solid's largest edge or
// vertex tolerance (one crossing of two faces at a tolerant edge). Two
// clean rays in different directions must agree; a point within the
// classifier's tolerance of a face is on it (not inside), as OCCT's
// classifier answers it. A point the rays do not settle so (no two clean
// rays among seven, or two that disagree) is left to OCCT's classifier,
// and so is a solid with a shell that is not closed or a face without a
// surface (a mesh body).
//
// Left to it too are the points where a count of crossings and the
// classifier could answer differently (mitcad#7499): on the boundary of a
// face, or on its surface just beside it; on a solid with elementary faces
// only, nearer a face than the solid's tolerances (within an edge's or a
// vertex's tolerance the classifier finds a point on the solid); and where
// the first crossing's side is not the count's (shells that overlap or are
// turned the wrong way: the classifier goes by the side).
//
// On a solid with free-form faces a line through all of it is dear, OCCT's
// classifier's as well as a ray here: its crossings are looked for among the
// triangles of a net over each such face it passes (a point took OCCT's
// classifier some 7 ms beside one modelled thread, and 20 ms beside three;
// mitcad#7456). There a point is told first by segments to the nearest
// points told before (`tell`): an even number of crossings on the way is the
// same side. A segment meets the few faces beside it, and is held to a ray's
// rules: clean, and two in different directions, or one and a ray, must
// agree.
class RayClassifier {
public:
  // `box`: the solid's; `tolerance`: within it of a face a point is on the
  // face (mm).
  RayClassifier(const TopoDS_Shape& solid, const Bnd_Box& box, double tolerance) : on_(tolerance) {
    for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
      Face face;
      face.face = TopoDS::Face(it.Current());
      TopLoc_Location location;
      // (A face inside the material is no boundary: crossing it changes
      // nothing.)
      if (BRep_Tool::Surface(face.face, location).IsNull() ||
          (face.face.Orientation() != TopAbs_FORWARD && face.face.Orientation() != TopAbs_REVERSED)) {
        return;
      }
      switch (BRepAdaptor_Surface(face.face, false).GetType()) {
      case GeomAbs_Plane:
      case GeomAbs_Cylinder:
      case GeomAbs_Cone:
      case GeomAbs_Sphere:
      case GeomAbs_Torus:
        break;
      default:
        free_form_ = true;
      }
      faces_.push_back(std::move(face));
    }
    if (faces_.empty() || !shells_closed(solid)) {
      return;
    }
    const double across = std::sqrt(box.SquareExtent());
    reach_ = 0.25 * across;
    beyond_ = 0.01 * across;
    double widest = 0.0;
    for (TopExp_Explorer it(solid, TopAbs_EDGE); it.More(); it.Next()) {
      widest = std::max(widest, BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
    }
    for (TopExp_Explorer it(solid, TopAbs_VERTEX); it.More(); it.Next()) {
      widest = std::max(widest, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
    }
    apart_ = std::max(1e-6, 2.0 * widest);
    for (Face& face : faces_) {
      // From the surface and the edges' curves, not a display mesh, as
      // kept_faces.
      BRepBndLib::Add(face.face, face.box, false);
      face.box.Enlarge(beyond_ + apart_);
    }
    usable_ = true;
  }

  bool usable() const { return usable_; }

  // IN, OUT or ON where the rays settle the point, UNKNOWN where they leave
  // it. `inverted`: the solid holds the point at infinity (its faces turned
  // inside out), so an even number of crossings is inside.
  TopAbs_State classify(const gp_Pnt& p, bool inverted) {
    static const std::array<std::array<double, 3>, 7> directions = {{{0.31, 0.57, 0.76},
                                                                     {-0.62, 0.23, 0.75},
                                                                     {0.47, -0.81, 0.35},
                                                                     {-0.29, -0.44, -0.85},
                                                                     {0.83, 0.12, -0.54},
                                                                     {-0.71, 0.64, -0.29},
                                                                     {0.13, -0.36, 0.92}}};
    // The first clean answer, and whether a second has settled the point.
    std::optional<bool> first;
    TopAbs_State state = TopAbs_UNKNOWN;
    const auto settled = [&](bool inside) {
      if (!first) {
        first = inside;
        return false;
      }
      if (inside == *first) {
        state = inside ? TopAbs_IN : TopAbs_OUT;
      }
      return true;
    };
    Met met;
    for (const Told* other : told_near(p)) {
      if (other == nullptr) {
        continue;
      }
      const bool clean = segment(p, other->point, met);
      if (met.beside) {
        return TopAbs_UNKNOWN;
      }
      if (!clean) {
        continue;
      }
      if (met.on) {
        return TopAbs_ON;
      }
      if (settled(met.odd != other->inside)) {
        return state;
      }
    }
    for (const std::array<double, 3>& d : directions) {
      const bool clean = ray(p, gp_Dir(d[0], d[1], d[2]), met);
      if (met.beside) {
        return TopAbs_UNKNOWN;
      }
      if (!clean) {
        continue;
      }
      if (met.on) {
        return TopAbs_ON;
      }
      const bool inside = met.odd != inverted;
      if (met.leaves && *met.leaves != inside) {
        return TopAbs_UNKNOWN;
      }
      if (settled(inside)) {
        return state;
      }
    }
    return TopAbs_UNKNOWN;
  }

  // A point told, for the points near it; not one on a face.
  void tell(const gp_Pnt& p, bool inside) {
    if (!free_form_) {
      return;
    }
    if (told_.size() < kTold) {
      told_.push_back({p, inside});
      return;
    }
    told_[oldest_] = {p, inside};
    oldest_ = (oldest_ + 1) % kTold;
  }

private:
  // A face, the box a line must pass to cross it, and its intersector once
  // one has.
  struct Face {
    TopoDS_Face face;
    Bnd_Box box;
    std::unique_ptr<IntCurvesFace_Intersector> intersector;
  };

  struct Told {
    gp_Pnt point;
    bool inside = false;
  };

  // What a line from a point met.
  struct Met {
    // A face within the tolerance of the point.
    bool on = false;
    // A face so near the point, or its boundary there, that OCCT's
    // classifier is to tell the point.
    bool beside = false;
    // The faces, an odd number of times.
    bool odd = false;
    // Whether the first crossing leaves the material; none without one.
    std::optional<bool> leaves;
  };

  // The points kept to be reached from the next ones.
  static constexpr std::size_t kTold = 256;

  // Whether every shell of the solid is closed. BRep_Tool::IsClosed looks at
  // a shell's edges, but of a solid it only reads a flag that its builders
  // leave unset, so that nearly no solid came out closed and OCCT's
  // classifier told every point (mitcad#7456).
  static bool shells_closed(const TopoDS_Shape& solid) {
    TopExp_Explorer it(solid, TopAbs_SHELL);
    if (!it.More()) {
      return false;
    }
    for (; it.More(); it.Next()) {
      if (!BRep_Tool::IsClosed(it.Current())) {
        return false;
      }
    }
    return true;
  }

  // The nearest point told within reach, and the nearest in another
  // direction (over about 8 degrees from the first's); null without one.
  std::array<const Told*, 2> told_near(const gp_Pnt& p) const {
    std::array<const Told*, 2> out{nullptr, nullptr};
    const double least = std::max(1e-3, 10.0 * apart_);
    const auto nearest = [&](const auto& taken) {
      const Told* found = nullptr;
      double best = reach_;
      for (const Told& t : told_) {
        const double d = p.Distance(t.point);
        if (d > least && d < best && taken(t)) {
          best = d;
          found = &t;
        }
      }
      return found;
    };
    out[0] = nearest([](const Told&) { return true; });
    if (out[0] != nullptr) {
      const gp_Dir first(gp_Vec(p, out[0]->point));
      out[1] = nearest([&](const Told& t) { return first.Dot(gp_Dir(gp_Vec(p, t.point))) < 0.99; });
    }
    return out;
  }

  // One ray from `p` along `d`: false when it is not clean; else what it
  // met.
  bool ray(const gp_Pnt& p, const gp_Dir& d, Met& met) {
    ++endless_rays;
    return crossings(gp_Lin(p, d), -apart_, Precision::Infinite(), Precision::Infinite(), nullptr, met);
  }

  // The same of the segment from `p` to `end`; not clean either when a face
  // passes near `end`. (Looked for a little beyond both ends: the net over
  // a free-form face stands off it, and a crossing near an end can lie past
  // the end on the net.)
  bool segment(const gp_Pnt& p, const gp_Pnt& end, Met& met) {
    const double length = p.Distance(end);
    // (The faces' boxes are wider by what is looked for past its ends.)
    Bnd_Box reach;
    reach.Add(p);
    reach.Add(end);
    return crossings(gp_Lin(p, gp_Dir(gp_Vec(p, end))), -beyond_ - apart_, length + beyond_ + apart_, length, &reach,
                     met);
  }

  // The crossings of `line` from 0 to `length`, looked for between `from`
  // and `to`, on the faces whose boxes the line passes and `reach` (the
  // segment's own box, if it has an end) meets. False when they are not
  // clean; `met.beside` is told then too.
  bool crossings(const gp_Lin& line, double from, double to, double length, const Bnd_Box* reach, Met& met) {
    met = Met{};
    bool clean = true;
    // Where along the line, and whether it leaves the material there.
    std::vector<std::pair<double, bool>> hits;
    for (Face& face : faces_) {
      if ((reach != nullptr && face.box.IsOut(*reach)) || face.box.IsOut(line)) {
        continue;
      }
      try {
        if (!face.intersector) {
          // Hits within that band of the face's boundary count as on it:
          // such a line is not clean.
          face.intersector = std::make_unique<IntCurvesFace_Intersector>(face.face, apart_);
        }
        face.intersector->Perform(line, from, to);
      } catch (const Standard_Failure&) {
        return false;
      }
      if (!face.intersector->IsDone()) {
        return false;
      }
      for (int i = 1; i <= face.intersector->NbPnt(); ++i) {
        const double w = face.intersector->WParameter(i);
        const bool within = face.intersector->State(i) == TopAbs_IN;
        if (std::abs(w) <= on_ && within) {
          met.on = true;
          met.beside = false;
          return true;
        }
        // (A free-form face as near as that is left to the count: there
        // OCCT's classifier takes milliseconds a point.)
        if (std::abs(w) <= (free_form_ ? on_ : apart_)) {
          met.beside = true;
          clean = false;
          continue;
        }
        if (w < 0.0 || w > length + apart_) {
          continue;
        }
        const IntCurveSurface_TransitionOnCurve transition = face.intersector->Transition(i);
        if (w >= length - apart_ || !within || transition == IntCurveSurface_Tangent) {
          // (Another face may still pass through the point itself.)
          clean = false;
          continue;
        }
        hits.emplace_back(w, transition == IntCurveSurface_Out);
      }
    }
    if (!clean) {
      return false;
    }
    std::sort(hits.begin(), hits.end());
    for (std::size_t k = 1; k < hits.size(); ++k) {
      if (hits[k].first - hits[k - 1].first <= apart_) {
        return false;
      }
    }
    met.odd = hits.size() % 2 == 1;
    if (!hits.empty()) {
      met.leaves = hits.front().second;
    }
    return true;
  }

  std::vector<Face> faces_;
  // Within this of a face a point is on it (the classifier's tolerance).
  double on_ = 1e-7;
  // Hits nearer than this along a ray, or this near a face's boundary, make
  // the ray not clean (mm).
  double apart_ = 1e-6;
  // Whether a face is free-form: points are then told by segments first, to
  // points told nearer than `reach_`, looked for `beyond_` past their ends
  // (mm).
  bool free_form_ = false;
  double reach_ = 0.0;
  double beyond_ = 0.0;
  std::vector<Told> told_;
  std::size_t oldest_ = 0;
  bool usable_ = false;
};

// A point's hash, for the answers kept of a solid (KeptSolid::answers).
struct PointHash {
  std::size_t operator()(const std::array<double, 3>& p) const noexcept {
    std::size_t out = 0;
    for (const double v : p) {
      out = out * 1000003U + std::hash<double>{}(v);
    }
    return out;
  }
};

// The most answers kept of one solid (about a megabyte).
constexpr std::size_t kKeptAnswers = 20000;

// A solid's box, classifier and rays, kept for the next calls on the same
// solid (mitcad#2929): an import's replay tests points against the file's
// stored bodies and the bodies before an item at every depth of every
// region check, and setting the classifier up (an intersector for each
// face) cost more than the tests themselves on bodies of many faces.
struct KeptSolid {
  // Holds the solid, so no other solid can take its place in memory while
  // it is kept.
  TopoDS_Shape solid;
  Bnd_Box box;
  // Set up on the first point inside the box.
  std::unique_ptr<BRepClass3d_SolidClassifier> classifier;
  // The rays (RayClassifier, mitcad#4853), set up with the classifier, and
  // whether the solid holds the point at infinity (inside out).
  std::unique_ptr<RayClassifier> rays;
  bool inverted = false;
  // The points told so far, inside or not, by their exact coordinates
  // (mitcad#7239): on a body with modelled threads, spline faces all around
  // the point, one takes milliseconds, and CAM's search of threaded holes
  // asks for the same points of the same body after every change to a
  // setup.
  std::unordered_map<std::array<double, 3>, bool, PointHash> answers;
  // Testing points: still so at the next call when a crash inside OCCT
  // (which does not unwind the frames between on Linux and macOS) ended
  // the last one halfway, and then set up again.
  bool busy = false;
};

// The solids tested last on this thread, the latest at the end.
constexpr std::size_t kKeptSolids = 8;
thread_local std::vector<KeptSolid> t_kept_solids;

KeptSolid& kept_solid(const TopoDS_Shape& solid) {
  auto& kept = t_kept_solids;
  // (IsEqual: the same solid, location and orientation.)
  const auto found =
      std::find_if(kept.begin(), kept.end(), [&](const KeptSolid& k) { return k.solid.IsEqual(solid); });
  if (found != kept.end() && !found->busy) {
    std::rotate(found, found + 1, kept.end());
    return kept.back();
  }
  if (found != kept.end()) {
    kept.erase(found);
  }
  KeptSolid fresh;
  fresh.solid = solid;
  // The box from the surfaces and the edges' curves, not a display mesh
  // (mitcad#4310): a mesh's box ends at its nodes, up to the display
  // deviation inside a curved face, and a point just inside the face came
  // out outside in the window but inside in mitcad-cli, which makes no
  // display meshes. A face without a surface (a mesh body) still gives its
  // triangulation's box.
  BRepBndLib::Add(solid, fresh.box, false);
  if (kept.size() >= kKeptSolids) {
    kept.erase(kept.begin());
  }
  kept.push_back(std::move(fresh));
  return kept.back();
}

// A plane face's boundary for the segment crossings (mitcad#5048): where a
// line meets the face's plane, inside the face, outside it, or near its
// boundary (TopAbs_ON), which is left to OCCT's face intersector.
//
// OCCT's intersector classifies the point where a line meets a face with a
// classifier of the face's wires, which gives up on a wire it cannot walk
// as one chain (a wire through one vertex twice, as a boolean leaves where
// two of a sketch's outlines touch) and then classifies every point with
// the exact face classifier, against every edge of the face; and on a face
// whose edges' tolerances differ it sets that classifier up anew for a
// point outside. On the floor a cut left around a sketch's lettering,
// hundreds of holes, either took milliseconds a point: a region check's
// 15 495 lines through that one body took 138 s, and its cut's item ran
// out of time before its definitions were evaluated. These pieces are set
// up once per face and do not need the wires as chains: the boundary is
// every edge's curve in the plane, in pieces within a known distance of the
// curve, each edge's ends at its vertices (so the pieces close wherever the
// edges meet), and a point is inside where a ray from it crosses the pieces
// an odd number of times. A point within the face's largest tolerance and
// the pieces' distance from their curves of a piece is near the boundary:
// the intersector, at the same tolerances, settles it as before.
class PlaneBoundary {
 public:
  // The boundary of `face` and its plane (`plane`); none for a face that is
  // no plane or whose boundary cannot be read so (an edge without a curve or
  // a vertex, or no edges).
  static std::unique_ptr<PlaneBoundary> make(const TopoDS_Face& face, gp_Pln& plane) {
    try {
      const BRepAdaptor_Surface surface(face);
      if (surface.GetType() != GeomAbs_Plane) {
        return nullptr;
      }
      plane = surface.Plane();
      std::unique_ptr<PlaneBoundary> out(new PlaneBoundary());
      // The face's largest tolerance (as the intersector's wider band).
      double widest = BRep_Tool::Tolerance(face);
      for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
        widest = std::max(widest, BRep_Tool::Tolerance(edge));
        TopoDS_Vertex first;
        TopoDS_Vertex last;
        TopExp::Vertices(edge, first, last);
        if (first.IsNull() || last.IsNull()) {
          return nullptr;
        }
        widest = std::max({widest, BRep_Tool::Tolerance(first), BRep_Tool::Tolerance(last)});
        if (BRep_Tool::Degenerated(edge)) {
          continue;
        }
        // An internal or external edge is no boundary between the face and
        // its outside: it does not count in the ray's crossings, but a point
        // near it is still left to the intersector.
        const bool counts = edge.Orientation() == TopAbs_FORWARD || edge.Orientation() == TopAbs_REVERSED;
        if (!out->add_edge(edge, plane, uv(plane, BRep_Tool::Pnt(first)), uv(plane, BRep_Tool::Pnt(last)), counts)) {
          return nullptr;
        }
      }
      if (out->pieces_.empty()) {
        return nullptr;
      }
      for (Piece& p : out->pieces_) {
        p.band += widest + kMargin;
        out->widest_band_ = std::max(out->widest_band_, p.band);
      }
      out->index();
      return out;
    } catch (const Standard_Failure&) {
      // A face whose boundary OCCT cannot evaluate: the intersector alone.
      return nullptr;
    }
  }

  // Where (u, v) in the plane's parameters lies: inside or outside the
  // face, or near its boundary (TopAbs_ON).
  TopAbs_State classify(double u, double v) const {
    if (u < umin_ - widest_band_ || u > umax_ + widest_band_ || v < vmin_ - widest_band_ ||
        v > vmax_ + widest_band_) {
      return TopAbs_OUT;
    }
    const std::size_t row = row_of(v);
    bool inside = false;
    for (std::uint32_t k = first_[row]; k < first_[row + 1]; ++k) {
      const Piece& p = pieces_[rows_[k]];
      if (distance(p, u, v) <= p.band) {
        return TopAbs_ON;
      }
      // A ray from the point towards +u: each piece it crosses (one end
      // above the point's v, the other not) changes the side.
      if (p.counts && ((p.v1 > v) != (p.v2 > v))) {
        const double at = p.u1 + (v - p.v1) * (p.u2 - p.u1) / (p.v2 - p.v1);
        if (at > u) {
          inside = !inside;
        }
      }
    }
    return inside ? TopAbs_IN : TopAbs_OUT;
  }

 private:
  struct Piece {
    double u1;
    double v1;
    double u2;
    double v2;
    bool counts;
    // Within this of the piece a point is near the boundary: the piece's
    // distance from its curve, the face's largest tolerance and kMargin.
    double band;
  };

  // How far an arc's pieces may lie from it (mm), and beyond the face's
  // tolerances and the pieces' distance from their curves what is near the
  // boundary.
  static constexpr double kDeflection = 1e-3;
  static constexpr double kMargin = 1e-6;
  // The most pieces of one edge.
  static constexpr int kMostPieces = 4096;

  PlaneBoundary() = default;

  static gp_Pnt2d uv(const gp_Pln& plane, const gp_Pnt& p) {
    double u = 0.0;
    double v = 0.0;
    ElSLib::Parameters(plane, p, u, v);
    return gp_Pnt2d(u, v);
  }

  static double distance(const Piece& p, double u, double v) {
    const double du = p.u2 - p.u1;
    const double dv = p.v2 - p.v1;
    const double length2 = du * du + dv * dv;
    double t = 0.0;
    if (length2 > 0.0) {
      t = std::clamp(((u - p.u1) * du + (v - p.v1) * dv) / length2, 0.0, 1.0);
    }
    return std::hypot(u - (p.u1 + t * du), v - (p.v1 + t * dv));
  }

  // The edge's curve in pieces, from its first vertex (`from`) to its last
  // (`to`), each with its distance from the curve as its band. False where
  // the edge has no curve.
  bool add_edge(const TopoDS_Edge& edge, const gp_Pln& plane, const gp_Pnt2d& from, const gp_Pnt2d& to, bool counts) {
    if (!BRep_Tool::IsGeometric(edge)) {
      return false;
    }
    const BRepAdaptor_Curve curve(edge);
    const double f = curve.FirstParameter();
    const double l = curve.LastParameter();
    if (!(l > f) || !std::isfinite(f) || !std::isfinite(l)) {
      return false;
    }
    int count = 1;
    if (curve.GetType() == GeomAbs_Circle) {
      const double r = curve.Circle().Radius();
      const double step = r > kDeflection ? 2.0 * std::acos(1.0 - kDeflection / r) : 1.0;
      count = static_cast<int>(std::ceil((l - f) / step));
    } else if (curve.GetType() != GeomAbs_Line) {
      count = 64;
    }
    count = std::clamp(count, 1, kMostPieces);
    std::vector<gp_Pnt2d> points;
    points.reserve(static_cast<std::size_t>(count) + 1);
    points.push_back(from);
    for (int k = 1; k < count; ++k) {
      points.push_back(uv(plane, curve.Value(f + (l - f) * k / count)));
    }
    points.push_back(to);
    // Each piece's distance from the curve, measured at its quarters (the
    // most of an arc's is at its middle), with half again for what lies
    // between; the ends' too (a vertex within its tolerance of the curve),
    // on the edge's every piece.
    const double ends = std::max(from.Distance(uv(plane, curve.Value(f))), to.Distance(uv(plane, curve.Value(l))));
    for (int k = 0; k < count; ++k) {
      const gp_Pnt2d& a = points[static_cast<std::size_t>(k)];
      const gp_Pnt2d& b = points[static_cast<std::size_t>(k) + 1];
      Piece piece{a.X(), a.Y(), b.X(), b.Y(), counts, ends};
      if (curve.GetType() != GeomAbs_Line) {
        for (const double s : {0.25, 0.5, 0.75}) {
          const gp_Pnt2d on = uv(plane, curve.Value(f + (l - f) * (k + s) / count));
          piece.band = std::max(piece.band, 1.5 * distance(piece, on.X(), on.Y()));
        }
      }
      umin_ = std::min({umin_, a.X(), b.X()});
      umax_ = std::max({umax_, a.X(), b.X()});
      vmin_ = std::min({vmin_, a.Y(), b.Y()});
      vmax_ = std::max({vmax_, a.Y(), b.Y()});
      pieces_.push_back(piece);
    }
    return true;
  }

  std::size_t row_of(double v) const {
    const double at = std::floor((v - base_) / height_);
    if (!(at > 0.0)) {
      return 0;
    }
    return std::min(static_cast<std::size_t>(at), rows_count_ - 1);
  }

  // The pieces in rows across v, each in every row its v (within the band)
  // reaches, so a point's row holds every piece near it and every piece its
  // ray crosses.
  void index() {
    rows_count_ = std::clamp<std::size_t>(pieces_.size() / 4, 1, 4096);
    base_ = vmin_ - widest_band_;
    height_ = std::max((vmax_ + widest_band_ - base_) / static_cast<double>(rows_count_), 1e-9);
    std::vector<std::uint32_t> counts(rows_count_ + 1, 0);
    const auto span = [&](const Piece& p) {
      return std::make_pair(row_of(std::min(p.v1, p.v2) - p.band), row_of(std::max(p.v1, p.v2) + p.band));
    };
    for (const Piece& p : pieces_) {
      const auto [lo, hi] = span(p);
      for (std::size_t r = lo; r <= hi; ++r) {
        ++counts[r + 1];
      }
    }
    first_.assign(rows_count_ + 1, 0);
    for (std::size_t r = 0; r < rows_count_; ++r) {
      first_[r + 1] = first_[r] + counts[r + 1];
    }
    rows_.assign(first_[rows_count_], 0);
    std::vector<std::uint32_t> next(first_.begin(), first_.end() - 1);
    for (std::size_t i = 0; i < pieces_.size(); ++i) {
      const auto [lo, hi] = span(pieces_[i]);
      for (std::size_t r = lo; r <= hi; ++r) {
        rows_[next[r]++] = static_cast<std::uint32_t>(i);
      }
    }
  }

  std::vector<Piece> pieces_;
  // The largest piece's band.
  double widest_band_ = 0.0;
  double umin_ = std::numeric_limits<double>::infinity();
  double umax_ = -std::numeric_limits<double>::infinity();
  double vmin_ = std::numeric_limits<double>::infinity();
  double vmax_ = -std::numeric_limits<double>::infinity();
  std::size_t rows_count_ = 1;
  double base_ = 0.0;
  double height_ = 1.0;
  // The rows' pieces: row r's at rows_[first_[r]] up to rows_[first_[r + 1]].
  std::vector<std::uint32_t> first_;
  std::vector<std::uint32_t> rows_;
};

// A face of a shape whose segment crossings are looked for, with its box,
// its plane's boundary (a plane face's, set up when a segment first reaches
// the box) and its intersector (when a crossing is first left to it), kept
// for the next calls on the same shape (mitcad#2929): an import's replay
// finds the crossings of segments over a sketch's regions with the same
// stored bodies item after item, and setting a face up was the most of the
// time on faces with many holes.
struct KeptFace {
  TopoDS_Face face;
  Bnd_Box box;
  bool set_up = false;
  std::unique_ptr<IntCurvesFace_Intersector> intersector;
  std::unique_ptr<BRepGProp_Face> oriented;
  // A plane face's plane and boundary (PlaneBoundary, mitcad#5048); none on
  // other faces.
  gp_Pln plane;
  std::unique_ptr<PlaneBoundary> boundary;
};

struct KeptFaces {
  // Holds the shape, so no other shape can take its place in memory while
  // it is kept.
  TopoDS_Shape shape;
  std::vector<KeptFace> faces;
  // Finding crossings: still so at the next call when a crash inside OCCT
  // or an exception ended the last one halfway, and then set up again.
  bool busy = false;
};

// The shapes crossed last on this thread, the latest at the end (fewer than
// the solids: a body of thousands of spline faces keeps an intersector for
// each).
constexpr std::size_t kKeptCrossed = 4;
thread_local std::vector<std::unique_ptr<KeptFaces>> t_kept_crossed;

KeptFaces& kept_faces(const TopoDS_Shape& shape) {
  auto& kept = t_kept_crossed;
  const auto found = std::find_if(kept.begin(), kept.end(), [&](const std::unique_ptr<KeptFaces>& k) {
    return k->shape.IsEqual(shape);
  });
  if (found != kept.end() && !(*found)->busy) {
    std::rotate(found, found + 1, kept.end());
    return *kept.back();
  }
  if (found != kept.end()) {
    kept.erase(found);
  }
  auto fresh = std::make_unique<KeptFaces>();
  fresh->shape = shape;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    KeptFace face;
    face.face = TopoDS::Face(it.Current());
    // The face's box from its surface and its edges' curves, not from a
    // display mesh (mitcad#4263). A face the window has meshed for display
    // holds that triangulation, and a triangulation's box ends at its nodes:
    // on a flat face about the edges' chords, up to the display deflection
    // inside a circular rim. Segments 1 µm inside the rim (the outline
    // probes of Export Face as DXF and cut sheets) then missed the face,
    // so the window wrote a ring's top without its outer loop, which
    // mitcad-cli, whose bodies have no display meshes, kept. A face without
    // a surface (a mesh body) still gives its triangulation's box.
    BRepBndLib::Add(face.face, face.box, false);
    fresh->faces.push_back(std::move(face));
  }
  if (kept.size() >= kKeptCrossed) {
    kept.erase(kept.begin());
  }
  kept.push_back(std::move(fresh));
  return *kept.back();
}

// The segment crossings' intersector tolerance.
constexpr double kCrossingTolerance = 1e-7;

// Where a segment's `line` of `length` mm meets `plane`: its parameter
// along the line (`w`, mm) and the point's in the plane (`u`, `v`). False
// where the line runs along the plane or nearly so, or meets it within a
// micrometre of the segment's ends or beyond them: the intersector settles
// those.
bool meets_plane(const gp_Pln& plane, const gp_Lin& line, double length, double& w, double& u, double& v) {
  const gp_Dir& normal = plane.Axis().Direction();
  const double along = normal.Dot(line.Direction());
  if (std::abs(along) < 1e-6) {
    return false;
  }
  w = gp_Vec(line.Location(), plane.Location()).Dot(gp_Vec(normal)) / along;
  if (!(w > 1e-3) || !(w < length - 1e-3)) {
    return false;
  }
  ElSLib::Parameters(plane, ElCLib::Value(w, line), u, v);
  return true;
}

// A segment whose crossings are looked for: its line, its length and its box.
struct Segment {
  gp_Lin line;
  double length = 0.0;
  Bnd_Box reach;
};

// Where a segment (by its index) crosses a face: the fraction along it, and
// -1 where it enters the material, +1 where it leaves.
struct Crossing {
  std::size_t segment = 0;
  double at = 0.0;
  double side = 0.0;
};

// The crossings of the segments with one face, in the segments' order; the
// face is set up when a segment first reaches its box. Changes `face` and
// `out` alone, so that each face can have its own thread.
void cross_face(KeptFace& face, const std::vector<Segment>& segments, std::vector<Crossing>& out) {
  for (std::size_t s = 0; s < segments.size(); ++s) {
    const Segment& segment = segments[s];
    // The segment's own box, then its line through the face's box: a
    // segment oblique to the axes has a box as large as the body's,
    // which every face's box meets, and each face was intersected
    // with it (mitcad#4970: a region check over a body of large spline
    // faces took a minute and a half).
    if (face.box.IsOut(segment.reach) || face.box.IsOut(segment.line)) {
      continue;
    }
    if (!face.set_up) {
      face.set_up = true;
      face.oriented = std::make_unique<BRepGProp_Face>(face.face);
      face.boundary = PlaneBoundary::make(face.face, face.plane);
    }
    // A line through a plane face away from its boundary: a crossing
    // where the face's boundary has the point inside, none where outside,
    // without OCCT's classifier of the face's wires (PlaneBoundary,
    // mitcad#5048). Near the boundary the intersector settles it.
    double w = 0.0;
    double u = 0.0;
    double v = 0.0;
    if (face.boundary && meets_plane(face.plane, segment.line, segment.length, w, u, v)) {
      const TopAbs_State state = face.boundary->classify(u, v);
      if (state == TopAbs_OUT) {
        continue;
      }
      if (state == TopAbs_IN) {
        gp_Pnt point;
        gp_Vec normal;
        face.oriented->Normal(u, v, point, normal);
        const double along = normal.Dot(gp_Vec(segment.line.Direction()));
        if (std::abs(along) > 1e-9 * normal.Magnitude()) {
          out.push_back({s, w / segment.length, along < 0.0 ? -1.0 : 1.0});
        }
        continue;
      }
    }
    if (!face.intersector) {
      face.intersector = std::make_unique<IntCurvesFace_Intersector>(face.face, kCrossingTolerance);
    }
    face.intersector->Perform(segment.line, -1e-9, segment.length + 1e-9);
    if (!face.intersector->IsDone()) {
      continue;
    }
    for (int i = 1; i <= face.intersector->NbPnt(); ++i) {
      gp_Pnt point;
      gp_Vec normal;
      face.oriented->Normal(face.intersector->UParameter(i), face.intersector->VParameter(i), point, normal);
      const double along = normal.Dot(gp_Vec(segment.line.Direction()));
      if (std::abs(along) <= 1e-9 * normal.Magnitude()) {
        continue;
      }
      out.push_back({s, face.intersector->WParameter(i) / segment.length, along < 0.0 ? -1.0 : 1.0});
    }
  }
}

}  // namespace

rust::Vec<bool> analysis_points_inside(const geometry::Shape& shape, rust::Slice<const double> points) {
  return guarded("points inside", [&] {
    if (points.size() % 3 != 0) {
      throw std::invalid_argument("points come as x, y, z triples");
    }
    const std::size_t count = points.size() / 3;
    std::vector<bool> inside(count, false);
    try {
      for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
        // One classifier per solid, kept across calls (its set-up is the
        // expensive part), and points outside the solid's box are outside
        // (the box: kept_solid).
        KeptSolid& solid = kept_solid(it.Current());
        std::vector<std::size_t> candidates;
        for (std::size_t i = 0; i < count; ++i) {
          if (!inside[i] && !solid.box.IsOut(gp_Pnt(points[3 * i], points[3 * i + 1], points[3 * i + 2]))) {
            candidates.push_back(i);
          }
        }
        if (candidates.empty()) {
          continue;
        }
        constexpr double tolerance = 1e-7;
        solid.busy = true;
        if (!solid.classifier) {
          solid.classifier = std::make_unique<BRepClass3d_SolidClassifier>(solid.solid);
          // By rays first (RayClassifier, mitcad#4853), OCCT's classifier
          // for the points they leave. Whether the solid holds the point at
          // infinity (inside out) from the classifier, once.
          solid.rays = std::make_unique<RayClassifier>(solid.solid, solid.box, tolerance);
          solid.inverted = false;
          if (solid.rays->usable()) {
            solid.classifier->PerformInfinitePoint(tolerance);
            solid.inverted = solid.classifier->State() == TopAbs_IN;
          }
        }
        for (const std::size_t i : candidates) {
          const std::array<double, 3> at{points[3 * i], points[3 * i + 1], points[3 * i + 2]};
          const auto told = solid.answers.find(at);
          if (told != solid.answers.end()) {
            inside[i] = told->second;
            continue;
          }
          const gp_Pnt p(at[0], at[1], at[2]);
          TopAbs_State state =
              solid.rays->usable() ? solid.rays->classify(p, solid.inverted) : TopAbs_UNKNOWN;
          if (state == TopAbs_UNKNOWN) {
            solid.classifier->Perform(p, tolerance);
            state = solid.classifier->State();
          }
          const bool in = state == TopAbs_IN;
          if (in || state == TopAbs_OUT) {
            solid.rays->tell(p, in);
          }
          inside[i] = in;
          if (solid.answers.size() >= kKeptAnswers) {
            solid.answers.clear();
          }
          solid.answers.emplace(at, in);
        }
        solid.busy = false;
      }
    } catch (...) {
      // A classifier an exception (or a crash OCCT turned into one) left
      // half way is not kept.
      t_kept_solids.clear();
      throw;
    }
    rust::Vec<bool> out;
    for (const bool in : inside) {
      out.push_back(in);
    }
    return out;
  });
}

rust::Vec<double> analysis_segment_crossings(const geometry::Shape& shape, rust::Slice<const double> segment) {
  return guarded("segment crossings", [&] {
    if (segment.size() != 6) {
      throw std::invalid_argument("a segment comes as two x, y, z triples");
    }
    const gp_Pnt from(segment[0], segment[1], segment[2]);
    const gp_Pnt to(segment[3], segment[4], segment[5]);
    const double length = from.Distance(to);
    if (length < Precision::Confusion()) {
      throw std::invalid_argument("the segment has no length");
    }
    const gp_Lin line(from, gp_Dir(gp_Vec(from, to)));
    Bnd_Box reach;
    reach.Add(from);
    reach.Add(to);
    reach.Enlarge(1e-6);
    // Only the faces whose boxes the segment reaches are intersected: their
    // set-up is the expensive part, and a classifier sets up every face (a
    // modelled thread's stored body has hundreds of spline faces).
    std::vector<std::pair<double, double>> found;
    for (TopExp_Explorer it(shape.occt(), TopAbs_FACE); it.More(); it.Next()) {
      const TopoDS_Face& face = TopoDS::Face(it.Current());
      // From the surface and the edges' curves, not a display mesh (mitcad#4263):
      // see analysis_segments_crossings.
      Bnd_Box box;
      BRepBndLib::Add(face, box, false);
      if (box.IsOut(reach)) {
        continue;
      }
      IntCurvesFace_Intersector intersector(face, 1e-7);
      intersector.Perform(line, -1e-9, length + 1e-9);
      if (!intersector.IsDone()) {
        continue;
      }
      const BRepGProp_Face oriented(face);
      for (int i = 1; i <= intersector.NbPnt(); ++i) {
        gp_Pnt point;
        gp_Vec normal;
        // The normal points out of the material (the face's orientation).
        oriented.Normal(intersector.UParameter(i), intersector.VParameter(i), point, normal);
        const double along = normal.Dot(gp_Vec(line.Direction()));
        if (std::abs(along) <= 1e-9 * normal.Magnitude()) {
          continue; // touches the face without crossing it
        }
        found.emplace_back(intersector.WParameter(i) / length, along < 0.0 ? -1.0 : 1.0);
      }
    }
    std::sort(found.begin(), found.end());
    rust::Vec<double> out;
    for (std::size_t i = 0; i < found.size(); ++i) {
      // A crossing on an edge is found on each of its faces.
      if (i > 0 && std::abs(found[i].first - found[i - 1].first) < 1e-9 && found[i].second == found[i - 1].second) {
        continue;
      }
      out.push_back(found[i].first);
      out.push_back(found[i].second);
    }
    return out;
  });
}

rust::Vec<double> analysis_segments_crossings(const geometry::Shape& shape, rust::Slice<const double> segments) {
  return guarded("segment crossings", [&] {
    if (segments.size() % 6 != 0) {
      throw std::invalid_argument("segments come as two x, y, z triples each");
    }
    const std::size_t count = segments.size() / 6;
    std::vector<Segment> lines(count);
    for (std::size_t s = 0; s < count; ++s) {
      const gp_Pnt from(segments[6 * s], segments[6 * s + 1], segments[6 * s + 2]);
      const gp_Pnt to(segments[6 * s + 3], segments[6 * s + 4], segments[6 * s + 5]);
      lines[s].length = from.Distance(to);
      if (lines[s].length < Precision::Confusion()) {
        throw std::invalid_argument("a segment has no length");
      }
      lines[s].line = gp_Lin(from, gp_Dir(gp_Vec(from, to)));
      lines[s].reach.Add(from);
      lines[s].reach.Add(to);
      lines[s].reach.Enlarge(1e-6);
    }
    // As analysis_segment_crossings for each segment, with each face's set-up
    // (its intersector and the classifier of its wires, the expensive part on
    // a face with hundreds of holes) made once for all the segments that
    // reach its box (mitcad#181: the probes of a sketch's regions on a body of
    // 5 000 faces took 1.5 s each), and kept for the next calls on the same
    // shape (kept_faces, mitcad#2929).
    std::vector<std::vector<std::pair<double, double>>> found(count);
    KeptFaces& kept = kept_faces(shape.occt());
    kept.busy = true;
    // Each face on its own, on all cores (mitcad#7336): a face's set-up and
    // its lines are asked of its own intersector and boundary by one thread
    // only (OCCT's classifier of a face's wires is not safe to ask from two
    // at once, not even its const calls). On a body of 300 faces, large
    // splines among them, one face after another took 0.4 to 0.8 s for each
    // new body. A few lines through a few faces stay on the calling thread.
    constexpr std::size_t few = 1024;
    std::vector<std::vector<Crossing>> through(kept.faces.size());
    std::vector<std::exception_ptr> errors(kept.faces.size());
    OSD_Parallel::For(
        0, static_cast<int>(kept.faces.size()),
        [&](int i) {
          const auto k = static_cast<std::size_t>(i);
          try {
            // (A crash inside OCCT on this thread is this face's error too.)
            OCC_CATCH_SIGNALS
            cross_face(kept.faces[k], lines, through[k]);
          } catch (...) {
            errors[k] = std::current_exception();
          }
        },
        kept.faces.size() < 2 || kept.faces.size() * count < few);
    for (const std::exception_ptr& error : errors) {
      if (error) {
        std::rethrow_exception(error);
      }
    }
    // (In the faces' order, as one face after another found them.)
    for (const std::vector<Crossing>& crossings : through) {
      for (const Crossing& crossing : crossings) {
        found[crossing.segment].emplace_back(crossing.at, crossing.side);
      }
    }
    kept.busy = false;
    rust::Vec<double> out;
    for (auto& crossings : found) {
      std::sort(crossings.begin(), crossings.end());
      std::vector<double> distinct;
      for (std::size_t i = 0; i < crossings.size(); ++i) {
        if (i > 0 && std::abs(crossings[i].first - crossings[i - 1].first) < 1e-9 &&
            crossings[i].second == crossings[i - 1].second) {
          continue;
        }
        distinct.push_back(crossings[i].first);
        distinct.push_back(crossings[i].second);
      }
      out.push_back(static_cast<double>(distinct.size() / 2));
      for (const double v : distinct) {
        out.push_back(v);
      }
    }
    return out;
  });
}

rust::Vec<AnalysisEdgeMiddle> analysis_edge_middles(const geometry::Shape& shape) {
  return guarded("edge middles", [&] {
    rust::Vec<AnalysisEdgeMiddle> out;
    for (const geometry::EdgeMiddle& middle : geometry::edge_middles(shape)) {
      AnalysisEdgeMiddle m;
      m.name = rust::String(middle.name);
      m.point = {middle.point.X(), middle.point.Y(), middle.point.Z()};
      m.tangent = {middle.tangent.X(), middle.tangent.Y(), middle.tangent.Z()};
      m.length = middle.length;
      out.push_back(std::move(m));
    }
    return out;
  });
}

rust::Vec<AnalysisFacePoints> analysis_face_points(const geometry::Shape& shape) {
  return guarded("face points", [&] {
    rust::Vec<AnalysisFacePoints> out;
    for (const geometry::FacePoints& face : geometry::face_points(shape)) {
      AnalysisFacePoints f;
      f.name = rust::String(face.name);
      for (const gp_Pnt& p : face.points) {
        f.points.push_back(p.X());
        f.points.push_back(p.Y());
        f.points.push_back(p.Z());
      }
      out.push_back(std::move(f));
    }
    return out;
  });
}

rust::Vec<AnalysisNewFace> analysis_new_faces(const ShapeList& before, const geometry::Shape& after,
                                              std::size_t count) {
  return guarded("new faces", [&] {
    const int points = static_cast<int>(std::min<std::size_t>(count, 1024));
    rust::Vec<AnalysisNewFace> out;
    for (const geometry::NewFace& face : geometry::new_faces(shapes_of(before), after, points)) {
      AnalysisNewFace f;
      f.area = face.area;
      for (const gp_Pnt& p : face.points) {
        f.points.push_back(p.X());
        f.points.push_back(p.Y());
        f.points.push_back(p.Z());
      }
      out.push_back(std::move(f));
    }
    return out;
  });
}

rust::Vec<double> analysis_changed_volume(const ShapeList& before, const ShapeList& after) {
  return guarded("changed volume", [&] {
    const geometry::ChangedVolume changed = geometry::changed_volume(shapes_of(before), shapes_of(after));
    rust::Vec<double> out;
    out.push_back(changed.volume);
    out.push_back(changed.slack);
    out.push_back(changed.widest);
    return out;
  });
}

std::size_t analysis_face_count(const geometry::Shape& shape) {
  // The shape's own map of its faces (TopExp's, made with it): the .f3d
  // import counts the faces of every body it measures, and mapping a body
  // of 23 000 faces again each time took a tenth of its replay (mitcad#119).
  return static_cast<std::size_t>(shape.face_count());
}

std::size_t analysis_edge_count(const geometry::Shape& shape) {
  return static_cast<std::size_t>(shape.edge_count());
}

// Face boxes (the .f3d import's face lookups through a point, mitcad#119).

rust::Vec<double> analysis_face_boxes(const geometry::Shape& shape) {
  return guarded("face boxes", [&] {
    rust::Vec<double> out;
    const std::vector<std::array<double, 6>> boxes = geometry::face_boxes(shape);
    out.reserve(6 * boxes.size());
    for (const std::array<double, 6>& box : boxes) {
      for (const double value : box) {
        out.push_back(value);
      }
    }
    return out;
  });
}

} // namespace mitcad::bridge
