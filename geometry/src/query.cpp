// SPDX-License-Identifier: MIT
#include "mitcad/geometry/query.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <map>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepClass_FClassifier.hxx>
#include <BRepClass_FaceExplorer.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRepTopAdaptor_FClass2d.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BndLib_AddSurface.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Line.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_Map.hxx>
#include <OSD_Parallel.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <gp.hxx>
#include <gp_Mat.hxx>
#include <gp_Pnt2d.hxx>

#include "mitcad/analysis/common.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/trimmed_box.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

const char* surface_type(const TopoDS_Face& face) {
  // (The surface's type needs no parameter bounds of the face.)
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

const char* curve_type(const TopoDS_Edge& edge) {
  if (BRep_Tool::Degenerated(edge)) {
    return "degenerate";
  }
  switch (BRepAdaptor_Curve(edge).GetType()) {
  case GeomAbs_Line:
    return "line";
  case GeomAbs_Circle:
    return "circle";
  case GeomAbs_Ellipse:
    return "ellipse";
  case GeomAbs_Hyperbola:
    return "hyperbola";
  case GeomAbs_Parabola:
    return "parabola";
  case GeomAbs_BezierCurve:
    return "bezier";
  case GeomAbs_BSplineCurve:
    return "bspline";
  case GeomAbs_OffsetCurve:
    return "offset";
  default:
    return "other";
  }
}

} // namespace

MassProperties mass_properties(const Shape& shape) {
  return detail::run("mass properties", [&] {
    MassProperties result;
    if (shape.occt().IsNull()) {
      return result;
    }
    if (const auto measured = shape.measured()) {
      const auto& m = *measured;
      result.volume = m[0];
      result.area = m[1];
      result.center = gp_Pnt(m[2], m[3], m[4]);
      return result;
    }
    // The analysis library's integrals, as every reported volume.
    // A sheet (no solid, and an open shell or open faces outside any shell)
    // encloses nothing: then only closed shells count. Closed shells without a
    // solid, and mesh bodies (faces without a surface carrying triangles, no
    // edges), keep their volume. A surface loft of two rings with Tangent
    // Edges Merge is one face outside any shell with free boundary edges:
    // counted as closed, it had a volume and that volume's centre instead of
    // its area's (mitcad#3912).
    bool sheet = false;
    if (!TopExp_Explorer(shape.occt(), TopAbs_SOLID).More()) {
      for (TopExp_Explorer it(shape.occt(), TopAbs_SHELL); it.More() && !sheet; it.Next()) {
        sheet = !BRep_Tool::IsClosed(it.Current());
      }
      // The faces outside any shell that have a surface, taken together: their
      // seams and shared edges pair up, an edge used once leaves them open.
      TopoDS_Shell loose;
      BRep_Builder builder;
      builder.MakeShell(loose);
      bool any_loose = false;
      for (TopExp_Explorer it(shape.occt(), TopAbs_FACE, TopAbs_SHELL); it.More(); it.Next()) {
        const TopoDS_Face& face = TopoDS::Face(it.Current());
        TopLoc_Location location;
        if (!BRep_Tool::Surface(face, location).IsNull()) {
          builder.Add(loose, face);
          any_loose = true;
        }
      }
      if (!sheet && any_loose) {
        sheet = !BRep_Tool::IsClosed(loose);
      }
    }
    // (Both in one pass over the faces, each as its own call gives it,
    // mitcad#4882.)
    const analysis::Measures measures = analysis::volume_and_surface_properties(shape.occt(), sheet);
    const GProp_GProps& volume = measures.volume;
    const GProp_GProps& surface = measures.surface;
    result.volume = volume.Mass();
    result.area = surface.Mass();
    result.center = result.volume > 0.0 ? volume.CentreOfMass() : surface.CentreOfMass();
    shape.set_measured({result.volume, result.area, result.center.X(), result.center.Y(),
                        result.center.Z()});
    return result;
  });
}

double volume(const Shape& shape) { return mass_properties(shape).volume; }

MassProperties fixed_point_properties(const Shape& shape) {
  return detail::run("mass properties", [&] {
    MassProperties result;
    if (shape.occt().IsNull()) {
      return result;
    }
    gp_XYZ moment(0.0, 0.0, 0.0);
    for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
      GProp_GProps solid;
      BRepGProp::VolumeProperties(it.Current(), solid);
      const double volume = std::abs(solid.Mass());
      result.volume += volume;
      moment += volume * solid.CentreOfMass().XYZ();
    }
    GProp_GProps surface;
    BRepGProp::SurfaceProperties(shape.occt(), surface);
    result.area = surface.Mass();
    if (result.volume > 0.0) {
      result.center = gp_Pnt(moment / result.volume);
    } else {
      result.center = surface.CentreOfMass();
    }
    return result;
  });
}

double signed_volume_about(const Shape& shape, const gp_Pnt& at) {
  return detail::run("signed volume", [&] {
    std::vector<TopoDS_Face> faces;
    for (TopExp_Explorer it(shape.occt(), TopAbs_FACE); it.More(); it.Next()) {
      faces.push_back(TopoDS::Face(it.Current()));
    }
    return analysis::faces_volume(faces, at).Mass();
  });
}

