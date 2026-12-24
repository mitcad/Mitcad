// SPDX-License-Identifier: MIT
// Simulate's tool as solids (CamToolSolid.hpp).
#include "CamToolSolid.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>

#include <QJsonArray>
#include <QJsonValue>
#include <QStringList>

namespace mitcad::cam {
namespace {

using Point2 = std::array<double, 2>;

constexpr double kTurn = 6.28318530717958647692;

std::vector<Point2> points2(const QJsonValue& value) {
  std::vector<Point2> out;
  for (const QJsonValue& p : value.toArray()) {
    const QJsonArray a = p.toArray();
    if (a.size() >= 2) {
      out.push_back({a.at(0).toDouble(), a.at(1).toDouble()});
    }
  }
  return out;
}

// The part of a revolved outline whose height is from `lo` to `hi`,
// closed on the axis at both ends.
std::vector<Point2> clipped(const std::vector<Point2>& profile, double lo, double hi) {
  std::vector<Point2> out;
  const auto add = [&out](const Point2& p) {
    if (out.empty() || std::abs(out.back()[0] - p[0]) > 1e-9 || std::abs(out.back()[1] - p[1]) > 1e-9) {
      out.push_back(p);
    }
  };
  for (std::size_t i = 0; i + 1 < profile.size(); ++i) {
    const Point2 a = profile[i];
    const Point2 b = profile[i + 1];
    const double dh = b[1] - a[1];
    double t0 = 0.0;
    double t1 = 1.0;
    if (std::abs(dh) < 1e-12) {
      if (a[1] < lo - 1e-9 || a[1] > hi + 1e-9) {
        continue;
      }
    } else {
      double ta = (lo - a[1]) / dh;
      double tb = (hi - a[1]) / dh;
      if (ta > tb) {
        std::swap(ta, tb);
      }
      t0 = std::max(0.0, ta);
      t1 = std::min(1.0, tb);
      if (t0 > t1) {
        continue;
      }
    }
    const auto at = [&](double t) { return Point2{a[0] + (b[0] - a[0]) * t, a[1] + dh * t}; };
    add(at(t0));
    add(at(t1));
  }
  if (out.empty()) {
    return out;
  }
  if (out.front()[0] > 1e-9) {
    out.insert(out.begin(), Point2{0.0, out.front()[1]});
  }
  if (out.back()[0] > 1e-9) {
    out.push_back(Point2{0.0, out.back()[1]});
  }
  return out;
}

void vertex(SolidPart& part, double x, double y, double z, double nx, double ny, double nz) {
  const double length = std::sqrt(nx * nx + ny * ny + nz * nz);
  if (length > 1e-12) {
    nx /= length;
    ny /= length;
    nz /= length;
  }
  for (const double v : {x, y, z}) {
    part.points.push_back(static_cast<float>(v));
  }
  for (const double v : {nx, ny, nz}) {
    part.normals.push_back(static_cast<float>(v));
  }
}

double signedArea(const std::vector<Point2>& polygon) {
  double area = 0.0;
  for (std::size_t i = 0; i < polygon.size(); ++i) {
    const Point2& a = polygon[i];
    const Point2& b = polygon[(i + 1) % polygon.size()];
    area += a[0] * b[1] - b[0] * a[1];
  }
  return area / 2.0;
}

// Ear clipping of a counter-clockwise simple polygon: triangles as indices.
std::vector<int> triangulated(const std::vector<Point2>& polygon) {
  std::vector<int> left(polygon.size());
  for (std::size_t i = 0; i < polygon.size(); ++i) {
    left[i] = static_cast<int>(i);
  }
  std::vector<int> out;
  const auto cross = [](const Point2& o, const Point2& a, const Point2& b) {
    return (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  };
  std::size_t guard = 0;
  while (left.size() > 3 && guard++ < polygon.size() * polygon.size()) {
    bool clipped = false;
    for (std::size_t i = 0; i < left.size(); ++i) {
      const int ia = left[(i + left.size() - 1) % left.size()];
      const int ib = left[i];
      const int ic = left[(i + 1) % left.size()];
      const Point2& a = polygon[static_cast<std::size_t>(ia)];
      const Point2& b = polygon[static_cast<std::size_t>(ib)];
      const Point2& c = polygon[static_cast<std::size_t>(ic)];
      if (cross(a, b, c) <= 1e-12) {
        continue; // reflex or flat
      }
      bool inside = false;
      for (const int k : left) {
        if (k == ia || k == ib || k == ic) {
          continue;
        }
        const Point2& p = polygon[static_cast<std::size_t>(k)];
        if (cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0) {
          inside = true;
          break;
        }
      }
      if (inside) {
        continue;
      }
      out.insert(out.end(), {ia, ib, ic});
      left.erase(left.begin() + static_cast<std::ptrdiff_t>(i));
      clipped = true;
      break;
    }
    if (!clipped) {
      break; // not simple: fan the rest
    }
  }
  for (std::size_t i = 1; i + 1 < left.size(); ++i) {
    out.insert(out.end(), {left[0], left[i], left[i + 1]});
  }
  return out;
}

QString kindName(SolidPart::Kind kind) {
  switch (kind) {
  case SolidPart::Kind::Flutes:
    return QStringLiteral("flutes");
  case SolidPart::Kind::Shank:
    return QStringLiteral("shank");
  case SolidPart::Kind::Holder:
    return QStringLiteral("holder");
  case SolidPart::Kind::Spindle:
    return QStringLiteral("spindle nose");
  case SolidPart::Kind::Insert:
    return QStringLiteral("insert");
  case SolidPart::Kind::LatheHolder:
    return QStringLiteral("lathe holder");
  case SolidPart::Kind::Table:
    return QStringLiteral("table");
  case SolidPart::Kind::Fixture:
    return QStringLiteral("fixture");
  }
  return QString();
}

} // namespace

SolidPart revolvedPart(const std::vector<Point2>& profile, double base, int segments) {
  SolidPart part;
  const int steps = std::max(8, segments);
  for (std::size_t i = 0; i + 1 < profile.size(); ++i) {
    const Point2 a = profile[i];
    const Point2 b = profile[i + 1];
    if (a[0] < 1e-9 && b[0] < 1e-9) {
      continue; // along the axis: nothing to draw
    }
    const double dr = b[0] - a[0];
    const double dh = b[1] - a[1];
    if (std::abs(dr) < 1e-12 && std::abs(dh) < 1e-12) {
      continue;
    }
    // Outward in the (r, h) plane.
    const double nr = dh;
    const double nh = -dr;
    const int first = part.vertices();
    for (int s = 0; s <= steps; ++s) {
      const double angle = kTurn * s / steps;
      const double c = std::cos(angle);
      const double sn = std::sin(angle);
      vertex(part, a[0] * c, a[0] * sn, base + a[1], nr * c, nr * sn, nh);
      vertex(part, b[0] * c, b[0] * sn, base + b[1], nr * c, nr * sn, nh);
    }
    for (int s = 0; s < steps; ++s) {
      const int v = first + 2 * s;
      part.triangles.insert(part.triangles.end(), {v, v + 2, v + 1, v + 1, v + 2, v + 3});
    }
  }
  return part;
}

SolidPart meshPart(const QJsonObject& mesh, double base) {
  SolidPart part;
  const QJsonArray coords = mesh.value(QStringLiteral("vertices")).toArray();
  const QJsonArray corners = mesh.value(QStringLiteral("triangles")).toArray();
  const int count = static_cast<int>(coords.size() / 3);
  if (count == 0 || corners.size() % 3 != 0) {
    return part;
  }
  std::vector<double> at(static_cast<std::size_t>(count) * 3);
  for (int i = 0; i < count * 3; ++i) {
    at[static_cast<std::size_t>(i)] = coords.at(i).toDouble();
  }
  // Each vertex's normal: the sum of its triangles' (area weighted), so a
  // face meshed with shared vertices is smooth and the edges between
  // faces (vertices of their own) stay sharp.
  std::vector<double> normal(at.size(), 0.0);
  std::vector<int> triangles;
  triangles.reserve(static_cast<std::size_t>(corners.size()));
  for (qsizetype t = 0; t + 2 < corners.size(); t += 3) {
    const int a = corners.at(t).toInt(-1);
    const int b = corners.at(t + 1).toInt(-1);
    const int c = corners.at(t + 2).toInt(-1);
    if (a < 0 || b < 0 || c < 0 || a >= count || b >= count || c >= count) {
      return SolidPart{};
    }
    const double* pa = &at[static_cast<std::size_t>(a) * 3];
    const double* pb = &at[static_cast<std::size_t>(b) * 3];
    const double* pc = &at[static_cast<std::size_t>(c) * 3];
    const double u[3] = {pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]};
    const double v[3] = {pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]};
    const double n[3] = {u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]};
    for (const int k : {a, b, c}) {
      for (int axis = 0; axis < 3; ++axis) {
        normal[static_cast<std::size_t>(k) * 3 + static_cast<std::size_t>(axis)] += n[axis];
      }
    }
    triangles.insert(triangles.end(), {a, b, c});
  }
  for (int i = 0; i < count; ++i) {
    const std::size_t k = static_cast<std::size_t>(i) * 3;
    vertex(part, at[k], at[k + 1], base + at[k + 2], normal[k], normal[k + 1], normal[k + 2]);
  }
  part.triangles = std::move(triangles);
  return part;
}

