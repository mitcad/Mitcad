// SPDX-License-Identifier: MIT
#include "mitcad/geometry/insertion_prism.hpp"

#include <algorithm>
#include <cmath>
#include <stdexcept>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAlgoAPI_Splitter.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <HLRAlgo_Projector.hxx>
#include <HLRBRep_Algo.hxx>
#include <HLRBRep_HLRToShape.hxx>
#include <IntCurveSurface_TransitionOnCurve.hxx>
#include <IntCurvesFace_ShapeIntersector.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopLoc_Location.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>

#include "emboss_projection.hpp"
#include "history.hpp"
#include "hlr_short_parts.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/naming.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kTolerance = 1.0e-6;
constexpr const char* kSilhouetteFailure = "the part's silhouette could not be closed along the insertion direction";
constexpr const char* kAxisSectionFailure = "the part could not be sectioned at the insertion axis plane";
constexpr const char* kPrismFailure = "the part's silhouette could not be swept to the exit plane";

bool finite(const gp_XYZ& point) {
  return std::isfinite(point.X()) && std::isfinite(point.Y()) && std::isfinite(point.Z());
}

Bnd_Box bounds_of(const TopoDS_Shape& shape) {
  Bnd_Box bounds;
  BRepBndLib::AddOptimal(shape, bounds, false, false);
  if (bounds.IsVoid() || bounds.IsOpen()) {
    throw std::runtime_error(kSilhouetteFailure);
  }
  return bounds;
}

// OCCT's exact hidden-line algorithm gives the apparent boundaries of the
// whole shape, including sharp and tangential edges. Smooth edges are also
// usable partitions, for example where a trimmed surface ends at the outline.
NCollection_List<TopoDS_Shape> projection_edges(const TopoDS_Shape& part) {
  const occ::handle<HLRBRep_Algo> exact = new HLRBRep_Algo();
  exact->Add(part);
  exact->Projector(HLRAlgo_Projector(gp::XOY()));
  throw_if_cancelled();
  exact->Update();
  throw_if_cancelled();
  exact->Hide();
  // (A round edge's seen part of no length would be a whole circle among the
  // silhouette's edges, mitcad#6790.)
  detail::join_short_parts(*exact);
  throw_if_cancelled();
  HLRBRep_HLRToShape lines(exact);
  NCollection_List<TopoDS_Shape> edges;
  for (const TopoDS_Shape& group : {lines.VCompound(), lines.OutLineVCompound(),
                                  lines.Rg1LineVCompound(), lines.RgNLineVCompound()}) {
    if (group.IsNull()) {
      continue;
    }
    for (TopExp_Explorer edge(group, TopAbs_EDGE); edge.More(); edge.Next()) {
      const TopoDS_Edge& projected = TopoDS::Edge(edge.Current());
      if (BRep_Tool::Degenerated(projected)) {
        continue;
      }
      // HLR gives a p-curve on the projection plane. Build its exact
      // planar 3D curve before handing the edge to a Boolean operation.
      if (!BRepLib::BuildCurve3d(projected)) {
        throw std::runtime_error(kSilhouetteFailure);
      }
      edges.Append(projected);
    }
  }
  return edges;
}

template <class Boolean>
TopoDS_Shape operate(const NCollection_List<TopoDS_Shape>& arguments, const NCollection_List<TopoDS_Shape>& tools,
                     const char* failure, bool simplify = false) {
  Boolean operation;
  operation.SetArguments(arguments);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  detail::build(operation);
  if (!operation.IsDone() || operation.HasErrors() || operation.Shape().IsNull()) {
    throw std::runtime_error(failure);
  }
  if (simplify) {
    operation.SimplifyResult();
  }
  return operation.Shape();
}

NCollection_List<TopoDS_Shape> one(const TopoDS_Shape& shape) {
  NCollection_List<TopoDS_Shape> shapes;
  shapes.Append(shape);
  return shapes;
}

// The plane's connected cells are separated by the part's visible edges.
// In each cell, a line along the insertion direction either passes through
// material or misses the part. Use the actual surface intersections, not a
// mesh or a polygonal simplification of the edges.
std::vector<TopoDS_Face> silhouette(const TopoDS_Shape& part, const TopoDS_Face& domain,
                                   const Bnd_Box& bounds, double margin) {
  const auto edges = projection_edges(part);
  if (edges.IsEmpty()) {
    throw std::runtime_error(kSilhouetteFailure);
  }
  const TopoDS_Shape regions = operate<BRepAlgoAPI_Splitter>(one(domain), edges, kSilhouetteFailure);
  const gp_Pnt low = bounds.CornerMin();
  const gp_Pnt high = bounds.CornerMax();
  IntCurvesFace_ShapeIntersector rays;
  rays.Load(part, kTolerance);
  std::vector<TopoDS_Face> filled;
  for (TopExp_Explorer cell(regions, TopAbs_FACE); cell.More(); cell.Next()) {
    throw_if_cancelled();
    const TopoDS_Face face = TopoDS::Face(cell.Current());
    gp_Pnt probe;
    gp_Vec normal;
    if (!detail::inner_point(face, probe, normal)) {
      throw std::runtime_error(kSilhouetteFailure);
    }
    rays.Perform(gp_Lin(probe, gp::DZ()), low.Z() - margin, high.Z() + margin);
    if (!rays.IsDone()) {
      throw std::runtime_error(kSilhouetteFailure);
    }
    bool hits = false;
    for (int i = 1; i <= rays.NbPnt(); ++i) {
      if (rays.State(i) == TopAbs_IN && rays.Transition(i) != IntCurveSurface_Tangent) {
        hits = true;
        break;
      }
    }
    if (!hits) {
      continue;
    }
    // The reference rectangle is just a domain for splitting. If a
    // selected cell escapes the part's projection bounds, the contour
    // is open or the split lost an edge and no accurate cutter is possible.
    const Bnd_Box cell_bounds = bounds_of(face);
    const gp_Pnt cell_low = cell_bounds.CornerMin();
    const gp_Pnt cell_high = cell_bounds.CornerMax();
    if (cell_low.X() < low.X() - kTolerance || cell_low.Y() < low.Y() - kTolerance ||
        cell_high.X() > high.X() + kTolerance || cell_high.Y() > high.Y() + kTolerance) {
      throw std::runtime_error(kSilhouetteFailure);
    }
    filled.push_back(face);
  }
  if (filled.empty()) {
    throw std::runtime_error(kSilhouetteFailure);
  }
  return filled;
}