std::array<double, 6> second_moments(const Shape& shape) {
  return detail::run("second moments", [&] {
    std::array<double, 6> result{};
    if (shape.occt().IsNull()) {
      return result;
    }
    const GProp_GProps props = analysis::volume_properties(shape.occt());
    // (The inertia tensor about the centre of mass is the moments' trace on
    // the diagonal less the moments.)
    const gp_Mat inertia = props.MatrixOfInertia();
    const double half_trace = 0.5 * (inertia.Value(1, 1) + inertia.Value(2, 2) + inertia.Value(3, 3));
    const double volume = props.Mass();
    const gp_XYZ centre = props.CentreOfMass().XYZ();
    const auto moment = [&](int i, int j) {
      return (i == j ? half_trace : 0.0) - inertia.Value(i, j) + volume * centre.Coord(i) * centre.Coord(j);
    };
    result = {moment(1, 1), moment(2, 2), moment(3, 3), moment(2, 3), moment(1, 3), moment(1, 2)};
    return result;
  });
}

VertexMean vertex_mean(const Shape& shape) {
  return detail::run("vertex mean", [&] {
    VertexMean result;
    gp_XYZ sum(0.0, 0.0, 0.0);
    for (TopExp_Explorer it(shape.occt(), TopAbs_VERTEX); it.More(); it.Next()) {
      sum += BRep_Tool::Pnt(TopoDS::Vertex(it.Current())).XYZ();
      ++result.count;
    }
    if (result.count > 0) {
      result.point = gp_Pnt(sum / static_cast<double>(result.count));
    }
    return result;
  });
}

double faces_area(const std::vector<TopoDS_Face>& faces) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const TopoDS_Face& face : faces) {
    builder.Add(compound, face);
  }
  return analysis::surface_properties(compound, true).Mass();
}

BoundingBox bounding_box(const Shape& shape) {
  return detail::run("bounding box", [&] {
    BoundingBox result;
    if (shape.occt().IsNull()) {
      return result;
    }
    if (const auto bounds = shape.bounds()) {
      const auto& b = *bounds;
      result.empty = false;
      result.min = gp_Pnt(b[0], b[1], b[2]);
      result.max = gp_Pnt(b[3], b[4], b[5]);
      return result;
    }
    // The trimmed faces' box, not their surfaces' over the parameters
    // their boundaries span (mitcad#2020); faces on all cores, none after a
    // request to stop (mitcad#7744: a sketch's read of the bodies that gives
    // way to the user's next action).
    const CancelSource* const source = cancel_source();
    Bnd_Box box = trimmed_box(shape.occt(), nullptr,
                              [source] { return source != nullptr && source->cancel_requested(); });
    throw_if_cancelled();
    if (box.IsVoid()) {
      // A mesh body has only triangulations.
      BRepBndLib::Add(shape.occt(), box, true);
    }
    if (box.IsVoid()) {
      return result;
    }
    double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
    box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
    result.empty = false;
    result.min = gp_Pnt(xmin, ymin, zmin);
    result.max = gp_Pnt(xmax, ymax, zmax);
    shape.set_bounds({xmin, ymin, zmin, xmax, ymax, zmax});
    return result;
  });
}

std::vector<BoundingBox> bounding_boxes(const std::vector<std::shared_ptr<Shape>>& shapes) {
  // Each shape once: bounding_box keeps its box on the shape.
  std::vector<const Shape*> distinct;
  std::map<const Shape*, std::size_t> index;
  std::vector<std::size_t> slot(shapes.size(), 0);
  for (std::size_t i = 0; i < shapes.size(); ++i) {
    const Shape* shape = shapes[i].get();
    const auto [at, added] = index.emplace(shape, distinct.size());
    if (added) {
      distinct.push_back(shape);
    }
    slot[i] = at->second;
  }
  std::vector<BoundingBox> boxes(distinct.size());
  std::vector<std::exception_ptr> errors(distinct.size());
  OSD_Parallel::For(
      0, static_cast<int>(distinct.size()),
      [&](int i) {
        const auto k = static_cast<std::size_t>(i);
        try {
          if (distinct[k] != nullptr) {
            boxes[k] = bounding_box(*distinct[k]);
          }
        } catch (...) {
          errors[k] = std::current_exception();
        }
      },
      distinct.size() < 2);
  std::vector<BoundingBox> result;
  result.reserve(shapes.size());
  for (std::size_t i = 0; i < shapes.size(); ++i) {
    if (errors[slot[i]]) {
      std::rethrow_exception(errors[slot[i]]);
    }
    result.push_back(boxes[slot[i]]);
  }
  return result;
}

BoundingBox enclosing_box(const Shape& shape) {
  return detail::run("enclosing box", [&] {
    BoundingBox result;
    if (shape.occt().IsNull()) {
      return result;
    }
    if (const auto bounds = shape.bounds()) {
      const auto& b = *bounds;
      result.empty = false;
      result.min = gp_Pnt(b[0], b[1], b[2]);
      result.max = gp_Pnt(b[3], b[4], b[5]);
      return result;
    }
    if (const auto bounds = shape.enclosing_bounds()) {
      const auto& b = *bounds;
      result.empty = false;
      result.min = gp_Pnt(b[0], b[1], b[2]);
      result.max = gp_Pnt(b[3], b[4], b[5]);
      return result;
    }
    // The faces' control points, not the optimum of each curved face
    // (OCCT's particle swarm: seconds for a body of thousands of spline
    // faces), and the shape's tolerances: a box that holds the shape. Kept
    // apart from the shape's own box, the tight one (mitcad#1656).
    Bnd_Box box;
    BRepBndLib::Add(shape.occt(), box, false);
    if (box.IsVoid()) {
      return bounding_box(shape);
    }
    double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
    box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
    result.empty = false;
    result.min = gp_Pnt(xmin, ymin, zmin);
    result.max = gp_Pnt(xmax, ymax, zmax);
    shape.set_enclosing_bounds({xmin, ymin, zmin, xmax, ymax, zmax});
    return result;
  });
}

