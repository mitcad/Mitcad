// SPDX-License-Identifier: MIT
#include "edge_corner_split.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <memory>

#include <BRepAdaptor_Curve.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepLib.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_Shape.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_Curve.hxx>
#include <ShapeBuild_ReShape.hxx>
#include <ShapeUpgrade_ShapeDivideContinuity.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "history.hpp"
#include "mitcad/geometry/cancel.hpp"

namespace mitcad::geometry::detail {
namespace {

// A corner nearer than this to an end of its edge splits nothing (mm): the
// edge turns at its vertex there, as the kernel's contours do.
constexpr double kEndGap = 1.0e-3;

// An edge's name without its "#k": what names the two faces it lies
// between (a face's own "#k" inside the braces stays).
std::string without_number(const std::string& name) {
  const std::size_t hash = name.rfind('#');
  if (hash == std::string::npos || name.find('}', hash) != std::string::npos) {
    return name;
  }
  return name.substr(0, hash);
}

// The point in the middle of an edge's range.
gp_Pnt middle_of(const TopoDS_Edge& edge) {
  const BRepAdaptor_Curve curve(edge);
  return curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
}

// Whether edge `piece` lies along `whole`: its middle and its ends on
// whole's curve within their tolerances; `at` then the parameter (of
// whole's curve) of its middle.
bool lies_along(const TopoDS_Edge& piece, const TopoDS_Edge& whole, const BRepAdaptor_Curve& curve, double& at) {
  if (BRep_Tool::Degenerated(piece)) {
    return false;
  }
  const double tolerance =
      std::max(BRep_Tool::Tolerance(piece), BRep_Tool::Tolerance(whole)) + Precision::Confusion();
  const ShapeAnalysis_Curve analysis;
  gp_Pnt nearest;
  double parameter = 0.0;
  for (const TopoDS_Vertex& end : {TopExp::FirstVertex(piece), TopExp::LastVertex(piece)}) {
    if (end.IsNull()) {
      return false;
    }
    const double reach = std::max(tolerance, BRep_Tool::Tolerance(end));
    if (analysis.Project(curve, BRep_Tool::Pnt(end), Precision::Confusion(), nearest, parameter, false) > reach) {
      return false;
    }
  }
  if (analysis.Project(curve, middle_of(piece), Precision::Confusion(), nearest, parameter, false) > tolerance) {
    return false;
  }
  at = parameter;
  return true;
}

} // namespace

std::vector<double> edge_corner_parameters(const TopoDS_Edge& edge) {
  std::vector<double> corners;
  if (edge.IsNull() || BRep_Tool::Degenerated(edge)) {
    return corners;
  }
  TopLoc_Location location;
  double first = 0.0;
  double last = 0.0;
  occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, location, first, last);
  for (occ::handle<Geom_TrimmedCurve> trimmed = occ::down_cast<Geom_TrimmedCurve>(curve); !trimmed.IsNull();
       trimmed = occ::down_cast<Geom_TrimmedCurve>(curve)) {
    curve = trimmed->BasisCurve();
  }
  const occ::handle<Geom_BSplineCurve> spline = occ::down_cast<Geom_BSplineCurve>(curve);
  if (spline.IsNull() || spline->Continuity() != GeomAbs_C0 || !(first < last)) {
    return corners;
  }
  const gp_Pnt start = spline->Value(first);
  const gp_Pnt end = spline->Value(last);
  const int degree = spline->Degree();
  for (int k = spline->FirstUKnotIndex() + 1; k < spline->LastUKnotIndex(); ++k) {
    const double u = spline->Knot(k);
    if (spline->Multiplicity(k) < degree || !(u > first && u < last)) {
      continue;
    }
    gp_Pnt point;
    gp_Vec before;
    gp_Vec after;
    spline->LocalD1(u, k - 1, k, point, before);
    spline->LocalD1(u, k, k + 1, point, after);
    if (point.Distance(start) <= kEndGap || point.Distance(end) <= kEndGap ||
        before.Magnitude() <= gp::Resolution() || after.Magnitude() <= gp::Resolution()) {
      continue;
    }
    if (before.Angle(after) > kEdgeCornerAngle) {
      corners.push_back(u);
    }
  }
  return corners;
}

