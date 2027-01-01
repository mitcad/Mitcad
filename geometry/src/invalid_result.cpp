// SPDX-License-Identifier: MIT
// Why a boolean's result is invalid, in words (mitcad#3157): see
// invalid_result.hpp.
#include "invalid_result.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <limits>
#include <optional>
#include <sstream>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "measured_distance.hpp"

namespace mitcad::geometry::detail {
namespace {

// The edge or vertex of `shape` with the largest tolerance, and that
// tolerance (0 and a null shape where it has none).
struct Widest {
  double tolerance = 0.0;
  TopoDS_Shape shape;
};

Widest widest(const TopoDS_Shape& shape) {
  Widest found;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    const double tolerance = BRep_Tool::Tolerance(TopoDS::Edge(it.Current()));
    if (tolerance > found.tolerance) {
      found.tolerance = tolerance;
      found.shape = it.Current();
    }
  }
  for (TopExp_Explorer it(shape, TopAbs_VERTEX); it.More(); it.Next()) {
    const double tolerance = BRep_Tool::Tolerance(TopoDS::Vertex(it.Current()));
    if (tolerance > found.tolerance) {
      found.tolerance = tolerance;
      found.shape = it.Current();
    }
  }
  return found;
}

// A point of `shape` to paint: a vertex's point, an edge's middle (by
// parameter), the middle of anything else's box.
std::optional<gp_Pnt> point_of(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return std::nullopt;
  }
  if (shape.ShapeType() == TopAbs_VERTEX) {
    return BRep_Tool::Pnt(TopoDS::Vertex(shape));
  }
  if (shape.ShapeType() == TopAbs_EDGE && !BRep_Tool::Degenerated(TopoDS::Edge(shape))) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(shape));
    return curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
  }
  Bnd_Box box;
  BRepBndLib::Add(shape, box);
  if (box.IsVoid()) {
    return std::nullopt;
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return gp_Pnt((x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0);
}

// A length for the detail, three significant digits.
std::string mm(double value) {
  std::ostringstream text;
  text.precision(3);
  text << value << " mm";
  return text.str();
}

// Where the tool body comes nearest to a seam of `face` (an edge the face
// uses on both sides of the line where its surface closes), when it comes
// within kNearSeam of one: the point on the seam and the distance. None
// where the face's surface does not close on itself, or the face has no
// seam edge left.
struct SeamMeeting {
  gp_Pnt point;
  double distance = 0.0;
};

std::optional<SeamMeeting> tool_at_seam(const TopoDS_Face& face, const TopoDS_Shape& tool) {
  const BRepAdaptor_Surface surface(face, false);
  if (!surface.IsUClosed() && !surface.IsVClosed()) {
    return std::nullopt;
  }
  std::optional<SeamMeeting> nearest;
  DistanceTo to_tool(tool);
  ShapeMap seen;
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    if (BRep_Tool::Degenerated(edge) || !BRep_Tool::IsClosed(edge, face) || seen.Contains(edge)) {
      continue;
    }
    seen.Add(edge);
    const BRepExtrema_DistShapeShape& distance = to_tool.measure(edge);
    if (!distance.IsDone() || distance.NbSolution() < 1 || distance.Value() > kNearSeam) {
      continue;
    }
    if (!nearest || distance.Value() < nearest->distance) {
      nearest = SeamMeeting{distance.PointOnShape1(1), distance.Value()};
    }
  }
  return nearest;
}

// The widest edge of a target (an operand but the last, the tool body)
// whose tolerance is above kWidenedOperand and reaches the tool body (the
// tool comes within that tolerance of the edge): an earlier step left the
// edge far off its faces, and the operation works inside that zone. None
// where no target has such an edge.
struct WideOperandEdge {
  double tolerance = 0.0;
  TopoDS_Shape edge;
};