namespace {

// The tight box of one face (its trimmed face's, mitcad#2020) or edge; a
// mesh face's from its triangles.
BoundingBox item_box(const TopoDS_Shape& item) {
  if (item.IsNull()) {
    return {};
  }
  Bnd_Box box;
  if (item.ShapeType() == TopAbs_FACE) {
    box = trimmed_face_box(TopoDS::Face(item));
  } else {
    BRepBndLib::AddOptimal(item, box, false, false);
  }
  if (box.IsVoid()) {
    BRepBndLib::Add(item, box, true);
  }
  BoundingBox result;
  if (box.IsVoid()) {
    return result;
  }
  double xmin = 0, ymin = 0, zmin = 0, xmax = 0, ymax = 0, zmax = 0;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  result.empty = false;
  result.min = gp_Pnt(xmin, ymin, zmin);
  result.max = gp_Pnt(xmax, ymax, zmax);
  return result;
}

// The boxes of the items at `indices`, on all cores.
template <typename Item>
std::vector<BoundingBox> item_boxes(const std::vector<int>& indices, int count, Item item) {
  std::vector<TopoDS_Shape> items;
  items.reserve(indices.size());
  for (const int i : indices) {
    if (i < 0 || i >= count) {
      throw std::out_of_range("no item " + std::to_string(i) + " of " + std::to_string(count));
    }
    items.push_back(item(i));
  }
  std::vector<BoundingBox> boxes(items.size());
  std::vector<std::exception_ptr> errors(items.size());
  OSD_Parallel::For(
      0, static_cast<int>(items.size()),
      [&](int i) {
        const auto k = static_cast<std::size_t>(i);
        try {
          boxes[k] = item_box(items[k]);
        } catch (...) {
          errors[k] = std::current_exception();
        }
      },
      items.size() < 8);
  for (const std::exception_ptr& error : errors) {
    if (error) {
      std::rethrow_exception(error);
    }
  }
  return boxes;
}

} // namespace

std::vector<BoundingBox> face_bounding_boxes(const Shape& shape, const std::vector<int>& faces) {
  return detail::run("face boxes",
                     [&] { return item_boxes(faces, shape.face_count(), [&](int i) { return shape.face(i); }); });
}

std::vector<BoundingBox> edge_bounding_boxes(const Shape& shape, const std::vector<int>& edges) {
  return detail::run("edge boxes", [&] {
    return item_boxes(edges, shape.edge_count(), [&](int i) -> TopoDS_Shape {
      const TopoDS_Edge& edge = shape.edge(i);
      // A degenerate edge has no curve: no box.
      return BRep_Tool::Degenerated(edge) ? TopoDS_Shape() : TopoDS_Shape(edge);
    });
  });
}

std::vector<FaceInfo> face_infos(const Shape& shape) {
  return detail::run("faces", [&] {
    // The faces' kinds and areas are measured once per shape (it never
    // changes), on all cores: the area integrals of a body of thousands of
    // faces took seconds a call, and the .f3d import asks for them again
    // and again.
    std::shared_ptr<const Shape::FaceMeasures> measures = shape.face_measures();
    if (!measures) {
      // (The faces read here: the input check's bookkeeping is the
      // calling thread's.)
      std::vector<TopoDS_Face> each;
      for (int i = 0; i < shape.face_count(); ++i) {
        each.push_back(shape.face(i));
      }
      auto measured = std::make_shared<Shape::FaceMeasures>(each.size());
      std::vector<std::exception_ptr> errors(each.size());
      const CancelSource* source = cancel_source();
      OSD_Parallel::For(
          0, static_cast<int>(each.size()),
          [&](int i) {
            const auto k = static_cast<std::size_t>(i);
            try {
              if (source != nullptr && source->cancel_requested()) {
                throw Cancelled();
              }
              (*measured)[k] = {surface_type(each[k]), analysis::surface_properties(each[k]).Mass()};
            } catch (...) {
              errors[k] = std::current_exception();
            }
          },
          each.size() < 8);
      for (const std::exception_ptr& error : errors) {
        if (error) {
          std::rethrow_exception(error);
        }
      }
      shape.set_face_measures(measured);
      measures = std::move(measured);
    }
    std::vector<FaceInfo> faces;
    faces.reserve(measures->size());
    for (int i = 0; i < shape.face_count(); ++i) {
      const Shape::FaceMeasure& measure = (*measures)[static_cast<std::size_t>(i)];
      faces.push_back({shape.face_names(i), measure.surface, measure.area});
    }
    return faces;
  });
}

std::vector<EdgeInfo> edge_infos(const Shape& shape) {
  return detail::run("edges", [&] {
    std::vector<EdgeInfo> edges;
    for (int i = 0; i < shape.edge_count(); ++i) {
      GProp_GProps props;
      BRepGProp::LinearProperties(shape.edge(i), props);
      edges.push_back({shape.edge_name(i), curve_type(shape.edge(i)), props.Mass()});
    }
    return edges;
  });
}

