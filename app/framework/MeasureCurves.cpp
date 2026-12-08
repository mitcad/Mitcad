// SPDX-License-Identifier: MIT
#include "framework/MeasureCurves.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <utility>

#include <QHash>
#include <QSet>

#include <BRepAdaptor_Curve.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_CurveType.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax3.hxx>
#include <gp_Elips.hxx>

namespace mitcad {

namespace {

constexpr double kFullTurn = 6.283185307179586;
// Ends this close (mm) are one place: a closed curve.
constexpr double kSamePlace = 1e-6;
// A tangent shorter than this (mm per unit of the parameter) stands still.
constexpr double kStill = 1e-12;

std::optional<gp_Dir> unitOf(const gp_Vec& v) {
  if (!(v.Magnitude() > kStill) || !std::isfinite(v.Magnitude())) {
    return std::nullopt;
  }
  return gp_Dir(v);
}

// The unit tangent of `curve` at `t` along its parameter; none where it
// stands still.
std::optional<gp_Dir> tangentAt(const BRepAdaptor_Curve& curve, double t) {
  gp_Pnt p;
  gp_Vec d1;
  curve.D1(t, p, d1);
  return unitOf(d1);
}

} // namespace

std::array<gp_Vec, 3> MeasureFrame::axes() const {
  const gp_Trsf back = toShown.Inverted();
  std::array<gp_Vec, 3> axes = {gp_Vec(1, 0, 0), gp_Vec(0, 1, 0), gp_Vec(0, 0, 1)};
  for (gp_Vec& axis : axes) {
    axis.Transform(back);
    if (axis.Magnitude() > kStill) {
      axis.Normalize();
    }
  }
  return axes;
}

MeasureFrame sketchMeasureFrame(const gp_Pnt& origin, const gp_Vec& xAxis, const gp_Vec& normal,
                                const gp_Trsf& placement) {
  MeasureFrame frame;
  try {
    gp_Trsf toLocal;
    toLocal.SetTransformation(gp_Ax3(origin, gp_Dir(normal), gp_Dir(xAxis)));
    // Out of the occurrence's placement into the component, then into the
    // sketch's frame.
    frame.toShown = toLocal.Multiplied(placement.Inverted());
    frame.sketch = true;
  } catch (const Standard_Failure&) {
    frame = MeasureFrame(); // no frame of its axes: the design's
  }
  return frame;
}

std::optional<MeasureCurveFacts> measureCurveFacts(const TopoDS_Shape& shape) {
  if (shape.IsNull() || TopExp_Explorer(shape, TopAbs_FACE).More()) {
    return std::nullopt;
  }
  std::vector<TopoDS_Edge> edges;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    edges.push_back(TopoDS::Edge(it.Current()));
  }
  if (edges.empty()) {
    return std::nullopt;
  }
  MeasureCurveFacts facts;
  try {
    GProp_GProps props;
    BRepGProp::LinearProperties(shape, props);
    facts.length = props.Mass();
    if (edges.size() > 1) {
      // Edges in a row (a curve laid on a face, a helix): a polyline, its
      // ends those of its wire.
      facts.kind = MeasureCurveKind::Polyline;
      TopoDS_Wire wire;
      if (shape.ShapeType() == TopAbs_WIRE) {
        wire = TopoDS::Wire(shape);
      } else if (TopExp_Explorer wires(shape, TopAbs_WIRE); wires.More()) {
        wire = TopoDS::Wire(wires.Current());
      }
      if (!wire.IsNull()) {
        TopoDS_Vertex first;
        TopoDS_Vertex last;
        TopExp::Vertices(wire, first, last);
        if (!first.IsNull() && !last.IsNull()) {
          const gp_Pnt a = BRep_Tool::Pnt(first);
          const gp_Pnt b = BRep_Tool::Pnt(last);
          facts.closed = first.IsSame(last) || a.Distance(b) <= kSamePlace;
          if (!facts.closed) {
            facts.start = a;
            facts.end = b;
          }
        }
      }
      return facts;
    }
    const BRepAdaptor_Curve curve(edges.front());
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    const gp_Pnt a = curve.Value(first);
    const gp_Pnt b = curve.Value(last);
    facts.closed = a.Distance(b) <= kSamePlace;
    switch (curve.GetType()) {
    case GeomAbs_Line:
      facts.kind = MeasureCurveKind::Line;
      break;
    case GeomAbs_Circle: {
      facts.kind = MeasureCurveKind::Circle;
      const gp_Circ circle = curve.Circle();
      facts.center = circle.Location();
      facts.axis = circle.Axis().Direction();
      facts.radius = circle.Radius();
      facts.sweep = std::min(last - first, kFullTurn);
      facts.closed = facts.closed || facts.sweep >= kFullTurn - 1e-9;
      break;
    }
    case GeomAbs_Ellipse: {
      facts.kind = MeasureCurveKind::Ellipse;
      const gp_Elips ellipse = curve.Ellipse();
      facts.center = ellipse.Location();
      facts.axis = ellipse.Axis().Direction();
      facts.majorRadius = ellipse.MajorRadius();
      facts.minorRadius = ellipse.MinorRadius();
      facts.closed = facts.closed || last - first >= kFullTurn - 1e-9;
      break;
    }
    case GeomAbs_BSplineCurve:
    case GeomAbs_BezierCurve:
      facts.kind = MeasureCurveKind::Spline;
      break;
    default:
      facts.kind = MeasureCurveKind::Other;
      break;
    }
    if (!facts.closed) {
      facts.start = a;
      facts.end = b;
      facts.startDirection = tangentAt(curve, first);
      facts.endDirection = tangentAt(curve, last);
    }
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
  return facts;
}

double sketchLineAngle(const gp_Vec& local) {
  if (std::abs(local.X()) <= kStill && std::abs(local.Y()) <= kStill) {
    return 0.0;
  }
  double angle = std::atan2(local.Y(), local.X()) * 360.0 / kFullTurn;
  if (angle < 0.0) {
    angle += 360.0;
  }
  // A hair under a whole turn reads 0, not 360.
  return angle >= 360.0 - 1e-9 ? 0.0 : angle;
}

std::optional<gp_Circ> circleOf(const TopoDS_Shape& shape) {
  if (shape.IsNull() || TopExp_Explorer(shape, TopAbs_FACE).More()) {
    return std::nullopt;
  }
  std::optional<gp_Circ> found;
  try {
    for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(it.Current()));
      if (curve.GetType() != GeomAbs_Circle) {
        return std::nullopt;
      }
      const gp_Circ circle = curve.Circle();
      if (!found) {
        found = circle;
      } else if (found->Location().Distance(circle.Location()) > kSamePlace ||
                 std::abs(found->Radius() - circle.Radius()) > kSamePlace ||
                 !found->Axis().Direction().IsParallel(circle.Axis().Direction(), 1e-9)) {
        return std::nullopt; // edges of different circles: none of them
      }
    }
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
  return found;
}