std::optional<WideOperandEdge> wide_edge_at_tool(const std::vector<TopoDS_Shape>& inputs) {
  if (inputs.size() < 2) {
    return std::nullopt;
  }
  DistanceTo to_tool(inputs.back());
  std::optional<WideOperandEdge> found;
  for (std::size_t i = 0; i + 1 < inputs.size(); ++i) {
    for (TopExp_Explorer it(inputs[i], TopAbs_EDGE); it.More(); it.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
      const double tolerance = BRep_Tool::Tolerance(edge);
      if (tolerance <= kWidenedOperand || (found && tolerance <= found->tolerance)) {
        continue;
      }
      const BRepExtrema_DistShapeShape& distance = to_tool.measure(edge);
      if (distance.IsDone() && distance.NbSolution() > 0 && distance.Value() <= tolerance) {
        found = WideOperandEdge{tolerance, edge};
      }
    }
  }
  return found;
}

// Where the tool body runs along the seam of a target's face (the edge the
// face uses on both sides of the line where its surface closes): two
// neighbouring points of the seam, of those at kSeamSteps equal steps of its
// parameter (its ends left out, where a tool flush with a neighbouring face
// touches it), and the point halfway between them lie within kAlongSeam of
// the tool body's faces. That halfway point, and the largest of the three
// distances. A tool that crosses the seam reaches it at single points only;
// one that only touches the seam's end is not taken either.
struct SeamRun {
  gp_Pnt point;
  double distance = 0.0;
};

std::optional<SeamRun> tool_along_seam(const std::vector<TopoDS_Shape>& inputs) {
  if (inputs.size() < 2) {
    return std::nullopt;
  }
  const TopoDS_Shape& tool = inputs.back();
  Bnd_Box tool_box;
  BRepBndLib::Add(tool, tool_box);
  if (tool_box.IsVoid()) {
    return std::nullopt;
  }
  tool_box.Enlarge(kAlongSeam);
  std::vector<TopoDS_Face> tool_faces;
  for (TopExp_Explorer it(tool, TopAbs_FACE); it.More(); it.Next()) {
    tool_faces.push_back(TopoDS::Face(it.Current()));
  }
  ShapeMap seen;
  for (std::size_t i = 0; i + 1 < inputs.size(); ++i) {
    for (TopExp_Explorer f(inputs[i], TopAbs_FACE); f.More(); f.Next()) {
      const TopoDS_Face& face = TopoDS::Face(f.Current());
      for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
        if (BRep_Tool::Degenerated(edge) || !BRep_Tool::IsClosed(edge, face) || seen.Contains(edge)) {
          continue;
        }
        seen.Add(edge);
        Bnd_Box edge_box;
        BRepBndLib::Add(edge, edge_box);
        if (edge_box.IsOut(tool_box)) {
          continue;
        }
        const BRepAdaptor_Curve curve(edge);
        const double first = curve.FirstParameter();
        const double step = (curve.LastParameter() - first) / kSeamSteps;
        // How near the seam's point at `t` lies to the tool body's faces,
        // where it lies within kAlongSeam of one.
        const auto near = [&](double t) -> std::optional<double> {
          const gp_Pnt point = curve.Value(t);
          if (tool_box.IsOut(point)) {
            return std::nullopt;
          }
          const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(point);
          for (const TopoDS_Face& tool_face : tool_faces) {
            BRepExtrema_DistShapeShape distance(vertex, tool_face);
            if (distance.IsDone() && distance.NbSolution() > 0 && distance.Value() <= kAlongSeam) {
              return distance.Value();
            }
          }
          return std::nullopt;
        };
        // Two neighbouring points and the one halfway between them: the
        // tool body runs along at least one step of the seam (a tool that
        // crosses the seam meets it at single points, which a step's ends
        // may both happen to be).
        std::optional<double> before;
        for (int k = 1; k < kSeamSteps; ++k) {
          const std::optional<double> here = near(first + step * k);
          if (here && before) {
            if (const std::optional<double> halfway = near(first + step * (k - 0.5))) {
              return SeamRun{curve.Value(first + step * (k - 0.5)), std::max({*before, *here, *halfway})};
            }
          }
          before = here;
        }
      }
    }
  }
  return std::nullopt;
}