std::vector<EdgeMiddle> edge_middles(const Shape& shape) {
  // Kept by the shape once worked out (Shape::kept_edge_middles); kept only
  // when the run did not fail.
  if (const auto kept = std::static_pointer_cast<const std::vector<EdgeMiddle>>(shape.kept_edge_middles())) {
    return *kept;
  }
  auto middles = std::make_shared<const std::vector<EdgeMiddle>>(detail::run("edges", [&] {
    std::vector<EdgeMiddle> middles;
    for (int i = 0; i < shape.edge_count(); ++i) {
      const std::string& name = shape.edge_name(i);
      if (name.empty()) {
        continue;
      }
      TopoDS_Edge edge = shape.edge(i);
      edge.Orientation(TopAbs_FORWARD);
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      const double length = GCPnts_AbscissaPoint::Length(curve);
      const GCPnts_AbscissaPoint at(curve, length / 2.0, curve.FirstParameter());
      if (!at.IsDone()) {
        continue;
      }
      gp_Pnt point;
      gp_Vec tangent;
      curve.D1(at.Parameter(), point, tangent);
      if (tangent.Magnitude() <= gp::Resolution()) {
        continue;
      }
      middles.push_back({name, point, tangent.Normalized(), length});
    }
    return middles;
  }));
  shape.keep_edge_middles(middles);
  return *middles;
}

namespace {

// The face's parameter bounds (its p-curves' boxes), widened by a millionth
// of their span; false where they are not finite.
bool widened_uv_bounds(const TopoDS_Face& face, double& u0, double& u1, double& v0, double& v1) {
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  if (!std::isfinite(u0) || !std::isfinite(u1) || !std::isfinite(v0) || !std::isfinite(v1) || u1 < u0 ||
      v1 < v0) {
    return false;
  }
  const double du = (u1 - u0) * 1e-6 + Precision::PConfusion();
  const double dv = (v1 - v0) * 1e-6 + Precision::PConfusion();
  u0 -= du;
  u1 += du;
  v0 -= dv;
  v1 += dv;
  return true;
}

// The face's largest tolerance: its own, its edges' and its vertices'.
double largest_tolerance(const TopoDS_Face& face) {
  double tolerance = BRep_Tool::Tolerance(face);
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
  }
  for (TopExp_Explorer it(face, TopAbs_VERTEX); it.More(); it.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
  }
  return tolerance;
}

bool add_extrusion_hull(const Handle(Geom_SurfaceOfLinearExtrusion)& extrusion, double u0, double u1, double v0,
                        double v1, Bnd_Box& box);

// A box that holds a face of a surface of linear extrusion (mitcad#311),
// where OCCT's box is sampled: the face's parameters along the curve and
// the direction are those of its boundary, so the face lies in the hull of
// the curve's stretch (its ends for a line, the poles of its segment for a
// B-spline or Bezier curve) moved to both ends of the face's stretch along
// the direction. False for other faces and other curves. The parameters
// are widened by a millionth of their span and the box by the face's
// largest tolerance.
bool extrusion_box(const TopoDS_Face& face, Bnd_Box& box) {
  Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
  if (const auto trimmed = Handle(Geom_RectangularTrimmedSurface)::DownCast(surface)) {
    surface = trimmed->BasisSurface();
  }
  const auto extrusion = Handle(Geom_SurfaceOfLinearExtrusion)::DownCast(surface);
  if (extrusion.IsNull()) {
    return false;
  }
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  if (!widened_uv_bounds(face, u0, u1, v0, v1) || !add_extrusion_hull(extrusion, u0, u1, v0, v1, box)) {
    return false;
  }
  box.Enlarge(largest_tolerance(face));
  return !box.IsVoid();
}

// A box that holds a face of an offset surface (mitcad#5402), where OCCT's
// box is sampled: the offset keeps its basis's parameters and lies at its
// distance from the basis, so the face lies in the box of the basis over the
// face's parameters grown by that distance. Bases whose box over parameters
// holds them: B-spline and Bezier surfaces (the poles of the face's
// stretch), planes, cylinders, cones, spheres and tori, and linear
// extrusions of the curves `extrusion_box` takes. False for other faces and
// bases, and for a periodic B-spline's or Bezier's stretch past its
// parameters (OCCT samples that). The parameters are widened by a millionth
// of their span and the box by the face's largest tolerance.
bool offset_box(const TopoDS_Face& face, Bnd_Box& box) {
  const auto offset_of = [](Handle(Geom_Surface) surface) {
    if (const auto trimmed = Handle(Geom_RectangularTrimmedSurface)::DownCast(surface)) {
      surface = trimmed->BasisSurface();
    }
    return Handle(Geom_OffsetSurface)::DownCast(surface);
  };
  // The surface where the face's location puts it, copied only for an
  // offset.
  TopLoc_Location location;
  if (offset_of(BRep_Tool::Surface(face, location)).IsNull()) {
    return false;
  }
  const Handle(Geom_OffsetSurface) offset = offset_of(BRep_Tool::Surface(face));
  if (offset.IsNull()) {
    return false;
  }
  const double distance = std::abs(offset->Offset());
  Handle(Geom_Surface) basis = offset->BasisSurface();
  if (const auto trimmed = Handle(Geom_RectangularTrimmedSurface)::DownCast(basis)) {
    basis = trimmed->BasisSurface();
  }
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  if (basis.IsNull() || !std::isfinite(distance) || !widened_uv_bounds(face, u0, u1, v0, v1)) {
    return false;
  }
  Bnd_Box found;
  if (const auto extrusion = Handle(Geom_SurfaceOfLinearExtrusion)::DownCast(basis)) {
    if (!add_extrusion_hull(extrusion, u0, u1, v0, v1, found)) {
      return false;
    }
  } else {
    const GeomAdaptor_Surface adaptor(basis);
    switch (adaptor.GetType()) {
    case GeomAbs_BezierSurface:
    case GeomAbs_BSplineSurface: {
      // Within the basis's parameters (OCCT's box of a stretch past them is
      // sampled): the face's widening cut back to them.
      double a0 = 0.0, a1 = 0.0, b0 = 0.0, b1 = 0.0;
      basis->Bounds(a0, a1, b0, b1);
      const double tolerance = Precision::PConfusion();
      if (basis->IsUPeriodic() && (u0 < a0 - tolerance || u1 > a1 + tolerance)) {
        return false;
      }
      if (basis->IsVPeriodic() && (v0 < b0 - tolerance || v1 > b1 + tolerance)) {
        return false;
      }
      u0 = std::max(u0, a0);
      u1 = std::min(u1, a1);
      v0 = std::max(v0, b0);
      v1 = std::min(v1, b1);
      if (u1 < u0 || v1 < v0) {
        return false;
      }
      BndLib_AddSurface::Add(adaptor, u0, u1, v0, v1, 0.0, found);
      break;
    }
    case GeomAbs_Plane:
    case GeomAbs_Cylinder:
    case GeomAbs_Cone:
    case GeomAbs_Sphere:
    case GeomAbs_Torus:
      BndLib_AddSurface::Add(adaptor, u0, u1, v0, v1, 0.0, found);
      break;
    default:
      return false;
    }
  }
  if (found.IsVoid() || found.IsOpen()) {
    return false;
  }
  found.Enlarge(distance + largest_tolerance(face));
  box.Add(found);
  return true;
}