MeasureChainOrder orderMeasureChain(const std::vector<MeasureChainLink>& links, const QString& picked) {
  MeasureChainOrder order;
  for (const MeasureChainLink& link : links) {
    order.curves << link.curve;
  }
  const auto pickedLink = std::find_if(links.begin(), links.end(),
                                       [&picked](const MeasureChainLink& link) { return link.curve == picked; });
  if (links.empty() || pickedLink == links.end()) {
    return order;
  }
  // How many of the curves end at each point: two everywhere is a loop,
  // one at two points an open chain; more is a branch.
  QHash<QString, int> ends;
  for (const MeasureChainLink& link : links) {
    if (link.start.isEmpty() || link.end.isEmpty() || link.start == link.end) {
      return order; // a closed curve or one without ends: no chain of them
    }
    ++ends[link.start];
    ++ends[link.end];
  }
  QStringList free;
  for (auto it = ends.cbegin(); it != ends.cend(); ++it) {
    if (it.value() == 1) {
      free << it.key();
    } else if (it.value() != 2) {
      return order; // a branch
    }
  }
  if (!free.isEmpty() && free.size() != 2) {
    return order;
  }
  std::sort(free.begin(), free.end()); // the same walk whatever the hash's order
  // Walk from a free end (a loop: from the picked curve's start).
  const QString from = free.isEmpty() ? pickedLink->start : free.front();
  std::vector<bool> used(links.size(), false);
  std::vector<std::pair<std::size_t, bool>> walk; // a link and whether it runs start to end
  QString at = from;
  for (std::size_t step = 0; step < links.size(); ++step) {
    std::size_t next = links.size();
    for (std::size_t i = 0; i < links.size(); ++i) {
      if (!used[i] && (links[i].start == at || links[i].end == at)) {
        next = i;
        break;
      }
    }
    if (next == links.size()) {
      break;
    }
    used[next] = true;
    const bool forward = links[next].start == at;
    walk.emplace_back(next, forward);
    at = forward ? links[next].end : links[next].start;
  }
  const bool loop = free.isEmpty();
  if (walk.size() != links.size() || (loop && at != from)) {
    return order; // in pieces
  }
  // The picked curve passed from its own start to its end.
  const auto pickedIndex = static_cast<std::size_t>(pickedLink - links.begin());
  const auto pickedStep = std::find_if(walk.begin(), walk.end(), [pickedIndex](const std::pair<std::size_t, bool>& s) {
    return s.first == pickedIndex;
  });
  QString start = from;
  QString end = at;
  if (!pickedStep->second) {
    std::reverse(walk.begin(), walk.end());
    std::swap(start, end);
  }
  if (loop) {
    // From the picked curve on, round the loop.
    const auto first = std::find_if(walk.begin(), walk.end(), [pickedIndex](const std::pair<std::size_t, bool>& s) {
      return s.first == pickedIndex;
    });
    std::rotate(walk.begin(), first, walk.end());
  }
  order.curves.clear();
  for (const std::pair<std::size_t, bool>& step : walk) {
    order.curves << links[step.first].curve;
  }
  order.ordered = true;
  order.loop = loop;
  if (!loop) {
    order.start = start;
    order.end = end;
  }
  return order;
}