// Whether the finding is a face's outline that does not close: the wire's
// own status in its face, or the cause the checker gives for a face it
// calls unorientable.
bool outline_open(const CheckFinding& finding) {
  return (finding.status == BRepCheck_NotClosed && std::string(finding.kind) == "wire") ||
         finding.cause == BRepCheck_NotClosed;
}

// An edge for the traces: its vertices' points in its direction, their
// tolerances and its own.
std::string edge_ends(const TopoDS_Edge& edge) {
  TopoDS_Vertex from;
  TopoDS_Vertex to;
  TopExp::Vertices(edge, from, to, true);
  const auto at = [](const TopoDS_Vertex& vertex) -> std::string {
    if (vertex.IsNull()) {
      return "no vertex";
    }
    const gp_Pnt p = BRep_Tool::Pnt(vertex);
    char text[160];
    std::snprintf(text, sizeof text, "(%.5f, %.5f, %.5f) t%.2g", p.X(), p.Y(), p.Z(), BRep_Tool::Tolerance(vertex));
    return text;
  };
  char own[40];
  std::snprintf(own, sizeof own, ", tolerance %.2g", BRep_Tool::Tolerance(edge));
  return "from " + at(from) + " to " + at(to) + own;
}

// What is wrong with the result in words, from the checker's status alone;
// empty where the generic words say it as well.
std::string what_is_wrong(const CheckFinding& finding) {
  const std::string kind = finding.kind;
  if (outline_open(finding)) {
    return "the outline of a face of the result does not close up";
  }
  switch (finding.status) {
  case BRepCheck_IntersectingWires:
    return "two outlines of a face of the result cross each other";
  case BRepCheck_SelfIntersectingWire:
    return "the outline of a face of the result crosses itself";
  case BRepCheck_InvalidImbricationOfWires:
    return "an outline of a face of the result lies outside the face's outer outline";
  case BRepCheck_BadOrientationOfSubshape:
    if (kind == "solid" || kind == "shell") {
      return "a closed surface of the result faces the wrong way for where it lies";
    }
    return std::string(finding.context_kind) == "shell"
               ? "a face of the result is turned the wrong way against the faces around it"
               : "the outlines of a face of the result run the wrong way around it";
  case BRepCheck_InvalidImbricationOfShells:
    return "the closed surfaces of the result pass through each other";
  case BRepCheck_UnorientableShape:
    return "the faces of the result do not fit together into a closed surface";
  case BRepCheck_NotClosed:
    return "the surface of the result does not close";
  case BRepCheck_FreeEdge:
    return "the surface of the result has a gap along an edge";
  case BRepCheck_InvalidCurveOnSurface:
  case BRepCheck_InvalidCurveOnClosedSurface:
  case BRepCheck_InvalidPointOnCurveOnSurface:
  case BRepCheck_InvalidSameParameterFlag:
    return "an edge of the result does not lie on its faces";
  default:
    return "";
  }
}

} // namespace