// The hull of `extrusion` over the parameters [u0, u1] x [v0, v1] (u along
// its curve, v along its direction) added to `box`: the curve's stretch (its
// ends for a line, the poles of its segment for a B-spline or Bezier curve)
// moved to both ends of the stretch along the direction. False for other
// curves.
bool add_extrusion_hull(const Handle(Geom_SurfaceOfLinearExtrusion)& extrusion, double u0, double u1, double v0,
                        double v1, Bnd_Box& box) {
  Handle(Geom_Curve) curve = extrusion->BasisCurve();
  while (const auto trimmed = Handle(Geom_TrimmedCurve)::DownCast(curve)) {
    curve = trimmed->BasisCurve();
  }
  std::vector<gp_Pnt> hull;
  if (const auto line = Handle(Geom_Line)::DownCast(curve)) {
    hull = {line->Value(u0), line->Value(u1)};
  } else if (const auto spline = Handle(Geom_BSplineCurve)::DownCast(curve)) {
    const auto copy = Handle(Geom_BSplineCurve)::DownCast(spline->Copy());
    const double first = copy->FirstParameter();
    const double last = copy->LastParameter();
    if (!copy->IsPeriodic()) {
      // The curve's own poles hold all of it.
      const double a = std::max(u0, first);
      const double b = std::min(u1, last);
      if (b - a > Precision::PConfusion() && (a > first || b < last)) {
        copy->Segment(a, b);
      }
    } else if (u1 - u0 < copy->Period()) {
      copy->Segment(u0, u1);
    }
    for (int i = 1; i <= copy->NbPoles(); ++i) {
      hull.push_back(copy->Pole(i));
    }
  } else if (const auto bezier = Handle(Geom_BezierCurve)::DownCast(curve)) {
    const auto copy = Handle(Geom_BezierCurve)::DownCast(bezier->Copy());
    const double a = std::max(u0, copy->FirstParameter());
    const double b = std::min(u1, copy->LastParameter());
    if (b - a > Precision::PConfusion() && (a > copy->FirstParameter() || b < copy->LastParameter())) {
      copy->Segment(a, b);
    }
    for (int i = 1; i <= copy->NbPoles(); ++i) {
      hull.push_back(copy->Pole(i));
    }
  } else {
    return false;
  }
  const gp_Vec along(extrusion->Direction());
  for (const gp_Pnt& p : hull) {
    box.Add(p.Translated(along * v0));
    box.Add(p.Translated(along * v1));
  }
  return !hull.empty();
}

} // namespace

std::vector<std::array<double, 6>> face_boxes(const Shape& shape) {
  if (const std::shared_ptr<const Shape::FaceBoxes> kept = shape.kept_face_boxes()) {
    return *kept;
  }
  auto boxes = std::make_shared<const Shape::FaceBoxes>(detail::run("face boxes", [&] {
    std::vector<TopoDS_Face> each;
    for (int i = 0; i < shape.face_count(); ++i) {
      each.push_back(shape.face(i));
    }
    constexpr double kUnbounded = 1e100;
    Shape::FaceBoxes found(each.size(), {-kUnbounded, -kUnbounded, -kUnbounded, kUnbounded, kUnbounded,
                                         kUnbounded});
    OSD_Parallel::For(
        0, static_cast<int>(each.size()),
        [&](int i) {
          const auto k = static_cast<std::size_t>(i);
          try {
            Bnd_Box box;
            if (extrusion_box(each[k], box) || offset_box(each[k], box)) {
              // (Its own box, above.)
            } else if (!box_holds_face(each[k])) {
              return;
            } else {
              BRepBndLib::Add(each[k], box, false);
            }
            if (box.IsVoid() || box.IsOpen()) {
              return;
            }
            box.Enlarge(Precision::Confusion());
            double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
            box.Get(x0, y0, z0, x1, y1, z1);
            found[k] = {x0, y0, z0, x1, y1, z1};
          } catch (...) {
            // (An unbounded box: the face is measured as before.)
          }
        },
        each.size() < 8);
    return found;
  }));
  shape.keep_face_boxes(boxes);
  return *boxes;
}

