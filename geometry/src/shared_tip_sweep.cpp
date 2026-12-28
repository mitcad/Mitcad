// SPDX-License-Identifier: MIT
#include "shared_tip_sweep.hpp"

#include <algorithm>
#include <cstddef>
#include <limits>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRep_Tool.hxx>
#include <GeomConvert.hxx>
#include <GeomConvert_BSplineCurveToBezierCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <Message_ProgressRange.hxx>
#include <NCollection_Array2.hxx>
#include <Precision.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Lin.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "history.hpp"
#include "util.hpp"

namespace mitcad::geometry::detail {
namespace {

using Spline = occ::handle<Geom_BSplineCurve>;

// Faces whose edges come from the same curves meet within rounding.
constexpr double kSewing = 1.0e-6;

// The curve between two parameters as a clamped B-spline of its own.
Spline spline_of(const occ::handle<Geom_Curve>& curve, double first, double last) {
  Spline spline;
  if (!curve.IsNull()) {
    spline = GeomConvert::CurveToBSplineCurve(new Geom_TrimmedCurve(curve, first, last));
  }
  if (spline.IsNull()) {
    throw std::runtime_error("a curve of the sweep has no spline form");
  }
  if (spline->IsPeriodic()) {
    spline->SetNotPeriodic();
  }
  return spline;
}

// The rail's curves in order, each running from the profile to the common
// end: along the rail, or against it when not `forward`. Each starts where
// the one before it ends.
std::vector<Spline> rail_splines(const Spine& rail, bool forward) {
  std::vector<Spline> pieces;
  const int count = rail.edge_count();
  for (int k = 0; k < count; ++k) {
    const Spine::EdgeCurve edge = rail.edge_curve(forward ? k : count - 1 - k);
    Spline piece = spline_of(edge.curve, edge.first, edge.last);
    if (edge.forward != forward) {
      piece->Reverse();
    }
    if (!pieces.empty()) {
      piece->SetPole(1, pieces.back()->Pole(pieces.back()->NbPoles()));
    }
    pieces.push_back(piece);
  }
  return pieces;
}

// The straight path and the planes parallel to the profile.
struct Planes {
  gp_Pnt root; // the path's point on the profile
  gp_Vec climb; // the path's move from one plane to the next 1 mm above it
  gp_Vec normal; // the unit normal, towards the common end

