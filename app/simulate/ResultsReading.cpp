// SPDX-License-Identifier: MIT
// What the pointer reads on a structural study's results: see
// ResultsReading.hpp.
#include "ResultsReading.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonValue>

namespace mitcad::simulate {

namespace {

using Place = std::array<double, 3>;

Place minus(const Place& a, const Place& b) { return {a[0] - b[0], a[1] - b[1], a[2] - b[2]}; }

double dot(const Place& a, const Place& b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }

Place cross(const Place& a, const Place& b) {
  return {a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]};
}

Place vertexOf(const ResultsMesh& mesh, std::size_t corner) {
  const std::size_t k = static_cast<std::size_t>(mesh.triangles[corner]) * 3;
  return {mesh.points[k], mesh.points[k + 1], mesh.points[k + 2]};
}

bool takenAway(const ReadingLine& line, const Place& at) {
  const auto hides = [&at](const std::array<double, 4>& plane) {
    return plane[0] * at[0] + plane[1] * at[1] + plane[2] * at[2] + plane[3] < 0.0;
  };
  return std::any_of(line.cuts.begin(), line.cuts.end(), [&hides](const std::vector<std::array<double, 4>>& group) {
    return !group.empty() && std::all_of(group.begin(), group.end(), hides);
  });
}

// The results beside have the triangles from here on.
bool isBeside(const ResultsMesh& mesh, int triangle) {
  return !mesh.besideStudy.isEmpty() && triangle >= mesh.besideFromTriangle;
}

} // namespace

bool hasElementValues(const QString& quantity) {
  return quantity == QLatin1String("von_mises") || quantity == QLatin1String("tresca") ||
         quantity.endsWith(QLatin1String("_principal")) || quantity.startsWith(QLatin1String("stress_")) ||
         quantity.startsWith(QLatin1String("strain_")) || quantity == QLatin1String("equivalent_strain") ||
         quantity == QLatin1String("plastic_strain") || quantity == QLatin1String("stretch");
}

ResultsHit frontHit(const ResultsMesh& mesh, const ReadingLine& line) {
  constexpr double kRim = 1e-9; // a line through a side meets one of its triangles
  ResultsHit hit;
  double best = std::numeric_limits<double>::infinity();
  for (std::size_t t = 0; t + 2 < mesh.triangles.size(); t += 3) {
    const Place corner = vertexOf(mesh, t);
    const Place first = minus(vertexOf(mesh, t + 1), corner);
    const Place second = minus(vertexOf(mesh, t + 2), corner);
    const Place across = cross(line.along, second);
    const double size = dot(first, across);
    if (size == 0.0) {
      continue; // seen edge on, or no triangle
    }
    const Place from = minus(line.from, corner);
    const double u = dot(from, across) / size;
    if (!(u >= -kRim && u <= 1.0 + kRim)) {
      continue;
    }
    const Place over = cross(from, first);
    const double v = dot(line.along, over) / size;
    if (!(v >= -kRim && u + v <= 1.0 + kRim)) {
      continue;
    }
    const double depth = dot(second, over) / size;
    if (!(depth >= line.least && depth < best)) {
      continue;
    }
    const Place at{line.from[0] + depth * line.along[0], line.from[1] + depth * line.along[1],
                   line.from[2] + depth * line.along[2]};
    if (takenAway(line, at)) {
      continue;
    }
    best = depth;
    hit.triangle = static_cast<int>(t / 3);
    hit.at = at;
  }
  return hit;
}