namespace {

// Whether the import's trace is on (MITCAD_IMPORT_TRACE set).
bool import_traced() {
  static const bool on = [] {
#ifdef _MSC_VER
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_IMPORT_TRACE") != 0 || value == nullptr) {
      return false;
    }
    std::free(value);
    return true;
#else
    return std::getenv("MITCAD_IMPORT_TRACE") != nullptr;
#endif
  }();
  return on;
}

// Those of `points` that lie inside the face by its edges' curves too
// (OCCT's exact classifier), not by the polygons of them alone, which can be
// off (mitcad#6282: a point placed 0.25 mm past the end of a bore's cylinder
// lay 0.0104 mm from the elbow it runs on into, and the import refused a join
// for it). All of them where none does: the two classifiers then tell
// nothing of the outline.
std::vector<gp_Pnt2d> inside_the_curves(const TopoDS_Face& face, const std::vector<gp_Pnt2d>& points) {
  std::vector<gp_Pnt2d> inside;
  try {
    BRepClass_FaceExplorer explorer(face);
    for (const gp_Pnt2d& uv : points) {
      BRepClass_FClassifier classifier;
      classifier.Perform(explorer, uv, Precision::PConfusion());
      if (classifier.State() != TopAbs_OUT) {
        inside.push_back(uv);
      }
    }
  } catch (const Standard_Failure&) {
    return points;
  }
  if (import_traced() && inside.size() < points.size()) {
    std::fprintf(stderr, "geometry: %zu of %zu points of a face lie outside it by its edges' curves: %s\n",
                 points.size() - inside.size(), points.size(), inside.empty() ? "all kept" : "left out");
  }
  return inside.empty() ? points : inside;
}

// Up to `count` points inside a face, spread over it: the middles of the
// cells of a coarse grid over its parameters that lie inside it, of a fine
// one for narrow faces.
std::vector<gp_Pnt> inside_points(const TopoDS_Face& face, int count) {
  double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  BRepTopAdaptor_FClass2d classifier(face, Precision::PConfusion());
  std::vector<gp_Pnt2d> inside;
  for (const int cells : {6, 24}) {
    for (int a = 0; a < cells; ++a) {
      for (int b = 0; b < cells; ++b) {
        const gp_Pnt2d uv(u0 + (u1 - u0) * (a + 0.5) / cells, v0 + (v1 - v0) * (b + 0.5) / cells);
        if (classifier.Perform(uv) == TopAbs_IN) {
          inside.push_back(uv);
        }
      }
    }
    if (!inside.empty()) {
      break;
    }
  }
  std::vector<gp_Pnt2d> chosen;
  const std::size_t wanted = std::min(inside.size(), static_cast<std::size_t>(std::max(count, 0)));
  for (std::size_t k = 0; k < wanted; ++k) {
    chosen.push_back(inside[k * inside.size() / wanted]);
  }
  std::vector<gp_Pnt> points;
  const BRepAdaptor_Surface surface(face);
  for (const gp_Pnt2d& uv : inside_the_curves(face, chosen)) {
    points.push_back(surface.Value(uv.X(), uv.Y()));
  }
  return points;
}

// What tells a face from another for new_faces: its kind of surface, area
// and centre.
struct FaceKey {
  GeomAbs_SurfaceType surface = GeomAbs_OtherSurface;
  double area = 0.0;
  gp_Pnt center;
};

FaceKey face_key(const TopoDS_Face& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return {BRepAdaptor_Surface(face, false).GetType(), props.Mass(), props.CentreOfMass()};
}

// The same face rebuilt from the same data: the measures agree to within
// what integrating them again may change.
bool same_face(const FaceKey& a, const FaceKey& b) {
  constexpr double kArea = 1e-7;
  constexpr double kCenter = 1e-6;
  return a.surface == b.surface && std::abs(a.area - b.area) <= kArea * std::max(std::abs(a.area), 1.0) &&
         a.center.Distance(b.center) <= kCenter;
}

} // namespace

std::vector<FacePoints> face_points(const Shape& shape, int count) {
  return detail::run("faces", [&] {
    std::vector<FacePoints> result;
    for (int i = 0; i < shape.face_count(); ++i) {
      if (shape.face_names(i).empty()) {
        continue;
      }
      result.push_back({shape.face_names(i).front(), inside_points(shape.face(i), count)});
    }
    return result;
  });
}