QStringList spatialMeasureChain(const std::vector<MeasureSpatialCurve>& curves, const QString& picked) {
  const auto find = [&curves](const QString& id) -> const MeasureSpatialCurve* {
    for (const MeasureSpatialCurve& curve : curves) {
      if (curve.curve == id) {
        return &curve;
      }
    }
    return nullptr;
  };
  const MeasureSpatialCurve* first = find(picked);
  if (first == nullptr || !first->joins) {
    return {picked};
  }
  // The joining curves of one construction kind that end at a point, by
  // the point's identity (not by where it lies).
  const auto incident = [&curves](const QString& point, bool construction) {
    QStringList at;
    if (point.isEmpty()) {
      return at;
    }
    for (const MeasureSpatialCurve& curve : curves) {
      if (curve.joins && curve.construction == construction && (curve.start == point || curve.end == point)) {
        at << curve.curve;
      }
    }
    return at;
  };
  QStringList chain{picked};
  QSet<QString> in{picked};
  bool grew = true;
  while (grew) {
    grew = false;
    for (const QString& id : QStringList(chain)) {
      const MeasureSpatialCurve* curve = find(id);
      if (curve == nullptr) {
        continue;
      }
      for (const QString& end : {curve->start, curve->end}) {
        const QStringList at = incident(end, curve->construction);
        if (at.size() != 2) {
          continue; // a free end or a branch: the chain stops there
        }
        for (const QString& next : at) {
          if (!in.contains(next)) {
            in.insert(next);
            chain << next;
            grew = true;
          }
        }
      }
    }
  }
  return chain;
}

} // namespace mitcad