  // How far the point's plane lies above the profile.
  double height(const gp_Pnt& point) const { return gp_Vec(root, point).Dot(normal); }
  // The path's point in the plane through `point`.
  gp_Pnt on_path(const gp_Pnt& point) const { return root.Translated(climb * height(point)); }
  // From there across to the point.
  gp_Vec across(const gp_Pnt& point) const { return gp_Vec(on_path(point), point); }
};

// Whether the path is one straight line, of one or more curves.
bool is_straight(const Spine& path) {
  const gp_Pnt start = path.point(0.0);
  const gp_Vec whole(start, path.point(path.length()));
  if (whole.Magnitude() <= Precision::Confusion()) {
    return false;
  }
  const gp_Lin line(start, gp_Dir(whole));
  for (int i = 0; i < path.edge_count(); ++i) {
    if (!path.edge_straight(i) || line.Distance(path.edge_point(i, 0.0)) > Precision::Confusion() ||
        gp_Vec(path.edge_tangent(i, 0.0)).Dot(whole) <= 0.0) {
      return false;
    }
  }
  return true;
}

// Whether the arc climbs all along, so that each plane parallel to the
// profile crosses it once at most: a curve crosses a plane no more often
// than its control polygon does, so an arc whose poles climb does, and one
// whose poles do not is halved until its halves tell. Steps back below
// `rounding` are none.
bool climbs(const occ::handle<Geom_BezierCurve>& arc, const Planes& planes, double rounding, int halvings) {
  double least = std::numeric_limits<double>::infinity();
  double before = planes.height(arc->Pole(1));
  const double first = before;
  for (int k = 2; k <= arc->NbPoles(); ++k) {
    const double height = planes.height(arc->Pole(k));
    least = std::min(least, height - before);
    before = height;
  }
  if (least >= -rounding) {
    return true;
  }
  if (halvings == 0 || before - first < -rounding) {
    return false;
  }
  for (const double from : {0.0, 0.5}) {
    const occ::handle<Geom_BezierCurve> half = occ::down_cast<Geom_BezierCurve>(arc->Copy());
    half->Segment(from, from + 0.5);
    if (!climbs(half, planes, rounding, halvings - 1)) {
      return false;
    }
  }
  return true;
}

// Whether the rail crosses each plane between the profile and the common
// end once, in order. (An arc within one plane does not climb.)
bool crosses_in_order(const std::vector<Spline>& rail, const Planes& planes, double size) {
  const double rounding = 1.0e-10 * size;
  for (const Spline& piece : rail) {
    GeomConvert_BSplineCurveToBezierCurve arcs(piece);
    for (int k = 1; k <= arcs.NbArcs(); ++k) {
      const occ::handle<Geom_BezierCurve> arc = arcs.Arc(k);
      if (planes.height(arc->Pole(arc->NbPoles())) - planes.height(arc->Pole(1)) <= rounding ||
          !climbs(arc, planes, rounding, 40)) {
        return false;
      }
    }
  }
  return true;
}

// Whether the rail meets the path before the end of its last curve: every
// least distance across to the path, sampled along each knot span and
// narrowed down between the samples beside it.
bool meets_path(const std::vector<Spline>& rail, const Planes& planes) {
  constexpr int kSamples = 32;
  for (std::size_t p = 0; p < rail.size(); ++p) {
    const Spline& piece = rail[p];
    const auto width = [&](double u) { return planes.across(piece->Value(u)).Magnitude(); };
    std::vector<double> at{piece->FirstParameter()};
    for (int k = piece->FirstUKnotIndex(); k < piece->LastUKnotIndex(); ++k) {
      const double from = piece->Knot(k);
      const double to = piece->Knot(k + 1);
      for (int i = 1; i <= kSamples; ++i) {
        at.push_back(from + (to - from) * i / kSamples);
      }
    }
    std::vector<double> widths;
    for (const double u : at) {
      widths.push_back(width(u));
    }
    const std::size_t last = at.size() - 1;
    for (std::size_t i = 0; i <= last; ++i) {
      if (i == last && p + 1 == rail.size()) {
        break; // (The common end.)
      }
      if ((i > 0 && widths[i - 1] < widths[i]) || (i < last && widths[i + 1] < widths[i])) {
        continue;
      }
      double low = at[i > 0 ? i - 1 : 0];
      double high = at[std::min(i + 1, last)];
      for (int step = 0; step < 100; ++step) {
        const double third = (high - low) / 3.0;
        if (width(low + third) < width(high - third)) {
          high -= third;
        } else {
          low += third;
        }
      }
      if (std::min(widths[i], width((low + high) / 2.0)) <= Precision::Confusion()) {
        return true;
      }
    }
  }
  return false;
}

// Ends the climbing rail in the plane `height` above the profile.
void end_at(std::vector<Spline>& rail, const Planes& planes, double height) {
  std::size_t p = 0;
  while (p + 1 < rail.size() && planes.height(rail[p]->EndPoint()) < height) {
    ++p;
  }
  const Spline& piece = rail[p];
  const double first = piece->FirstParameter();
  const double last = piece->LastParameter();
  double low = first;
  double high = last;
  for (int step = 0; step < 100; ++step) {
    const double middle = (low + high) / 2.0;
    (planes.height(piece->Value(middle)) < height ? low : high) = middle;
  }
  if (p > 0 && high - first <= 1.0e-9 * (last - first)) {
    rail.resize(p); // (The plane where the piece starts.)
    return;
  }
  piece->Segment(first, high);
  rail.resize(p + 1);
}

// The side a profile's edge sweeps along one curve of the rail. In the
// plane of a rail point the section is path + a w + b (n x w), w the way
// across from the path to the rail there and a, b the profile point's
// coordinates in the same frame of the profile: linear in the path's and
// the rail's points, so the poles combine as the points do. With `to_tip`
// the rail's last pole is the common end, all of the side's last row.
occ::handle<Geom_BSplineSurface> side_surface(const Spline& edge, const Spline& rail, const Planes& planes,
                                              const gp_Vec& root_across, bool to_tip) {
  const int nu = edge->NbPoles();
  const int nv = rail->NbPoles();
  const gp_Vec root_beside = planes.normal.Crossed(root_across);
  const double square = root_across.SquareMagnitude();
  NCollection_Array2<gp_Pnt> poles(1, nu, 1, nv);
  NCollection_Array2<double> weights(1, nu, 1, nv);
  for (int j = 1; j <= nv; ++j) {
    const gp_Pnt on_rail = rail->Pole(j);
    const gp_Pnt on_path = planes.on_path(on_rail);
    const gp_Vec across = planes.across(on_rail);
    const gp_Vec beside = planes.normal.Crossed(across);
    for (int k = 1; k <= nu; ++k) {
      const gp_Vec from_path(planes.root, edge->Pole(k));
      const double a = from_path.Dot(root_across) / square;
      const double b = from_path.Dot(root_beside) / square;
      poles.SetValue(k, j, to_tip && j == nv ? on_rail : on_path.Translated(across * a + beside * b));
      weights.SetValue(k, j, edge->Weight(k) * rail->Weight(j));
    }
  }
  if (edge->IsRational() || rail->IsRational()) {
    return new Geom_BSplineSurface(poles, weights, edge->Knots(), rail->Knots(), edge->Multiplicities(),
                                   rail->Multiplicities(), edge->Degree(), rail->Degree());
  }
  return new Geom_BSplineSurface(poles, edge->Knots(), rail->Knots(), edge->Multiplicities(),
                                 rail->Multiplicities(), edge->Degree(), rail->Degree());
}

// The profile's move into the plane of the rail's point `end`.
gp_Trsf placed_at(const gp_Pnt& end, const Planes& planes, const gp_Vec& root_across) {
  const gp_Vec across = planes.across(end);
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(planes.root, gp_Dir(planes.normal)), root_across.AngleWithRef(across, planes.normal));
  gp_Trsf size;
  size.SetScale(planes.root, across.Magnitude() / root_across.Magnitude());
  gp_Trsf move;
  move.SetTranslation(gp_Vec(planes.root, planes.on_path(end)));
  return move * size * turn;
}

} // namespace