SolidPart extrudedPart(const std::vector<Point2>& input, double depth) {
  SolidPart part;
  // An outline may close on its first point or repeat one (a boring bar's
  // holder does): a side without a length has no normal, and the view
  // cannot draw it.
  const auto same = [](const Point2& a, const Point2& b) {
    return std::abs(a[0] - b[0]) < 1e-9 && std::abs(a[1] - b[1]) < 1e-9;
  };
  std::vector<Point2> polygon;
  for (const Point2& p : input) {
    if (polygon.empty() || !same(polygon.back(), p)) {
      polygon.push_back(p);
    }
  }
  while (polygon.size() >= 2 && same(polygon.front(), polygon.back())) {
    polygon.pop_back();
  }
  if (polygon.size() < 3 || !(depth > 0.0)) {
    return part;
  }
  if (signedArea(polygon) < 0.0) {
    std::reverse(polygon.begin(), polygon.end());
  }
  const double half = depth / 2.0;
  // The two faces (x, z) at y = ±half.
  const std::vector<int> caps = triangulated(polygon);
  for (const double y : {-half, half}) {
    const int first = part.vertices();
    for (const Point2& p : polygon) {
      vertex(part, p[0], y, p[1], 0.0, y < 0.0 ? -1.0 : 1.0, 0.0);
    }
    for (const int k : caps) {
      part.triangles.push_back(first + k);
    }
  }
  // The sides: outward of a counter-clockwise (x, z) edge is (dz, -dx).
  for (std::size_t i = 0; i < polygon.size(); ++i) {
    const Point2& a = polygon[i];
    const Point2& b = polygon[(i + 1) % polygon.size()];
    const double nx = b[1] - a[1];
    const double nz = -(b[0] - a[0]);
    const int v = part.vertices();
    vertex(part, a[0], -half, a[1], nx, 0.0, nz);
    vertex(part, b[0], -half, b[1], nx, 0.0, nz);
    vertex(part, a[0], half, a[1], nx, 0.0, nz);
    vertex(part, b[0], half, b[1], nx, 0.0, nz);
    part.triangles.insert(part.triangles.end(), {v, v + 1, v + 2, v + 2, v + 1, v + 3});
  }
  return part;
}