namespace {

// A face of the shapes before a change, with a box that holds it (an
// unbounded one where none is known).
struct KeptFace {
  TopoDS_Face face;
  std::array<double, 6> box;
};

constexpr double kUnboundedBox = 1e100;

// Each face's key, worked out on all cores: integrating a face's area is
// costly (mitcad#139), and a body of thousands of faces asks for thousands.
std::vector<FaceKey> face_keys(const std::vector<TopoDS_Face>& faces) {
  std::vector<FaceKey> keys(faces.size());
  OSD_Parallel::For(
      0, static_cast<int>(faces.size()),
      [&](int i) { keys[static_cast<std::size_t>(i)] = face_key(faces[static_cast<std::size_t>(i)]); },
      faces.size() < 8);
  return keys;
}

// Which of `others` (none of them the same face as one of `kept`) none of
// `kept` stands for: no face of `kept` lies on the same kind of surface with
// the same area and centre; with each one's key (`other_keys`). The centre
// of a face lies within its convex hull, so within any box that holds it,
// and only the faces of `kept` whose boxes hold a centre of one of
// `others` (within the centres' slack) are measured (mitcad#658: comparing
// a change of a few faces against the bodies before it measured every face
// of a body of 6 700 faces, 5 s each time).
std::vector<bool> stood_for(const std::vector<KeptFace>& kept, const std::vector<TopoDS_Face>& others,
                            std::vector<FaceKey>& other_keys) {
  other_keys = face_keys(others);
  // The kept faces that may be one of them: those whose boxes hold a
  // centre, enlarged by twice same_face's slack of the centres.
  constexpr double kSlack = 2e-6;
  // (A face without a box of its own is measured whatever the centres.)
  std::vector<bool> wanted(kept.size(), false);
  std::vector<std::size_t> order;
  for (std::size_t i = 0; i < kept.size(); ++i) {
    const std::array<double, 6>& box = kept[i].box;
    if (box[0] <= -kUnboundedBox || box[3] >= kUnboundedBox) {
      wanted[i] = true;
    } else {
      order.push_back(i);
    }
  }
  std::sort(order.begin(), order.end(),
            [&](std::size_t a, std::size_t b) { return kept[a].box[0] < kept[b].box[0]; });
  std::vector<double> lows(order.size());
  double widest = 0.0;
  for (std::size_t i = 0; i < order.size(); ++i) {
    const std::array<double, 6>& box = kept[order[i]].box;
    lows[i] = box[0];
    widest = std::max(widest, box[3] - box[0]);
  }
  for (const FaceKey& key : other_keys) {
    const gp_Pnt& c = key.center;
    // (A box that holds the centre starts no farther left than the widest
    // box's width.)
    auto from = std::lower_bound(lows.begin(), lows.end(), c.X() - widest - kSlack);
    auto to = std::upper_bound(lows.begin(), lows.end(), c.X() + kSlack);
    for (auto it = from; it != to; ++it) {
      const std::size_t k = order[static_cast<std::size_t>(it - lows.begin())];
      const std::array<double, 6>& box = kept[k].box;
      if (c.X() <= box[3] + kSlack && c.Y() >= box[1] - kSlack && c.Y() <= box[4] + kSlack &&
          c.Z() >= box[2] - kSlack && c.Z() <= box[5] + kSlack) {
        wanted[k] = true;
      }
    }
  }
  std::vector<TopoDS_Face> measured;
  for (std::size_t k = 0; k < kept.size(); ++k) {
    if (wanted[k]) {
      measured.push_back(kept[k].face);
    }
  }
  std::vector<FaceKey> keys = face_keys(measured);
  std::sort(keys.begin(), keys.end(), [](const FaceKey& a, const FaceKey& b) { return a.area < b.area; });
  std::vector<bool> found(others.size(), false);
  for (std::size_t i = 0; i < others.size(); ++i) {
    const FaceKey& key = other_keys[i];
    // Those of about the same area, by the sorted areas.
    const double slack = 1e-7 * std::max(std::abs(key.area), 1.0);
    auto it = std::lower_bound(keys.begin(), keys.end(), key.area - slack,
                               [](const FaceKey& k, double area) { return k.area < area; });
    for (; it != keys.end() && it->area <= key.area + slack && !found[i]; ++it) {
      found[i] = same_face(*it, key);
    }
  }
  return found;
}

// new_faces over the faces of the shapes before (`kept`, each once, and
// `in` the same as a map).
std::vector<NewFace> new_faces_among(const std::vector<KeptFace>& kept,
                                     const NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& in,
                                     const TopoDS_Shape& after, int count) {
  std::vector<TopoDS_Face> others;
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> seen;
  for (TopExp_Explorer it(after, TopAbs_FACE); it.More(); it.Next()) {
    if (!in.Contains(it.Current()) && seen.Add(it.Current())) {
      others.push_back(TopoDS::Face(it.Current()));
    }
  }
  if (others.empty()) {
    return {};
  }
  std::vector<FaceKey> other_keys;
  const std::vector<bool> found = stood_for(kept, others, other_keys);
  std::vector<NewFace> result;
  for (std::size_t i = 0; i < others.size(); ++i) {
    if (!found[i]) {
      result.push_back({other_keys[i].area, inside_points(others[i], count)});
    }
  }
  return result;
}

// The faces of the shapes, each once, with unbounded boxes, and as a map.
std::vector<KeptFace> kept_faces(const std::vector<TopoDS_Shape>& shapes,
                                 NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& in) {
  std::vector<KeptFace> kept;
  for (const TopoDS_Shape& shape : shapes) {
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
      if (in.Add(it.Current())) {
        kept.push_back({TopoDS::Face(it.Current()),
                        {-kUnboundedBox, -kUnboundedBox, -kUnboundedBox, kUnboundedBox, kUnboundedBox, kUnboundedBox}});
      }
    }
  }
  return kept;
}

// Each Shape's face boxes (face_boxes, kept with each shape).
std::vector<std::vector<std::array<double, 6>>> boxes_of(const std::vector<const Shape*>& shapes) {
  std::vector<std::vector<std::array<double, 6>>> boxes;
  for (const Shape* shape : shapes) {
    boxes.push_back(face_boxes(*shape));
  }
  return boxes;
}

// The faces of the Shapes, each once, with their boxes (boxes_of), and as a
// map.
std::vector<KeptFace> kept_faces(const std::vector<const Shape*>& shapes,
                                 const std::vector<std::vector<std::array<double, 6>>>& boxes,
                                 NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& in) {
  std::vector<KeptFace> kept;
  for (std::size_t s = 0; s < shapes.size(); ++s) {
    for (int i = 0; i < shapes[s]->face_count(); ++i) {
      const TopoDS_Face& face = shapes[s]->face(i);
      if (in.Add(face)) {
        kept.push_back({face, boxes[s][static_cast<std::size_t>(i)]});
      }
    }
  }
  return kept;
}

} // namespace