InvalidCause invalid_boolean_cause(const CheckFinding& finding, const TopoDS_Shape& result,
                                   const std::vector<TopoDS_Shape>& inputs, double fuzzy) {
  InvalidCause cause;
  // A body that came to the operation with an edge far off its faces, the
  // tool body within that edge's tolerance: the faces' crossings there are
  // lost in it (a variable rounding ended at a notch left such an edge,
  // its tolerance over a metre).
  if (const std::optional<WideOperandEdge> wide = wide_edge_at_tool(inputs)) {
    cause.words = "a step before this one left an edge of the body far off its faces (the geometry kernel widened "
                  "the edge's tolerance to cover the gap), and the tool body reaches into that gap, where the "
                  "geometry kernel cannot tell where the faces cross";
    cause.detail = "an edge of the body has a tolerance of " + mm(wide->tolerance) +
                   " and the tool body comes within it (the modeling tolerance is 1e-07 mm)";
    if (const std::optional<gp_Pnt> at = point_of(wide->edge)) {
      cause.places.push_back(point_place(*at));
    }
    return cause;
  }
  // Edges widened far beyond what the operands had: the bodies meet too
  // closely, or too tangentially, for the kernel to keep their faces apart.
  double operands = 0.0;
  for (const TopoDS_Shape& input : inputs) {
    operands = std::max(operands, widest(input).tolerance);
  }
  const Widest widened = widest(result);
  const bool widened_far = widened.tolerance > std::max(kWidenedTolerance, 10.0 * std::max(operands, fuzzy));
  const std::string widened_detail = "an edge or vertex tolerance of the result grew to " + mm(widened.tolerance) +
                                     " (the operands' largest: " + mm(operands) + ")";
  // The tool body running along a face's seam, within a few times the
  // modelling tolerance: OCCT takes the seam for an edge lying on the
  // tool's face and builds the faces on both sides of it wrong, widening
  // the edges there where it does (a hole leaving a wall of 1e-7 mm beside
  // a cylinder's side, on its seam, cuts right with the seam turned away).
  // Since port patch 3382 that hole and a notch across a spline plate's
  // closing point are built, and since port patch 3638 the notch whose side
  // crosses the plate's side 1e-6 mm past its closing point too (OCCT's
  // face/face step found no section line beside the seam there and the cut
  // was refused with these words, mitcad#3620, mitcad#3638). The cause,
  // where the widened edges are what it left.
  if (const std::optional<SeamRun> run = tool_along_seam(inputs)) {
    // Ends with what the user can do (mitcad#5895, GitHub
    // mitcad/Mitcad#1842): a tool body a little off the seam, or crossing
    // it, is built; the distance stays in the detail.
    cause.words = "the tool body runs along a curved face of the body right on its seam, the line where the "
                  "face's surface closes on itself, within a few times the geometry kernel's modeling tolerance "
                  "of the face, and the geometry kernel cannot build the faces on both sides of that line; to "
                  "build it, move the tool body about 0.1 mm off that line (with an offset or a sketch dimension "
                  "of the feature) or turn it a little";
    cause.detail = "the tool body lies within " + mm(run->distance) + " of the face's seam along part of its length";
    if (widened_far) {
      cause.detail += "; " + widened_detail;
    }
    cause.places.push_back(point_place(run->point));
    return cause;
  }
  if (widened_far) {
    cause.words = "the tool body meets the body so closely or at so shallow an angle that the geometry kernel "
                  "widened the edges where they meet far beyond its modeling tolerance, and the faces there no "
                  "longer fit together";
    cause.detail = widened_detail;
    cause.widened = true;
    if (const std::optional<gp_Pnt> at = point_of(widened.shape)) {
      cause.places.push_back(point_place(*at));
    }
    return cause;
  }
  // A face that closes on itself, where the tool body meets its seam.
  const TopoDS_Shape face = finding.face();
  if (!face.IsNull() && !inputs.empty()) {
    if (const std::optional<SeamMeeting> seam = tool_at_seam(TopoDS::Face(face), inputs.back())) {
      const std::string there = outline_open(finding) ? "the face's outline does not close up there"
                                : finding.status == BRepCheck_IntersectingWires
                                    ? "the face's outlines cross each other there"
                                    : "the face is not valid there";
      // What the user can do last (mitcad#5895): the seam's neighbourhood
      // is kNearSeam wide.
      cause.words = "the tool body meets a curved face on or right beside its seam, the line where the face's "
                    "surface closes on itself, and " +
                    there + "; to build it, move the tool body about 0.1 mm away from that line or across it";
      cause.detail = "the tool body comes within " + mm(seam->distance) + " of the face's seam";
      cause.places.push_back(point_place(seam->point));
      return cause;
    }
  }
  cause.words = what_is_wrong(finding);
  if (const std::optional<gp_Pnt> at = point_of(face.IsNull() ? finding.shape : face)) {
    cause.places.push_back(point_place(*at));
  }
  return cause;
}