ElementReading ElementReading::of(const QJsonObject& answer, const Units& units, double offset) {
  ElementReading reading;
  reading.units = units;
  const QJsonArray drawn = answer.value(QStringLiteral("drawn")).toArray();
  const QJsonArray stresses = answer.value(QStringLiteral("von_mises")).toArray();
  const QJsonArray strains = answer.value(QStringLiteral("equivalent_strain")).toArray();
  const QJsonArray displacements = answer.value(QStringLiteral("displacement")).toArray();
  const QJsonArray shown = answer.value(QStringLiteral("values")).toArray();
  const qsizetype count = stresses.size();
  if (drawn.size() != 3 * count || displacements.size() != count || shown.size() != count ||
      (!strains.isEmpty() && strains.size() != count)) {
    return reading;
  }
  const QString unit = answer.value(QStringLiteral("unit")).toString();
  const QuantityUnit shownUnit = unit == QLatin1String("MPa")  ? units.stress
                                 : unit == QLatin1String("mm") ? units.length
                                                               : QuantityUnit{};
  for (qsizetype i = 0; i < count; ++i) {
    NodeReading node;
    node.at = {drawn.at(3 * i).toDouble() + offset, drawn.at(3 * i + 1).toDouble(), drawn.at(3 * i + 2).toDouble()};
    node.vonMises = toShown(stresses.at(i).toDouble(), units.stress);
    if (!strains.isEmpty()) {
      node.strain = strains.at(i).toDouble();
    }
    node.displacement = toShown(displacements.at(i).toDouble(), units.length);
    if (shown.at(i).isDouble()) {
      node.shown = toShown(shown.at(i).toDouble(), shownUnit);
    }
    reading.nodes.push_back(node);
  }
  return reading;
}

int ElementReading::nearest(const std::array<double, 3>& at) const {
  int found = -1;
  double least = std::numeric_limits<double>::infinity();
  for (std::size_t i = 0; i < nodes.size(); ++i) {
    const Place away = minus(nodes[i].at, at);
    if (const double distance = dot(away, away); distance < least) {
      least = distance;
      found = static_cast<int>(i);
    }
  }
  return found;
}

QJsonObject elementQuery(const ResultsMesh& mesh, int triangle) {
  const bool beside = isBeside(mesh, triangle);
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("simulation_element")},
                    {QStringLiteral("study"), beside ? mesh.besideStudy : mesh.study},
                    {QStringLiteral("results"), beside ? mesh.besideResults : mesh.results},
                    {QStringLiteral("element"), mesh.elements.at(static_cast<std::size_t>(triangle))},
                    {QStringLiteral("quantity"), mesh.quantity},
                    {QStringLiteral("scale"), mesh.scale}};
  if (mesh.unaveraged) {
    query.insert(QStringLiteral("averaging"), QStringLiteral("unaveraged"));
  }
  // A drop study's moment is no load case of its results, nor is the shape the
  // drop leaves.
  const QString loadCase = beside ? mesh.besideCase : mesh.loadCase;
  if (mesh.time) {
    query.insert(QStringLiteral("time"), *mesh.time);
  } else if (!loadCase.isEmpty() && mesh.quantity != QLatin1String("permanent_displacement")) {
    query.insert(QStringLiteral("load_case"), loadCase);
  }
  return query;
}

double elementOffset(const ResultsMesh& mesh, int triangle) {
  return isBeside(mesh, triangle) ? mesh.besideOffset : 0.0;
}

QStringList readingLines(const ElementReading& element, int node, const ResultsMesh& mesh) {
  if (node < 0 || static_cast<std::size_t>(node) >= element.nodes.size()) {
    return {};
  }
  const NodeReading& read = element.nodes[static_cast<std::size_t>(node)];
  const auto line = [](const QString& name, const QString& value) {
    //: %1 a result ("Von Mises stress"), %2 its value with its unit.
    return QCoreApplication::translate("SimulationReading", "%1: %2").arg(name, value);
  };
  QStringList lines;
  const bool among = mesh.quantity == QLatin1String("von_mises") || mesh.quantity == QLatin1String("displacement") ||
                     mesh.quantity == QLatin1String("equivalent_strain");
  if (!among && read.shown) {
    // A drop study's picture has one title, with its moment.
    lines << line(mesh.quantityTitle.isEmpty() ? mesh.title : mesh.quantityTitle, mesh.valueText(*read.shown));
  }
  lines << line(QCoreApplication::translate("Choice", "Von Mises stress"),
                legendValue(read.vonMises, element.units.stress.name));
  if (read.strain) {
    lines << line(QCoreApplication::translate("Choice", "Equivalent strain"), legendValue(*read.strain, QString()));
  }
  lines << line(QCoreApplication::translate("Choice", "Displacement"),
                legendValue(read.displacement, element.units.length.name));
  return lines;
}

} // namespace mitcad::simulate