ShapePtr shared_tip_sweep(const SweepFace& face, const gp_Dir& normal, const Spine& path, bool at_start,
                          const Spine& rail, double covered, const NameList& near_names, const NameList& far_names) {
  const double length = path.length();
  const double size = std::max({1.0, length, rail.length()});
  const double tolerance = 1.0e-6 * size;
  const std::vector<NamedWire> loops = face_loops(face.face, face.edges);
  if (path.closed() || rail.closed() || loops.size() != 1 || !is_straight(path)) {
    return nullptr;
  }
  Planes planes;
  planes.root = path.point(at_start ? 0.0 : length);
  const gp_Pnt tip = path.point(at_start ? length : 0.0);
  const gp_Vec whole(planes.root, tip);
  planes.normal = gp_Vec(whole.Dot(gp_Vec(normal)) < 0.0 ? normal.Reversed() : normal);
  const double top = whole.Dot(planes.normal);
  if (top <= tolerance) {
    return nullptr;
  }
  planes.climb = whole / top;

  // Both curves start on the outline, apart, and end together.
  const auto on_outline = [&](const gp_Pnt& point) {
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(point).Vertex(), loops.front().wire);
    return distance.IsDone() && distance.NbSolution() > 0 && distance.Value() <= tolerance;
  };
  const gp_Pnt first = rail.point(0.0);
  const gp_Pnt last = rail.point(rail.length());
  const bool forward = last.Distance(tip) <= tolerance;
  const gp_Pnt start = forward ? first : last;
  if ((!forward && first.Distance(tip) > tolerance) || start.Distance(planes.root) <= tolerance ||
      !on_outline(start) || !on_outline(planes.root)) {
    return nullptr;
  }
  // The rail's ends, there within the tolerance, exactly on the profile's
  // plane and on the path's end.
  std::vector<Spline> pieces = rail_splines(rail, forward);
  const gp_Pnt drawn = pieces.front()->Pole(1);
  pieces.front()->SetPole(1, drawn.Translated(planes.normal * -planes.height(drawn)));
  pieces.back()->SetPole(pieces.back()->NbPoles(), tip);
  if (!crosses_in_order(pieces, planes, size)) {
    return nullptr;
  }
  if (meets_path(pieces, planes)) {
    throw std::invalid_argument("the guide rail meets the path; it must run beside it");
  }
  const bool to_tip = covered >= length - 1.0e-9 * std::max(1.0, length);
  if (!to_tip) {
    end_at(pieces, planes, top * covered / length);
  }
  const gp_Vec root_across = planes.across(pieces.front()->Pole(1));

  std::vector<std::pair<TopoDS_Face, NameList>> faces{{face.face, near_names}};
  for (TopExp_Explorer e(loops.front().wire, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(e.Current());
    NameList names;
    for (const auto& [named, name] : loops.front().edges) {
      if (named.IsSame(edge) && std::find(names.begin(), names.end(), name) == names.end()) {
        names.push_back(name);
      }
    }
    double from = 0.0;
    double to = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, from, to);
    const Spline spline = spline_of(curve, from, to);
    for (std::size_t p = 0; p < pieces.size(); ++p) {
      BRepBuilderAPI_MakeFace side(
          side_surface(spline, pieces[p], planes, root_across, to_tip && p + 1 == pieces.size()),
          Precision::Confusion());
      if (!side.IsDone()) {
        throw std::runtime_error("a side of the sweep between the path and the guide rail could not be built");
      }
      faces.emplace_back(side.Face(), names);
    }
  }
  if (!to_tip) {
    BRepBuilderAPI_Transform end(face.face, placed_at(pieces.back()->EndPoint(), planes, root_across), true);
    faces.emplace_back(TopoDS::Face(end.Shape()), far_names);
  }
  BRepBuilderAPI_Sewing sewing(kSewing);
  for (const auto& [part, names] : faces) {
    sewing.Add(part);
  }
  interruptible([&](const Message_ProgressRange& range) { sewing.Perform(range); });
  FaceNamer namer(oriented_solid(sewing.SewedShape(), "the sweep"));
  for (const auto& [part, names] : faces) {
    const TopoDS_Shape sewn = sewing.IsModified(part) ? sewing.Modified(part) : TopoDS_Shape(part);
    for (const std::string& name : names) {
      namer.add(sewn, name);
    }
  }
  return namer.shape();
}

} // namespace mitcad::geometry::detail
