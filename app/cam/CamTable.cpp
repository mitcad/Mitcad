// SPDX-License-Identifier: MIT
#include "CamTable.hpp"

#include <array>
#include <cmath>

#include <QJsonArray>
#include <QStringList>

namespace mitcad::cam {
namespace {

// Segments round a hole's ring.
constexpr int kRing = 16;
constexpr double kPi = 3.14159265358979323846;
// The rings stand this far over the top, so that they show on it (mm).
constexpr double kOver = 0.05;

void add(std::vector<float>& out, const Point3& p) {
  for (double v : p) {
    out.push_back(static_cast<float>(v));
  }
}

// A box's six faces, each with its own four vertices.
void addBox(SolidPart& part, const std::array<double, 3>& lo, const std::array<double, 3>& hi, const WorkFrame& frame) {
  for (int axis = 0; axis < 3; ++axis) {
    const int u = (axis + 1) % 3;
    const int v = (axis + 2) % 3;
    for (int side = 0; side < 2; ++side) {
      Point3 normal{0.0, 0.0, 0.0};
      normal[static_cast<std::size_t>(axis)] = side == 0 ? -1.0 : 1.0;
      const Point3 turned = frame.directionToModel(normal);
      const int first = part.vertices();
      for (const auto& [i, j] : {std::array{0, 0}, std::array{1, 0}, std::array{1, 1}, std::array{0, 1}}) {
        Point3 corner{0.0, 0.0, 0.0};
        corner[static_cast<std::size_t>(axis)] = (side == 0 ? lo : hi)[static_cast<std::size_t>(axis)];
        corner[static_cast<std::size_t>(u)] = (i == 0 ? lo : hi)[static_cast<std::size_t>(u)];
        corner[static_cast<std::size_t>(v)] = (j == 0 ? lo : hi)[static_cast<std::size_t>(v)];
        add(part.points, frame.toModel(corner));
        add(part.normals, turned);
      }
      const std::array<int, 6> facing = side == 0 ? std::array{0, 2, 1, 0, 3, 2} : std::array{0, 1, 2, 0, 2, 3};
      for (int k : facing) {
        part.triangles.push_back(first + k);
      }
    }
  }
}

// A mesh's triangles, each flat so that edges stay sharp, its points through
// `place`; those that cannot be read left out.
template <typename Place>
void addMesh(SolidPart& part, const QJsonObject& mesh, const Place& place) {
  const QJsonArray vertices = mesh.value(QStringLiteral("vertices")).toArray();
  const QJsonArray triangles = mesh.value(QStringLiteral("triangles")).toArray();
  for (qsizetype t = 0; t + 2 < triangles.size(); t += 3) {
    std::array<Point3, 3> corners{};
    bool read = true;
    for (int c = 0; c < 3; ++c) {
      const qsizetype v = triangles.at(t + c).toInt(-1);
      if (v < 0 || v * 3 + 2 >= vertices.size()) {
        read = false;
        break;
      }
      corners[static_cast<std::size_t>(c)] = place({vertices.at(v * 3).toDouble(), vertices.at(v * 3 + 1).toDouble(),
                                                    vertices.at(v * 3 + 2).toDouble()});
    }
    if (!read) {
      continue;
    }
    const auto& [a, b, c] = corners;
    const Point3 u{b[0] - a[0], b[1] - a[1], b[2] - a[2]};
    const Point3 w{c[0] - a[0], c[1] - a[1], c[2] - a[2]};
    const Point3 n{u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]};
    const double length = std::hypot(n[0], n[1], n[2]);
    if (!(length > 1e-12)) {
      continue;
    }
    for (const Point3& corner : corners) {
      part.triangles.push_back(part.vertices());
      add(part.points, corner);
      add(part.normals, {n[0] / length, n[1] / length, n[2] / length});
    }
  }
}

} // namespace

TableSolid tableSolid(const QJsonObject& answer, const WorkFrame& frame) {
  TableSolid out;
  const QJsonObject table = answer.value(QStringLiteral("table")).toObject();
  if (table.isEmpty()) {
    return out;
  }
  out.part.kind = SolidPart::Kind::Table;
  double top = 0.0;
  for (const QJsonValue& value : table.value(QStringLiteral("boxes")).toArray()) {
    const QJsonArray lo = value.toObject().value(QStringLiteral("min")).toArray();
    const QJsonArray hi = value.toObject().value(QStringLiteral("max")).toArray();
    if (lo.size() != 3 || hi.size() != 3) {
      continue;
    }
    top = table.value(QStringLiteral("origin")).toArray().at(2).toDouble();
    addBox(out.part, {lo.at(0).toDouble(), lo.at(1).toDouble(), lo.at(2).toDouble()},
           {hi.at(0).toDouble(), hi.at(1).toDouble(), hi.at(2).toDouble()}, frame);
  }
  // A part file's own shape (FX2).
  addMesh(out.part, table.value(QStringLiteral("mesh")).toObject(),
          [&frame](const Point3& p) { return frame.toModel(p); });
  // Each hole's ring, and its counterbore's round it.
  std::vector<double> radii{table.value(QStringLiteral("hole_diameter")).toDouble() / 2.0};
  const QJsonArray counterbore = table.value(QStringLiteral("counterbore")).toArray();
  if (!counterbore.isEmpty()) {
    radii.push_back(counterbore.at(0).toDouble() / 2.0);
  }
  const QJsonArray holes = table.value(QStringLiteral("holes")).toArray();
  for (const QJsonValue& value : holes) {
    const QJsonArray at = value.toObject().value(QStringLiteral("at")).toArray();
    for (double radius : radii) {
      const auto point = [&](int k) {
        const double angle = 2.0 * kPi * k / kRing;
        return frame.toModel({at.at(0).toDouble() + radius * std::cos(angle),
                              at.at(1).toDouble() + radius * std::sin(angle), top + kOver});
      };
      for (int k = 0; k < kRing; ++k) {
        add(out.lines, point(k));
        add(out.lines, point(k + 1));
      }
    }
  }
  out.log = QStringLiteral("CAM table: %1, %2, %3 hole(s), %4 triangles")
                .arg(table.value(QStringLiteral("kind")).toString(), table.value(QStringLiteral("placed")).toString())
                .arg(holes.size())
                .arg(out.part.triangleCount());
  return out;
}

TableSolid fixturesSolid(const QJsonObject& answer) {
  TableSolid out;
  out.part.kind = SolidPart::Kind::Fixture;
  QStringList names;
  for (const QJsonValue& value : answer.value(QStringLiteral("fixtures")).toArray()) {
    const QJsonObject fixture = value.toObject();
    names << fixture.value(QStringLiteral("name")).toString();
    const QJsonObject mesh = fixture.value(QStringLiteral("mesh")).toObject();
    addMesh(out.part, mesh, [](const Point3& p) { return p; });
  }
  if (!out.part.empty()) {
    out.log = QStringLiteral("CAM fixtures: %1; %2 triangles")
                  .arg(names.join(QStringLiteral(", ")))
                  .arg(out.part.triangleCount());
  }
  return out;
}

} // namespace mitcad::cam