std::vector<NewFace> new_faces(const std::vector<TopoDS_Shape>& before, const TopoDS_Shape& after,
                               int count) {
  return detail::run("new faces", [&] {
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> in;
    const std::vector<KeptFace> kept = kept_faces(before, in);
    return new_faces_among(kept, in, after, count);
  });
}

std::vector<NewFace> new_faces(const std::vector<const Shape*>& before, const Shape& after, int count) {
  const std::vector<std::vector<std::array<double, 6>>> boxes = boxes_of(before);
  return detail::run("new faces", [&] {
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> in;
    const std::vector<KeptFace> kept = kept_faces(before, boxes, in);
    return new_faces_among(kept, in, after.occt(), count);
  });
}

namespace {

// The faces of `of` (each as it is used, with its orientation) that are
// not faces of `in`, as new_faces tells them: not the same face, nor one on
// the same kind of surface with the same area and centre.
std::vector<TopoDS_Face> faces_not_in(const std::vector<TopoDS_Shape>& of, const std::vector<KeptFace>& kept,
                                      const NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& in) {
  std::vector<TopoDS_Face> others;
  for (const TopoDS_Shape& shape : of) {
    for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
      if (!in.Contains(it.Current())) {
        others.push_back(TopoDS::Face(it.Current()));
      }
    }
  }
  if (others.empty()) {
    return others;
  }
  std::vector<FaceKey> other_keys;
  const std::vector<bool> found = stood_for(kept, others, other_keys);
  std::vector<TopoDS_Face> result;
  for (std::size_t i = 0; i < others.size(); ++i) {
    if (!found[i]) {
      result.push_back(others[i]);
    }
  }
  return result;
}

// A third of each edge's length times its tolerance beyond 1e-7 mm times
// its distance from `at`: the volume a strip as wide as the tolerance along
// the edge may add to a face's integral about `at`.
double edge_slack(const std::vector<TopoDS_Face>& faces, const gp_Pnt& at) {
  constexpr double kTight = 1e-7;
  double slack = 0.0;
  for (const TopoDS_Face& face : faces) {
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      const double loose = BRep_Tool::Tolerance(edge) - kTight;
      if (loose <= 0.0 || BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      const double length = GCPnts_AbscissaPoint::Length(curve);
      const gp_Pnt middle = curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
      slack += length * loose * middle.Distance(at) / 3.0;
    }
  }
  return slack;
}

} // namespace

namespace {

// changed_volume of the faces of `before` and `after` (`kept_*`, each once,
// and `in_*` the same as maps).
ChangedVolume changed_volume_of(const std::vector<TopoDS_Shape>& before, const std::vector<TopoDS_Shape>& after,
                                const std::vector<KeptFace>& kept_before,
                                const NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& in_before,
                                const std::vector<KeptFace>& kept_after,
                                const NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& in_after) {
  Bnd_Box box;
  for (const TopoDS_Shape& shape : after) {
    BRepBndLib::Add(shape, box);
  }
  for (const TopoDS_Shape& shape : before) {
    BRepBndLib::Add(shape, box);
  }
  const gp_Pnt at = box.IsVoid() ? gp::Origin() : gp_Pnt((box.CornerMin().XYZ() + box.CornerMax().XYZ()) / 2.0);
  const std::vector<TopoDS_Face> added = faces_not_in(after, kept_before, in_before);
  const std::vector<TopoDS_Face> removed = faces_not_in(before, kept_after, in_after);
  ChangedVolume result;
  result.volume = analysis::faces_volume(added, at).Mass() - analysis::faces_volume(removed, at).Mass();
  result.slack = edge_slack(added, at) + edge_slack(removed, at);
  // (The widest edge of the added faces, mitcad#4837.)
  for (const TopoDS_Face& face : added) {
    for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (!BRep_Tool::Degenerated(edge)) {
        result.widest = std::max(result.widest, BRep_Tool::Tolerance(edge));
      }
    }
  }
  return result;
}

} // namespace

ChangedVolume changed_volume(const std::vector<TopoDS_Shape>& before, const std::vector<TopoDS_Shape>& after) {
  return detail::run("changed volume", [&] {
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> in_before;
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> in_after;
    const std::vector<KeptFace> kept_before = kept_faces(before, in_before);
    const std::vector<KeptFace> kept_after = kept_faces(after, in_after);
    return changed_volume_of(before, after, kept_before, in_before, kept_after, in_after);
  });
}

ChangedVolume changed_volume(const std::vector<const Shape*>& before, const std::vector<const Shape*>& after) {
  const std::vector<std::vector<std::array<double, 6>>> boxes_before = boxes_of(before);
  const std::vector<std::vector<std::array<double, 6>>> boxes_after = boxes_of(after);
  return detail::run("changed volume", [&] {
    std::vector<TopoDS_Shape> occt_before;
    for (const Shape* shape : before) {
      occt_before.push_back(shape->occt());
    }
    std::vector<TopoDS_Shape> occt_after;
    for (const Shape* shape : after) {
      occt_after.push_back(shape->occt());
    }
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> in_before;
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> in_after;
    const std::vector<KeptFace> kept_before = kept_faces(before, boxes_before, in_before);
    const std::vector<KeptFace> kept_after = kept_faces(after, boxes_after, in_after);
    return changed_volume_of(occt_before, occt_after, kept_before, in_before, kept_after, in_after);
  });
}

} // namespace mitcad::geometry