double stretched_vertex(const TopoDS_Shape& result, const std::vector<TopoDS_Shape>& operands, double fuzzy) {
  if (result.IsNull()) {
    return 0.0;
  }
  const double largest = BRep_Tool::MaxTolerance(result, TopAbs_VERTEX);
  if (largest <= kWidenedTolerance) {
    return 0.0;
  }
  double smallest = std::numeric_limits<double>::infinity();
  double operand_tolerance = 0.0;
  for (const TopoDS_Shape& operand : operands) {
    if (operand.IsNull()) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::Add(operand, box, false);
    if (box.IsVoid()) {
      continue;
    }
    smallest = std::min(smallest, std::sqrt(box.SquareExtent()));
    operand_tolerance = std::max({operand_tolerance, BRep_Tool::MaxTolerance(operand, TopAbs_VERTEX),
                                  BRep_Tool::MaxTolerance(operand, TopAbs_EDGE)});
  }
  if (!std::isfinite(smallest)) {
    return 0.0;
  }
  const double limit =
      std::max({kStretchedShare * smallest, kWidenedTolerance, 10.0 * operand_tolerance, 10.0 * fuzzy});
  return largest > limit ? largest : 0.0;
}

void tell_finding(const CheckFinding& finding, const std::function<void(const std::string&)>& tell) {
  const TopoDS_Shape face_shape = finding.face();
  if (face_shape.IsNull()) {
    return;
  }
  const TopoDS_Face face = TopoDS::Face(face_shape);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  char text[400];
  std::snprintf(text, sizeof text, "its face: surface type %d, u %.6f..%.6f, v %.6f..%.6f, area %.6f mm2",
                static_cast<int>(BRepAdaptor_Surface(face, false).GetType()), u0, u1, v0, v1, std::abs(props.Mass()));
  tell(text);
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
    tell("a wire");
    for (TopExp_Explorer e(w.Current(), TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge edge = TopoDS::Edge(e.Current());
      double first = 0.0;
      double last = 0.0;
      const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, face, first, last);
      if (curve.IsNull()) {
        tell("  an edge with no curve on the face, " + edge_ends(edge));
        continue;
      }
      const bool forward = edge.Orientation() != TopAbs_REVERSED;
      const gp_Pnt2d a = curve->Value(forward ? first : last);
      const gp_Pnt2d b = curve->Value(forward ? last : first);
      std::snprintf(text, sizeof text, "  edge (%.6f, %.6f) -> (%.6f, %.6f)%s%s, ", a.X(), a.Y(), b.X(), b.Y(),
                    BRep_Tool::IsClosed(edge, face) ? " seam" : "", BRep_Tool::Degenerated(edge) ? " degenerate" : "");
      tell(text + edge_ends(edge));
    }
  }
}

void tell_free_edges(const TopoDS_Shape& shape, const std::function<void(const std::string&)>& tell) {
  constexpr int kShown = 12;
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces_of);
  int alone = 0;
  for (int e = 1; e <= faces_of.Extent(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces_of.FindKey(e));
    if (faces_of(e).Extent() == 1 && !BRep_Tool::Degenerated(edge) && ++alone <= kShown) {
      tell("an edge in one face only, " + edge_ends(edge));
    }
  }
  if (alone > kShown) {
    tell(std::to_string(alone - kShown) + " more edges in one face only");
  }
}

InvalidCause invalid_result_cause(const CheckFinding& finding) {
  InvalidCause cause;
  cause.words = what_is_wrong(finding);
  const TopoDS_Shape face = finding.face();
  if (const std::optional<gp_Pnt> at = point_of(face.IsNull() ? finding.shape : face)) {
    cause.places.push_back(point_place(*at));
  }
  return cause;
}

} // namespace mitcad::geometry::detail