std::optional<CornerSplit> split_at_edge_corners(const Shape& input, const std::vector<int>& owner,
                                                 std::size_t sets, std::string* why) {
  const auto refused = [why](const std::string& reason) {
    if (why != nullptr) {
      *why = reason;
    }
    return std::optional<CornerSplit>();
  };
  const int edges = input.edge_count();
  if (static_cast<int>(owner.size()) != edges) {
    return refused("the selection does not fit the body");
  }
  std::vector<char> cornered(static_cast<std::size_t>(edges), 0);
  bool any = false;
  try {
    OCC_CATCH_SIGNALS
    for (int e = 0; e < edges; ++e) {
      if (owner[static_cast<std::size_t>(e)] >= 0 && !edge_corner_parameters(input.edge(e)).empty()) {
        cornered[static_cast<std::size_t>(e)] = 1;
        any = true;
      }
    }
  } catch (const Standard_Failure&) {
    return refused("the corners of the selected edges cannot be worked out");
  }
  if (!any) {
    return refused("no selected edge has a corner inside it");
  }

  try {
    OCC_CATCH_SIGNALS
    // On a copy: shape healing gives the edges of the faces it splits
    // p-curves and changes their ranges in place.
    const InputCopy copy(input.occt());
    own_pcurves(copy.shape());
    ShapeUpgrade_ShapeDivideContinuity divide(copy.shape());
    divide.SetSurfaceCriterion(GeomAbs_C1);
    divide.SetBoundaryCriterion(GeomAbs_C1);
    divide.SetPCurveCriterion(GeomAbs_C1);
    throw_if_cancelled();
    if (!divide.Perform()) {
      return refused("the kernel's split changed nothing");
    }
    const TopoDS_Shape split = divide.Result();
    if (split.IsNull()) {
      return refused("the kernel's split made nothing");
    }
    // (As Shell's split at creases: curves on faces left on ranges other
    // than their 3D curve's, mitcad#2462.)
    for (TopExp_Explorer it(split, TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      if (!BRep_Tool::SameRange(edge)) {
        BRepLib::SameRange(edge, Precision::PConfusion());
      }
    }
    // (Faults the input has already are not the split's.)
    if (!BRepCheck_Analyzer(split).IsValid() && BRepCheck_Analyzer(input.occt()).IsValid()) {
      return refused("the split body is not valid");
    }
    const occ::handle<ShapeBuild_ReShape> context = divide.GetContext();
    const auto image = [&](const TopoDS_Shape& part) { return context->Apply(copy.of(part)); };

    // Each face's pieces keep its names.
    std::vector<Shape::NamedFace> faces;
    int named = 0;
    for (int f = 0; f < input.face_count(); ++f) {
      named += input.face_names(f).empty() ? 0 : 1;
      for (TopExp_Explorer it(image(input.face(f)), TopAbs_FACE); it.More(); it.Next()) {
        faces.push_back({it.Current(), input.face_names(f)});
      }
    }
    CornerSplit result;
    result.body = std::make_shared<Shape>(split, faces);
    const Shape& body = *result.body;
    if (named == input.face_count()) {
      for (int f = 0; f < body.face_count(); ++f) {
        if (body.face_names(f).empty()) {
          return refused("a face of the split body cannot be told");
        }
      }
    }

    // The input's edges and vertices the split left whole, at their images.
    std::vector<int> whole(static_cast<std::size_t>(body.edge_count()), -1);
    std::vector<char> kept(static_cast<std::size_t>(edges), 0);
    for (int e = 0; e < edges; ++e) {
      const TopoDS_Shape img = image(input.edge(e));
      const int i = img.IsNull() || img.ShapeType() != TopAbs_EDGE ? -1 : body.edge_index(img);
      if (i >= 0 && cornered[static_cast<std::size_t>(e)] == 0) {
        whole[static_cast<std::size_t>(i)] = e;
        kept[static_cast<std::size_t>(e)] = 1;
      }
    }
    // The pieces of the selected edges split, found along them.
    std::vector<int> set_of(static_cast<std::size_t>(body.edge_count()), -1);
    for (int i = 0; i < body.edge_count(); ++i) {
      const int e = whole[static_cast<std::size_t>(i)];
      if (e >= 0) {
        set_of[static_cast<std::size_t>(i)] = owner[static_cast<std::size_t>(e)];
      }
    }
    for (int e = 0; e < edges; ++e) {
      const int s = owner[static_cast<std::size_t>(e)];
      if (s < 0 || kept[static_cast<std::size_t>(e)] != 0) {
        continue;
      }
      throw_if_cancelled();
      const TopoDS_Edge& edge = input.edge(e);
      const BRepAdaptor_Curve curve(edge);
      const std::string faces_of = without_number(input.edge_name(e));
      std::vector<std::pair<double, int>> along;
      for (int i = 0; i < body.edge_count(); ++i) {
        double at = 0.0;
        if (whole[static_cast<std::size_t>(i)] < 0 && set_of[static_cast<std::size_t>(i)] < 0 &&
            without_number(body.edge_name(i)) == faces_of && lies_along(body.edge(i), edge, curve, at)) {
          along.emplace_back(at, i);
        }
      }
      if (along.empty() || (cornered[static_cast<std::size_t>(e)] != 0 && along.size() < 2)) {
        return refused("a selected edge with a corner is not split on the split body");
      }
      std::sort(along.begin(), along.end());
      for (std::size_t k = 0; k < along.size(); ++k) {
        const int i = along[k].second;
        set_of[static_cast<std::size_t>(i)] = s;
        if (along.size() > 1) {
          result.pieces[i] = {e, static_cast<int>(k)};
        } else {
          whole[static_cast<std::size_t>(i)] = e;
        }
      }
    }
    if (result.pieces.empty()) {
      return refused("the split body has none of the pieces");
    }

    // Each edge of a set by its name: a name that finds it and edges of the
    // same set only (several where the name has no "#k"), once.
    result.edges.assign(sets, {});
    for (int i = 0; i < body.edge_count(); ++i) {
      const int s = set_of[static_cast<std::size_t>(i)];
      if (s < 0) {
        continue;
      }
      if (s >= static_cast<int>(sets)) {
        return refused("an edge's set is not among the sets");
      }
      const std::string& name = body.edge_name(i);
      if (name.empty()) {
        return refused("an edge to dress has no name on the split body");
      }
      const std::vector<int> found = body.find_edges(name);
      if (std::find(found.begin(), found.end(), i) == found.end() ||
          std::any_of(found.begin(), found.end(), [&](int j) { return set_of[static_cast<std::size_t>(j)] != s; })) {
        return refused("an edge to dress is not found alone by its name on the split body");
      }
      std::vector<std::string>& listed = result.edges[static_cast<std::size_t>(s)];
      if (std::find(listed.begin(), listed.end(), name) == listed.end()) {
        listed.push_back(name);
      }
    }
    for (const std::vector<std::string>& listed : result.edges) {
      if (listed.empty()) {
        return refused("a set has no edge on the split body");
      }
    }

    // The names back: a piece's to its edge's with its place, an edge or a
    // vertex left whole to its own where the split renamed it (a seam among
    // the new edges between the pieces of its face).
    for (const auto& [i, piece] : result.pieces) {
      const std::string& own = body.edge_name(i);
      const std::string& theirs = input.edge_name(piece.first);
      if (!own.empty() && !theirs.empty()) {
        result.names.renames[own] = {theirs, piece.second};
      }
    }
    for (int i = 0; i < body.edge_count(); ++i) {
      const int e = whole[static_cast<std::size_t>(i)];
      if (e >= 0 && !body.edge_name(i).empty() && !input.edge_name(e).empty() &&
          body.edge_name(i) != input.edge_name(e)) {
        result.names.renames[body.edge_name(i)] = {input.edge_name(e), -1};
      }
    }
    for (int v = 0; v < input.vertex_count(); ++v) {
      const TopoDS_Shape img = image(input.vertex(v));
      const int i = img.IsNull() || img.ShapeType() != TopAbs_VERTEX ? -1 : body.vertex_index(img);
      if (i >= 0 && !body.vertex_name(i).empty() && !input.vertex_name(v).empty() &&
          body.vertex_name(i) != input.vertex_name(v)) {
        result.names.renames[body.vertex_name(i)] = {input.vertex_name(v), -1};
      }
    }
    return result;
  } catch (const Cancelled&) {
    throw;
  } catch (const Standard_Failure& failure) {
    return refused(std::string("the split raised: ") + failure.what());
  }
}

} // namespace mitcad::geometry::detail