bool covered_at_axis(const TopoDS_Shape& part, const TopoDS_Face& domain, const std::vector<TopoDS_Face>& filled) {
  const TopoDS_Shape section = operate<BRepAlgoAPI_Common>(one(domain), one(part), kAxisSectionFailure);
  NCollection_List<TopoDS_Shape> section_faces;
  for (TopExp_Explorer face(section, TopAbs_FACE); face.More(); face.Next()) {
    section_faces.Append(face.Current());
  }
  if (section_faces.IsEmpty()) {
    return false;
  }
  NCollection_List<TopoDS_Shape> silhouette_faces;
  for (const TopoDS_Face& face : filled) {
    silhouette_faces.Append(face);
  }
  const TopoDS_Shape missing =
      operate<BRepAlgoAPI_Cut>(silhouette_faces, section_faces, kAxisSectionFailure);
  return !TopExp_Explorer(missing, TopAbs_FACE).More();
}

ShapePtr swept(const std::string& feature, const std::vector<TopoDS_Face>& filled,
               const gp_Trsf& into_part, double start, double end) {
  gp_Trsf advance;
  advance.SetTranslation(gp_Vec(0, 0, start));
  NCollection_List<TopoDS_Shape> solids;
  for (const TopoDS_Face& face : filled) {
    throw_if_cancelled();
    const TopoDS_Shape base = face.Moved(TopLoc_Location(advance));
    BRepPrimAPI_MakePrism maker(base, gp_Vec(0, 0, end - start), true);
    detail::build(maker);
    if (!maker.IsDone() || maker.Shape().IsNull()) {
      throw std::runtime_error(kPrismFailure);
    }
    solids.Append(maker.Shape());
  }
  const TopoDS_Shape first = solids.First();
  solids.RemoveFirst();
  const TopoDS_Shape tool =
      solids.IsEmpty() ? first : operate<BRepAlgoAPI_Fuse>(one(first), solids, kPrismFailure, true);
  detail::require_valid(tool, "the insertion slot");

  BRepBuilderAPI_Transform placed(tool, into_part, false);
  detail::FaceNamer names(placed.Shape());
  for (TopExp_Explorer face(tool, TopAbs_FACE); face.More(); face.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(face.Current()));
    const char* role = "slot_wall";
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - kTolerance) {
      role = std::abs(surface.Plane().Location().Z() - start) < kTolerance ? "slot_start" : "slot_exit";
    }
    names.add(placed.ModifiedShape(face.Current()), face_name(feature, role));
  }
  names.finish();
  return names.shape();
}

} // namespace

InsertionPrism insertion_prism(const std::string& feature, const Shape& part, const gp_Pnt& axis_at,
                               const gp_Vec& direction, double travel, bool from_back) {
  return detail::run("insertion prism", [&] {
    const double length = direction.Magnitude();
    if (!finite(axis_at.XYZ()) || !finite(direction.XYZ()) || !std::isfinite(length) || length <= gp::Resolution() ||
        !std::isfinite(travel) || travel <= kTolerance) {
      throw std::invalid_argument("the insertion slot needs a direction and a positive distance to its exit plane");
    }
    detail::require_surfaces(part.occt(), "insertion prism");
    TopExp_Explorer solids(part.occt(), TopAbs_SOLID);
    if (!solids.More()) {
      throw std::invalid_argument("the part must contain a solid to cut its insertion slot");
    }
    BRep_Builder builder;
    TopoDS_Compound material;
    builder.MakeCompound(material);
    for (; solids.More(); solids.Next()) {
      builder.Add(material, solids.Current());
    }

    // Put the axis plane at z = 0 and the exit plane at z = travel. The
    // exact line finder works on a copy and cannot alter the part.
    gp_Trsf to_frame;
    to_frame.SetTransformation(gp_Ax3(axis_at, gp_Dir(direction)));
    const TopoDS_Shape local = BRepBuilderAPI_Copy(material, true, false).Shape().Moved(TopLoc_Location(to_frame));
    const Bnd_Box bounds = bounds_of(local);
    const gp_Pnt low = bounds.CornerMin();
    const gp_Pnt high = bounds.CornerMax();
    const double margin = std::max(1.0, low.Distance(high) * 0.01);
    const TopoDS_Face domain =
        BRepBuilderAPI_MakeFace(gp_Pln(gp::XOY()), low.X() - margin, high.X() + margin, low.Y() - margin,
                               high.Y() + margin).Face();
    const std::vector<TopoDS_Face> filled = silhouette(local, domain, bounds, margin);
    const bool axis_covered = covered_at_axis(local, domain, filled);
    const double start = from_back ? low.Z() : 0.0;
    if (travel - start <= kTolerance) {
      throw std::invalid_argument("the exit plane is behind the start of the insertion slot");
    }
    return InsertionPrism{swept(feature, filled, to_frame.Inverted(), start, travel), axis_covered};
  });
}

} // namespace mitcad::geometry