ToolSolid toolSolid(const QJsonObject& body, bool holder, int segments) {
  ToolSolid solid;
  const QString kind = body.value(QStringLiteral("kind")).toString();
  const auto keep = [&solid](SolidPart part, SolidPart::Kind as) {
    if (!part.empty()) {
      part.kind = as;
      solid.parts.push_back(std::move(part));
    }
  };
  if (kind == QStringLiteral("mill")) {
    const std::vector<Point2> profile = points2(body.value(QStringLiteral("profile")));
    if (profile.size() < 2) {
      return solid;
    }
    solid.kind = kind;
    double top = 0.0;
    for (const Point2& p : profile) {
      top = std::max(top, p[1]);
    }
    const double flutes = std::clamp(body.value(QStringLiteral("flute_length")).toDouble(top), 0.0, top);
    keep(revolvedPart(clipped(profile, 0.0, flutes), 0.0, segments), SolidPart::Kind::Flutes);
    if (flutes < top - 1e-9) {
      keep(revolvedPart(clipped(profile, flutes, top), 0.0, segments), SolidPart::Kind::Shank);
    }
    if (!holder) {
      return solid;
    }
    const double stickOut = body.value(QStringLiteral("stick_out")).toDouble(top);
    const QJsonObject libraryHolder = body.value(QStringLiteral("holder")).toObject();
    const QJsonObject spindle = body.value(QStringLiteral("spindle")).toObject();
    if (!libraryHolder.isEmpty()) {
      solid.holder = libraryHolder.value(QStringLiteral("name")).toString();
      // A holder of the user's own made from a part (TL6b): the part's
      // mesh; else the revolved outline.
      const QJsonObject mesh = libraryHolder.value(QStringLiteral("mesh")).toObject();
      SolidPart drawn = mesh.isEmpty() ? SolidPart{} : meshPart(mesh, stickOut);
      if (drawn.empty()) {
        drawn = revolvedPart(points2(libraryHolder.value(QStringLiteral("profile"))), stickOut, segments);
      }
      keep(std::move(drawn), SolidPart::Kind::Holder);
    } else if (!spindle.isEmpty()) {
      solid.holder = QStringLiteral("spindle nose");
      const double r = spindle.value(QStringLiteral("diameter")).toDouble() / 2.0;
      const double l = spindle.value(QStringLiteral("length")).toDouble();
      keep(revolvedPart({{0.0, 0.0}, {r, 0.0}, {r, l}, {0.0, l}}, stickOut, segments), SolidPart::Kind::Spindle);
    }
    return solid;
  }
  if (kind == QStringLiteral("turn")) {
    const QJsonObject outline = body.value(QStringLiteral("outline")).toObject();
    solid.kind = kind;
    keep(extrudedPart(points2(outline.value(QStringLiteral("insert"))), body.value(QStringLiteral("thickness")).toDouble(4.76)),
         SolidPart::Kind::Insert);
    if (holder) {
      solid.holder = QStringLiteral("holder");
      keep(extrudedPart(points2(outline.value(QStringLiteral("holder"))),
                        body.value(QStringLiteral("holder_size")).toDouble(20.0)),
           SolidPart::Kind::LatheHolder);
    }
  }
  return solid;
}

int ToolSolid::triangleCount() const {
  int count = 0;
  for (const SolidPart& part : parts) {
    count += part.triangleCount();
  }
  return count;
}

QString ToolSolid::log(const QString& operation) const {
  if (empty()) {
    return QStringLiteral("CAM tool solid: %1: none").arg(operation);
  }
  QStringList names;
  for (const SolidPart& part : parts) {
    QString name = kindName(part.kind);
    if (part.kind == SolidPart::Kind::Holder && !holder.isEmpty()) {
      name += QStringLiteral(" (%1)").arg(holder);
    }
    names << name;
  }
  return QStringLiteral("CAM tool solid: %1: %2, %3, %4 triangles")
      .arg(operation, kind, names.join(QStringLiteral(", ")))
      .arg(triangleCount());
}

} // namespace mitcad::cam
