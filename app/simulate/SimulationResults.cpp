// SPDX-License-Identifier: MIT
// Simulation results in the 3D view (mitcad#1335): see SimulationResults.hpp.
#include "SimulationResults.hpp"

#include "../framework/Theme.hpp"
#include "ExperimentalNotice.hpp"
#include "SimulationUnits.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <limits>
#include <map>
#include <numeric>
#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QStringList>

namespace mitcad::simulate {

ResultsMesh ResultsMesh::of(const QJsonObject& field) {
  ResultsMesh mesh;
  // A mesh generated before any solve is `meshed` alone (mitcad#6149).
  if (!field.value(QStringLiteral("solved")).toBool() && !field.value(QStringLiteral("meshed")).toBool()) {
    return mesh;
  }
  const QJsonArray points = field.value(QStringLiteral("points")).toArray();
  const QJsonArray values = field.value(QStringLiteral("values")).toArray();
  const QJsonArray triangles = field.value(QStringLiteral("triangles")).toArray();
  if (points.size() % 3 != 0 || triangles.size() % 3 != 0 || values.size() * 3 != points.size()) {
    return mesh;
  }
  const qsizetype vertices = values.size();
  for (const QJsonValue& index : triangles) {
    const int k = index.toInt(-1);
    if (k < 0 || k >= vertices) {
      return ResultsMesh();
    }
    mesh.triangles.push_back(k);
  }
  mesh.points.reserve(static_cast<std::size_t>(points.size()));
  for (const QJsonValue& coordinate : points) {
    mesh.points.push_back(static_cast<float>(coordinate.toDouble()));
  }
  mesh.values.reserve(static_cast<std::size_t>(values.size()));
  // A place whose value is not known comes as null: not a number, never 0.
  for (const QJsonValue& value : values) {
    mesh.withoutValue = mesh.withoutValue || !value.isDouble();
    mesh.values.push_back(static_cast<float>(value.toDouble(std::numeric_limits<double>::quiet_NaN())));
  }
  // The element edges of Show Mesh (mitcad#3352); edges that name no
  // vertex refuse the whole answer, as triangles do.
  const QJsonArray edges = field.value(QStringLiteral("edges")).toArray();
  if (edges.size() % 2 != 0) {
    return ResultsMesh();
  }
  for (const QJsonValue& index : edges) {
    const int k = index.toInt(-1);
    if (k < 0 || k >= vertices) {
      return ResultsMesh();
    }
    mesh.edges.push_back(k);
  }
  // What is drawn over the results (mitcad#6728): lines between vertices,
  // left out when they name one there is not, and the supports and loads.
  const auto lines = [&field, vertices](const QString& key, std::vector<int>& out) {
    const QJsonArray ends = field.value(key).toArray();
    if (ends.size() % 2 != 0) {
      return;
    }
    out.reserve(static_cast<std::size_t>(ends.size()));
    for (const QJsonValue& index : ends) {
      const int k = index.toInt(-1);
      if (k < 0 || k >= vertices) {
        out.clear();
        return;
      }
      out.push_back(k);
    }
  };
  lines(QStringLiteral("mesh_edges"), mesh.elementEdges);
  lines(QStringLiteral("grid"), mesh.grid);
  mesh.glyphs = GlyphSet::of(field);
  // The markers: the places of the lowest and highest values, or the
  // worst elements (mitcad#3352).
  const auto place = [](const QJsonValue& value, ResultsMarker& marker) {
    const QJsonArray at = value.toArray();
    if (at.size() != 3) {
      return false;
    }
    marker.x = static_cast<float>(at.at(0).toDouble());
    marker.y = static_cast<float>(at.at(1).toDouble());
    marker.z = static_cast<float>(at.at(2).toDouble());
    return true;
  };
  ResultsMarker lowest;
  lowest.kind = ResultsMarker::Kind::Lowest;
  if (place(field.value(QStringLiteral("min_at")), lowest)) {
    mesh.markers.push_back(lowest);
  }
  ResultsMarker highest;
  highest.kind = ResultsMarker::Kind::Highest;
  if (place(field.value(QStringLiteral("max_at")), highest)) {
    mesh.markers.push_back(highest);
  }
  const QJsonObject hidden = field.value(QStringLiteral("hidden")).toObject();
  const auto addHidden = [&mesh, &hidden, &place](const QString& key, ResultsMarker::Kind kind) {
    const QJsonObject entry = hidden.value(key).toObject();
    ResultsMarker marker;
    marker.kind = kind;
    marker.value = entry.value(QStringLiteral("value")).toDouble();
    if (entry.value(QStringLiteral("value")).isDouble() && place(entry.value(QStringLiteral("at")), marker)) {
      mesh.markers.push_back(marker);
    }
  };
  addHidden(QStringLiteral("min"), ResultsMarker::Kind::HiddenLowest);
  addHidden(QStringLiteral("max"), ResultsMarker::Kind::HiddenHighest);
  for (const QJsonValue& value : field.value(QStringLiteral("worst")).toArray()) {
    ResultsMarker worst;
    worst.kind = ResultsMarker::Kind::Worst;
    worst.value = value.toObject().value(QStringLiteral("radius_ratio")).toDouble();
    if (place(value.toObject().value(QStringLiteral("at")), worst)) {
      mesh.markers.push_back(worst);
    }
  }
  // The probes labeled and a section's cut face (mitcad#3881); a probe
  // without its place is left out, a cut larger than the mesh refuses.
  for (const QJsonValue& value : field.value(QStringLiteral("probes")).toArray()) {
    const QJsonObject entry = value.toObject();
    ResultsMarker drawn;
    if (!place(entry.value(QStringLiteral("drawn")), drawn)) {
      continue;
    }
    ResultsProbe probe;
    probe.name = entry.value(QStringLiteral("name")).toString();
    probe.x = drawn.x;
    probe.y = drawn.y;
    probe.z = drawn.z;
    probe.hasValue = entry.value(QStringLiteral("value")).isDouble();
    probe.value = entry.value(QStringLiteral("value")).toDouble();
    probe.notReached = !probe.hasValue && field.value(QStringLiteral("reach")).isDouble() &&
                       !entry.value(QStringLiteral("body")).isNull();
    probe.unknown = !probe.hasValue && !probe.notReached && entry.value(QStringLiteral("body")).isString();
    mesh.probes.push_back(probe);
  }
  const int cut = field.value(QStringLiteral("section")).toObject().value(QStringLiteral("cut_triangles")).toInt();
  if (cut < 0 || cut > mesh.triangleCount()) {
    return ResultsMesh();
  }
  mesh.cutTriangles = cut;
  // Iso-surfaces, the undeformed outline and the results beside
  // (mitcad#5178): a surface or an outline whose numbers do not make whole
  // triangles or segments is left out.
  for (const QJsonValue& value : field.value(QStringLiteral("iso")).toArray()) {
    const QJsonObject entry = value.toObject();
    const QJsonArray floats = entry.value(QStringLiteral("points")).toArray();
    if (floats.size() % 9 != 0) {
      continue;
    }
    ResultsIso iso;
    iso.value = entry.value(QStringLiteral("value")).toDouble();
    iso.points.reserve(static_cast<std::size_t>(floats.size()));
    for (const QJsonValue& coordinate : floats) {
      iso.points.push_back(static_cast<float>(coordinate.toDouble()));
    }
    mesh.isoSurfaces.push_back(std::move(iso));
  }
  const QJsonArray outline = field.value(QStringLiteral("outline")).toArray();
  if (outline.size() % 6 == 0) {
    for (const QJsonValue& coordinate : outline) {
      mesh.outline.push_back(static_cast<float>(coordinate.toDouble()));
    }
  }
  const QJsonObject beside = field.value(QStringLiteral("beside")).toObject();
  mesh.besideStudy = beside.value(QStringLiteral("study")).toString();
  mesh.besideCase = beside.value(QStringLiteral("load_case")).toString();
  mesh.besideCurrent = beside.value(QStringLiteral("current")).toBool(true);
  mesh.besideResults = beside.value(QStringLiteral("results")).toString();
  mesh.besideFromTriangle = beside.value(QStringLiteral("from_triangle")).toInt();
  mesh.besideOffset = beside.value(QStringLiteral("offset")).toArray().at(0).toDouble();
  // For the reading under the pointer (mitcad#8205): one for each triangle.
  const QJsonArray elements = field.value(QStringLiteral("elements")).toArray();
  if (elements.size() * 3 == triangles.size()) {
    mesh.elements.reserve(static_cast<std::size_t>(elements.size()));
    for (const QJsonValue& element : elements) {
      mesh.elements.push_back(element.toInt());
    }
  }
  mesh.results = field.value(QStringLiteral("results")).toString();
  mesh.unaveraged = field.value(QStringLiteral("averaging")).toString() == QLatin1String("unaveraged");
  if (const QJsonValue time = field.value(QStringLiteral("time")); time.isDouble()) {
    mesh.time = time.toDouble();
  }
  mesh.min = field.value(QStringLiteral("min")).toDouble();
  mesh.max = field.value(QStringLiteral("max")).toDouble();
  mesh.study = field.value(QStringLiteral("study")).toString();
  mesh.loadCase = field.value(QStringLiteral("load_case")).toString();
  mesh.quantity = field.value(QStringLiteral("quantity")).toString();
  mesh.unit = field.value(QStringLiteral("unit")).toString();
  mesh.scale = field.value(QStringLiteral("scale")).toDouble();
  mesh.current = field.value(QStringLiteral("current")).toBool(true);
  mesh.soFar = field.value(QStringLiteral("so_far")).toObject().value(QStringLiteral("shown")).toDouble();
  mesh.logarithmic = field.value(QStringLiteral("scale_type")).toString() == QLatin1String("logarithmic");
  mesh.orMore = field.value(QStringLiteral("or_more")).toDouble();
  // The infill's zones for the legend (mitcad#6068).
  mesh.zones = infillZones(field.value(QStringLiteral("zones")).toArray());
  if (mesh.edges.empty()) {
    mesh.creases = creaseEdges(mesh);
  }
  return mesh;
}

QString ResultsMesh::log() const {
  if (empty()) {
    return QStringLiteral("Simulation results overlay: none");
  }
  return loggedText(QStringLiteral("Simulation results overlay: %1 %2 %3, %4 vertices, %5 triangles, %6 to %7")
                        .arg(study, loadCase, quantity)
                        .arg(vertices())
                        .arg(triangleCount())
                        .arg(valueText(min), valueText(max)));
}

QString ResultsMesh::valueText(double value, int digits) const {
  const QString text = legendValue(value, unit, digits);
  return orMore > 0.0 && value >= orMore * (1.0 - 1e-6)
             ? QCoreApplication::translate("SimulationLegend", "%1 or more").arg(text)
             : text;
}

QString ResultsMesh::markerLabel(const ResultsMarker& marker) const {
  switch (marker.kind) {
  case ResultsMarker::Kind::Lowest:
    return QCoreApplication::translate("SimulationLegend", "Min %1").arg(valueText(min));
  case ResultsMarker::Kind::Highest:
    return QCoreApplication::translate("SimulationLegend", "Max %1").arg(valueText(max));
  case ResultsMarker::Kind::HiddenLowest:
    return (cutTriangles > 0 ? QCoreApplication::translate("SimulationLegend", "Min not shown %1")
                             : QCoreApplication::translate("SimulationLegend", "Min inside %1"))
        .arg(valueText(marker.value));
  case ResultsMarker::Kind::HiddenHighest:
    return (cutTriangles > 0 ? QCoreApplication::translate("SimulationLegend", "Max not shown %1")
                             : QCoreApplication::translate("SimulationLegend", "Max inside %1"))
        .arg(valueText(marker.value));
  case ResultsMarker::Kind::Worst:
    break;
  }
  return QString::number(marker.value, 'g', 2);
}

QStringList ResultsMesh::hiddenTexts() const {
  QStringList texts;
  for (const ResultsMarker& marker : markers) {
    if (marker.kind == ResultsMarker::Kind::HiddenLowest) {
      texts << (cutTriangles > 0 ? QCoreApplication::translate("SimulationLegend", "lowest not shown: %1")
                                 : QCoreApplication::translate("SimulationLegend", "lowest inside: %1"))
                   .arg(valueText(marker.value));
    } else if (marker.kind == ResultsMarker::Kind::HiddenHighest) {
      texts << (cutTriangles > 0 ? QCoreApplication::translate("SimulationLegend", "highest not shown: %1")
                                 : QCoreApplication::translate("SimulationLegend", "highest inside: %1"))
                   .arg(valueText(marker.value));
    }
  }
  return texts;
}

QString ResultsMesh::markersLog() const {
  if (empty() || !showMarkers || markers.empty()) {
    return QStringLiteral("Simulation markers: none");
  }
  QStringList parts;
  int worst = 0;
  double lowestQuality = 1.0;
  for (const ResultsMarker& marker : markers) {
    if (marker.kind == ResultsMarker::Kind::Worst) {
      ++worst;
      lowestQuality = std::min(lowestQuality, marker.value);
    } else if (marker.kind == ResultsMarker::Kind::HiddenLowest || marker.kind == ResultsMarker::Kind::HiddenHighest) {
      parts << (marker.kind == ResultsMarker::Kind::HiddenHighest ? QStringLiteral("hidden max %1")
                                                                 : QStringLiteral("hidden min %1"))
                   .arg(valueText(marker.value));
    } else {
      parts << (marker.kind == ResultsMarker::Kind::Highest ? QStringLiteral("max %1") : QStringLiteral("min %1"))
                   .arg(valueText(marker.kind == ResultsMarker::Kind::Highest ? max : min));
    }
  }
  if (worst > 0) {
    parts << QStringLiteral("%1 worst elements, lowest quality %2").arg(worst).arg(lowestQuality, 0, 'g', 2);
  }
  return loggedText(QStringLiteral("Simulation markers: %1 %2").arg(study, parts.join(QStringLiteral(", "))));
}

QString ResultsMesh::probeLabel(const ResultsProbe& probe) const {
  if (probe.notReached) {
    return QCoreApplication::translate("SimulationLegend", "%1 not reached").arg(probe.name);
  }
  if (probe.unknown) {
    return QCoreApplication::translate("SimulationLegend", "%1 no value").arg(probe.name);
  }
  if (!probe.hasValue) {
    return QCoreApplication::translate("SimulationLegend", "%1 outside the bodies").arg(probe.name);
  }
  return QStringLiteral("%1 %2").arg(probe.name, valueText(probe.value));
}

QString ResultsMesh::probesLog() const {
  if (empty() || probes.empty()) {
    return QStringLiteral("Simulation probes: none");
  }
  QStringList parts;
  for (const ResultsProbe& probe : probes) {
    parts << (probe.hasValue     ? QStringLiteral("%1 %2").arg(probe.name, valueText(probe.value))
              : probe.notReached ? QStringLiteral("%1 not reached").arg(probe.name)
              : probe.unknown    ? QStringLiteral("%1 no value").arg(probe.name)
                                 : QStringLiteral("%1 outside").arg(probe.name));
  }
  return loggedText(QStringLiteral("Simulation probes: %1 %2").arg(study, parts.join(QStringLiteral(", "))));
}

QString ResultsMesh::sectionLog() const {
  if (empty() || cutTriangles == 0) {
    return QStringLiteral("Simulation section: none");
  }
  return QStringLiteral("Simulation section: %1 %2 cut triangles").arg(study).arg(cutTriangles);
}

QString ResultsMesh::optionsLog() const {
  QStringList parts;
  if (unaveraged) {
    parts << QStringLiteral("unaveraged");
  }
  if (!isoSurfaces.empty()) {
    parts << QStringLiteral("%1 iso-surfaces").arg(static_cast<int>(isoSurfaces.size()));
  }
  if (!outline.empty()) {
    parts << QStringLiteral("outline %1 segments").arg(static_cast<int>(outline.size() / 6));
  }
  if (!besideStudy.isEmpty()) {
    parts << QStringLiteral("beside %1").arg(besideCase.isEmpty() ? besideStudy : besideStudy + QLatin1Char(' ') + besideCase);
  }
  if (fixedRange) {
    parts << QStringLiteral("fixed range %1 to %2").arg(legendValue(rangeMin, unit), legendValue(rangeMax, unit));
  }
  if (bands >= 2) {
    parts << QStringLiteral("%1 bands").arg(bands);
  }
  // What is drawn over the results, and their colors (mitcad#6728).
  if (!elementEdges.empty()) {
    parts << QStringLiteral("mesh edges %1").arg(static_cast<int>(elementEdges.size() / 2));
  }
  if (!grid.empty()) {
    parts << QStringLiteral("grid %1").arg(static_cast<int>(grid.size() / 2));
  }
  if (!glyphs.empty()) {
    const auto supports = std::count_if(glyphs.glyphs.begin(), glyphs.glyphs.end(), [](const StudyGlyph& glyph) {
      return glyph.kind == StudyGlyph::Kind::Support;
    });
    parts << QStringLiteral("%1 supports").arg(static_cast<int>(supports))
          << QStringLiteral("%1 loads").arg(static_cast<int>(glyphs.glyphs.size()) - static_cast<int>(supports));
  }
  if (colorScale != ColorScale::BlueToViolet) {
    parts << QStringLiteral("colors %1").arg(reversed() ? QStringLiteral("red_to_green") : colorScaleKey(colorScale));
  }
  if (verticalBar) {
    parts << QStringLiteral("vertical color bar");
  }
  if (empty() || parts.isEmpty()) {
    return QStringLiteral("Simulation view options: none");
  }
  return loggedText(QStringLiteral("Simulation view options: %1 %2").arg(study, parts.join(QStringLiteral(", "))));
}

double scaleOf(double value, double min, double max) {
  if (!(max > min) || !std::isfinite(value)) {
    return 0.5;
  }
  return std::clamp((value - min) / (max - min), 0.0, 1.0);
}

double bandedScale(double t, int bands) {
  if (bands < 2) {
    return t;
  }
  const double clamped = std::clamp(t, 0.0, 1.0);
  const int band = std::min(static_cast<int>(clamped * bands), bands - 1);
  return (band + 0.5) / bands;
}

bool ResultsMesh::byMagnitude() const {
  return colorScale == ColorScale::GreenToRed && peakIsMagnitude(quantity);
}

double ResultsMesh::colorMin() const {
  if (byMagnitude()) {
    // A fixed range on one side of zero starts at its end nearer to it.
    const bool crosses = !fixedRange || (rangeMin <= 0.0 && rangeMax >= 0.0);
    return crosses ? 0.0 : std::min(std::abs(rangeMin), std::abs(rangeMax));
  }
  return fixedRange ? rangeMin : min;
}

double ResultsMesh::colorMax() const {
  if (byMagnitude()) {
    return fixedRange ? std::max(std::abs(rangeMin), std::abs(rangeMax)) : std::max(std::abs(min), std::abs(max));
  }
  return fixedRange ? rangeMax : max;
}

double ResultsMesh::colorAt(double value) const {
  if (byMagnitude()) {
    // All zero: the low end, not the middle of a scale without a width.
    const double t = colorMax() > 0.0 ? scaleOf(std::abs(value), colorMin(), colorMax()) : 0.0;
    return bandedScale(t, bands);
  }
  if (logarithmic && colorMin() > 0.0 && value > 0.0) {
    return bandedScale(scaleOf(std::log10(value), std::log10(colorMin()), std::log10(colorMax())), bands);
  }
  return bandedScale(scaleOf(value, colorMin(), colorMax()), bands);
}

bool ResultsMesh::reversed() const {
  return colorScale == ColorScale::GreenToRed && lowIsWorse(quantity);
}

std::vector<QColor> ResultsMesh::scaleColors(bool dark) const {
  std::vector<ColorRole> roles = {ColorRole::SimulationLow, ColorRole::SimulationMid, ColorRole::SimulationHigh};
  if (colorScale == ColorScale::GreenToRed) {
    roles = {ColorRole::SimulationGreen, ColorRole::SimulationYellow, ColorRole::SimulationOrange,
             ColorRole::SimulationRed};
  } else if (colorScale == ColorScale::Thermal) {
    roles = {ColorRole::SimulationThermal0, ColorRole::SimulationThermal1, ColorRole::SimulationThermal2,
             ColorRole::SimulationThermal3, ColorRole::SimulationThermal4};
  } else if (colorScale == ColorScale::Rainbow) {
    roles = {ColorRole::SimulationRainbow0, ColorRole::SimulationRainbow1, ColorRole::SimulationRainbow2,
             ColorRole::SimulationRainbow3, ColorRole::SimulationRainbow4};
  } else if (colorScale == ColorScale::Viridis) {
    roles = {ColorRole::SimulationViridis0, ColorRole::SimulationViridis1, ColorRole::SimulationViridis2,
             ColorRole::SimulationViridis3, ColorRole::SimulationViridis4};
  }
  if (reversed()) {
    std::reverse(roles.begin(), roles.end());
  }
  if (byMagnitude() && !(colorMax() > 0.0)) {
    std::fill(roles.begin(), roles.end(), roles.front());
  }
  std::vector<QColor> colors;
  colors.reserve(roles.size());
  for (const ColorRole role : roles) {
    colors.push_back(viewColor(role, dark));
  }
  return colors;
}

ColoredSurface ResultsMesh::coloredSurface(int first) const {
  ColoredSurface surface;
  surface.triangles.reserve(triangles.size());
  const bool cut = byMagnitude();
  const auto add = [&surface](int a, int b, int c) { surface.triangles.insert(surface.triangles.end(), {a, b, c}); };
  const auto valueAt = [this](int vertex) { return static_cast<double>(values[static_cast<std::size_t>(vertex)]); };
  const auto opposite = [&valueAt](int a, int b) {
    return (valueAt(a) < 0.0 && valueAt(b) > 0.0) || (valueAt(a) > 0.0 && valueAt(b) < 0.0);
  };
  // One vertex for the two triangles of an edge.
  std::map<std::pair<int, int>, int> known;
  const auto zeroOf = [&](int a, int b) {
    const std::pair<int, int> edge = std::minmax({a, b});
    const auto [entry, added] = known.try_emplace(edge, vertices() + static_cast<int>(surface.zeros.size()));
    if (added) {
      const double from = std::abs(valueAt(edge.first));
      surface.zeros.push_back({edge.first, edge.second, from / (from + std::abs(valueAt(edge.second)))});
    }
    return entry->second;
  };
  for (std::size_t t = 0; t + 2 < triangles.size(); t += 3) {
    const std::array<int, 3> corners{triangles[t], triangles[t + 1], triangles[t + 2]};
    if (std::any_of(corners.begin(), corners.end(), [first](int vertex) { return vertex < first; })) {
      continue;
    }
    bool whole = !cut || std::any_of(corners.begin(), corners.end(),
                                     [&valueAt](int vertex) { return !std::isfinite(valueAt(vertex)); });
    for (std::size_t k = 0; k < 3 && !whole; ++k) {
      const int a = corners[k];
      const int b = corners[(k + 1) % 3];
      const int c = corners[(k + 2) % 3];
      if (opposite(a, b) && opposite(a, c)) {
        // One corner on its own side of zero.
        const int ab = zeroOf(a, b);
        const int ac = zeroOf(a, c);
        add(a, ab, ac);
        add(ab, b, c);
        add(ab, c, ac);
        break;
      }
      if (valueAt(a) == 0.0 && opposite(b, c)) {
        const int bc = zeroOf(b, c);
        add(a, b, bc);
        add(a, bc, c);
        break;
      }
      whole = k == 2; // nothing to cut from any corner
    }
    if (whole) {
      add(corners[0], corners[1], corners[2]);
    }
  }
  return surface;
}

std::vector<QColor> ResultsMesh::surfaceColors(const ColoredSurface& surface, bool dark) const {
  const std::vector<QColor> stops = scaleColors(dark);
  const QColor unknown = viewColor(ColorRole::Body, dark);
  std::vector<QColor> colors;
  colors.reserve(values.size() + surface.zeros.size());
  for (const float value : values) {
    colors.push_back(std::isnan(value) ? unknown : scaleColor(colorAt(static_cast<double>(value)), stops));
  }
  // Where the value passes zero inside a triangle (mitcad#7529).
  colors.insert(colors.end(), surface.zeros.size(), scaleColor(colorAt(0.0), stops));
  return colors;
}

QColor ResultsMesh::markerColor(const ResultsMarker& marker, bool dark) const {
  const std::vector<QColor> stops = scaleColors(dark);
  const bool lowest = marker.kind == ResultsMarker::Kind::Lowest || marker.kind == ResultsMarker::Kind::HiddenLowest;
  if (!byMagnitude()) {
    return lowest ? stops.front() : stops.back();
  }
  const double value = marker.kind == ResultsMarker::Kind::Lowest    ? min
                       : marker.kind == ResultsMarker::Kind::Highest ? max
                                                                     : marker.value;
  return scaleColor(colorAt(value), stops);
}

QColor scaleColor(double t, const QColor& low, const QColor& mid, const QColor& high) {
  const double clamped = std::clamp(t, 0.0, 1.0);
  const QColor& from = clamped <= 0.5 ? low : mid;
  const QColor& to = clamped <= 0.5 ? mid : high;
  const double s = clamped <= 0.5 ? clamped * 2.0 : (clamped - 0.5) * 2.0;
  const auto mix = [s](double a, double b) { return static_cast<float>(a + (b - a) * s); };
  QColor color;
  color.setRgbF(mix(from.redF(), to.redF()), mix(from.greenF(), to.greenF()), mix(from.blueF(), to.blueF()));
  return color;
}

QColor scaleColor(double t, const std::vector<QColor>& stops) {
  if (stops.empty()) {
    return QColor();
  }
  const double place = std::clamp(t, 0.0, 1.0) * static_cast<double>(stops.size() - 1);
  const std::size_t from = std::min(static_cast<std::size_t>(place), stops.size() - 1);
  const std::size_t to = std::min(from + 1, stops.size() - 1);
  const double s = place - static_cast<double>(from);
  const auto mix = [s](double a, double b) { return static_cast<float>(a + (b - a) * s); };
  QColor color;
  color.setRgbF(mix(stops[from].redF(), stops[to].redF()), mix(stops[from].greenF(), stops[to].greenF()),
                mix(stops[from].blueF(), stops[to].blueF()));
  return color;
}

QString colorScaleKey(ColorScale scale) {
  switch (scale) {
  case ColorScale::GreenToRed:
    return QStringLiteral("green_to_red");
  case ColorScale::Thermal:
    return QStringLiteral("thermal");
  case ColorScale::Rainbow:
    return QStringLiteral("rainbow");
  case ColorScale::Viridis:
    return QStringLiteral("viridis");
  case ColorScale::BlueToViolet:
    break;
  }
  return QStringLiteral("blue_to_violet");
}

ColorScale colorScaleOf(const QString& key) {
  for (const ColorScale scale : {ColorScale::GreenToRed, ColorScale::Thermal, ColorScale::Rainbow, ColorScale::Viridis}) {
    if (key == colorScaleKey(scale)) {
      return scale;
    }
  }
  return ColorScale::BlueToViolet;
}

QString colorScaleName(ColorScale scale) {
  switch (scale) {
  case ColorScale::GreenToRed:
    return QCoreApplication::translate("Choice", "Traffic Palette");
  case ColorScale::Thermal:
    return QCoreApplication::translate("Choice", "Thermal");
  case ColorScale::Rainbow:
    return QCoreApplication::translate("Choice", "Rainbow Palette");
  case ColorScale::Viridis:
    return QCoreApplication::translate("Choice", "Purple to Yellow Palette");
  case ColorScale::BlueToViolet:
    break;
  }
  return QCoreApplication::translate("Choice", "Blue to Violet");
}

QString barOrientationKey(bool vertical) {
  return vertical ? QStringLiteral("vertical") : QStringLiteral("horizontal");
}

bool isVerticalBar(const QString& key) { return key == QLatin1String("vertical"); }

bool lowIsWorse(const QString& quantity) {
  return quantity == QLatin1String("safety_factor") || quantity.endsWith(QLatin1String("_safety")) ||
         quantity == QLatin1String("life") || quantity == QLatin1String("fatigue_safety_factor") ||
         quantity == QLatin1String("stall_margin");
}

bool peakIsMagnitude(const QString& quantity) {
  static const QStringList quantities = {
      QStringLiteral("displacement_x"), QStringLiteral("displacement_y"), QStringLiteral("displacement_z"),
      QStringLiteral("stress_xx"),      QStringLiteral("stress_yy"),      QStringLiteral("stress_zz"),
      QStringLiteral("stress_xy"),      QStringLiteral("stress_yz"),      QStringLiteral("stress_zx"),
      QStringLiteral("max_principal"),  QStringLiteral("mid_principal"),  QStringLiteral("min_principal")};
  return quantities.contains(quantity);
}

double gridSizeFor(const ResultsMesh& mesh, double unit) {
  double longest = 0.0;
  for (std::size_t axis = 0; axis < 3; ++axis) {
    float low = std::numeric_limits<float>::max();
    float high = std::numeric_limits<float>::lowest();
    for (std::size_t i = axis; i < mesh.points.size(); i += 3) {
      low = std::min(low, mesh.points[i]);
      high = std::max(high, mesh.points[i]);
    }
    longest = std::max(longest, static_cast<double>(high) - static_cast<double>(low));
  }
  const double tenth = longest / (10.0 * unit);
  if (!(tenth > 0.0) || !std::isfinite(tenth)) {
    return 0.0;
  }
  const double power = std::pow(10.0, std::floor(std::log10(tenth)));
  const double share = tenth / power;
  return (share < 1.5 ? 1.0 : share < 3.5 ? 2.0 : share < 7.5 ? 5.0 : 10.0) * power;
}

std::vector<float> vertexNormals(const ResultsMesh& mesh) {
  std::vector<double> sums(mesh.points.size(), 0.0);
  const auto at = [&mesh](int vertex, int axis) {
    return static_cast<double>(mesh.points[static_cast<std::size_t>(vertex) * 3 + static_cast<std::size_t>(axis)]);
  };
  for (std::size_t t = 0; t + 2 < mesh.triangles.size(); t += 3) {
    const int a = mesh.triangles[t];
    const int b = mesh.triangles[t + 1];
    const int c = mesh.triangles[t + 2];
    const double u[3] = {at(b, 0) - at(a, 0), at(b, 1) - at(a, 1), at(b, 2) - at(a, 2)};
    const double v[3] = {at(c, 0) - at(a, 0), at(c, 1) - at(a, 1), at(c, 2) - at(a, 2)};
    // The cross product's length is twice the area: the weight.
    const double n[3] = {u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]};
    for (const int vertex : {a, b, c}) {
      for (std::size_t axis = 0; axis < 3; ++axis) {
        sums[static_cast<std::size_t>(vertex) * 3 + axis] += n[axis];
      }
    }
  }
  std::vector<float> normals(mesh.points.size(), 0.0f);
  for (std::size_t vertex = 0; vertex + 2 < sums.size(); vertex += 3) {
    const double length = std::sqrt(sums[vertex] * sums[vertex] + sums[vertex + 1] * sums[vertex + 1] +
                                    sums[vertex + 2] * sums[vertex + 2]);
    if (length > 0.0) {
      for (std::size_t axis = 0; axis < 3; ++axis) {
        normals[vertex + axis] = static_cast<float>(sums[vertex + axis] / length);
      }
    } else {
      normals[vertex + 2] = 1.0f;
    }
  }
  return normals;
}

std::vector<int> creaseEdges(const ResultsMesh& mesh, double degrees) {
  const std::size_t vertices = mesh.points.size() / 3;
  const auto place = [&mesh](int vertex) {
    const std::size_t k = static_cast<std::size_t>(vertex) * 3;
    return std::array<float, 3>{mesh.points[k], mesh.points[k + 1], mesh.points[k + 2]};
  };
  // Each vertex's first one at the same place.
  std::vector<int> order(vertices);
  std::iota(order.begin(), order.end(), 0);
  std::sort(order.begin(), order.end(), [&place](int a, int b) {
    const std::array<float, 3> first = place(a);
    const std::array<float, 3> second = place(b);
    return first != second ? first < second : a < b;
  });
  std::vector<int> same(vertices);
  for (std::size_t i = 0; i < vertices; ++i) {
    same[static_cast<std::size_t>(order[i])] =
        i > 0 && place(order[i]) == place(order[i - 1]) ? same[static_cast<std::size_t>(order[i - 1])] : order[i];
  }
  // Every triangle's sides with its normal, a side's triangles together.
  struct Side {
    int low = 0;
    int high = 0;
    std::array<double, 3> normal{};
  };
  std::vector<Side> sides;
  sides.reserve(mesh.triangles.size());
  for (std::size_t t = 0; t + 2 < mesh.triangles.size(); t += 3) {
    std::array<int, 3> corners{};
    std::array<std::array<double, 3>, 3> at{};
    for (std::size_t k = 0; k < 3; ++k) {
      corners[k] = same[static_cast<std::size_t>(mesh.triangles[t + k])];
      const std::array<float, 3> point = place(corners[k]);
      for (std::size_t axis = 0; axis < 3; ++axis) {
        at[k][axis] = static_cast<double>(point[axis]);
      }
    }
    const std::array<double, 3> u{at[1][0] - at[0][0], at[1][1] - at[0][1], at[1][2] - at[0][2]};
    const std::array<double, 3> v{at[2][0] - at[0][0], at[2][1] - at[0][1], at[2][2] - at[0][2]};
    std::array<double, 3> normal{u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]};
    const double length = std::sqrt(normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]);
    if (!(length > 0.0)) {
      continue; // no area, no direction
    }
    for (double& part : normal) {
      part /= length;
    }
    for (std::size_t k = 0; k < 3; ++k) {
      Side side;
      side.low = std::min(corners[k], corners[(k + 1) % 3]);
      side.high = std::max(corners[k], corners[(k + 1) % 3]);
      side.normal = normal;
      sides.push_back(side);
    }
  }
  std::sort(sides.begin(), sides.end(),
            [](const Side& a, const Side& b) { return a.low != b.low ? a.low < b.low : a.high < b.high; });
  const double least = std::cos(degrees * 3.14159265358979323846 / 180.0);
  std::vector<int> found;
  for (std::size_t first = 0; first < sides.size();) {
    std::size_t end = first + 1;
    while (end < sides.size() && sides[end].low == sides[first].low && sides[end].high == sides[first].high) {
      ++end;
    }
    bool sharp = end - first != 2; // the surface ends there, or more than two parts of it meet
    if (!sharp) {
      const std::array<double, 3>& a = sides[first].normal;
      const std::array<double, 3>& b = sides[first + 1].normal;
      sharp = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] < least;
    }
    if (sharp) {
      found.push_back(sides[first].low);
      found.push_back(sides[first].high);
    }
    first = end;
  }
  return found;
}

QString cyclesText(double cycles) {
  if (!(cycles >= 1.0) || !std::isfinite(cycles)) {
    return QString::number(cycles, 'g', 3);
  }
  // Rounded to three digits; one under a thousand to whole cycles.
  const double step = std::pow(10.0, std::max(0.0, std::floor(std::log10(cycles) + 1e-12) - 2.0));
  const QString digits = QString::number(std::round(cycles / step) * step, 'f', 0);
  QString text;
  for (qsizetype i = 0; i < digits.size(); ++i) {
    if (i > 0 && (digits.size() - i) % 3 == 0) {
      text += QChar(0x00A0);
    }
    text += digits.at(i);
  }
  return text;
}

QString legendValue(double value, const QString& unit, int digits) {
  if (unit == QLatin1String("cycles")) {
    // The number and its word stay together too, on whichever side of it a
    // language has the word.
    QString text = QCoreApplication::translate("SimulationLegend", "%1 cycles");
    text.replace(QStringLiteral("%1 "), QStringLiteral("%1\u00a0"));
    text.replace(QStringLiteral(" %1"), QStringLiteral("\u00a0%1"));
    return text.arg(cyclesText(value));
  }
  // A frequency or an acceleration in full, never "1.25e+03 Hz" (mitcad#6852).
  if (digits <= 3 && (unit == QLatin1String("Hz") || unit == QLatin1String("g")) && std::abs(value) >= 999.5) {
    return withUnit(QString::number(value, 'f', 0), unit);
  }
  return withUnit(QString::number(value, 'g', digits), unit);
}

LegendText legendText(const ResultsMesh& mesh) {
  LegendText text;
  text.title = mesh.title.isEmpty() ? mesh.quantity : mesh.title;
  text.heading << (mesh.quantityTitle.isEmpty() ? text.title : mesh.quantityTitle);
  if (mesh.unaveraged) {
    //: %1 the shown result and its load case ("Von Mises stress, Service"): each element's own values.
    text.title = QCoreApplication::translate("SimulationLegend", "%1 (unaveraged)").arg(text.title);
    text.heading.first() = QCoreApplication::translate("SimulationLegend", "%1 (unaveraged)").arg(text.heading.first());
  }
  // Red is then the largest value either way, not the largest tension
  // (mitcad#7529).
  if (mesh.byMagnitude()) {
    //: %1 the shown result and its load case ("Displacement Z, Step 15"); its colors do not tell the sign.
    text.title = QCoreApplication::translate("SimulationLegend", "%1 (magnitude)").arg(text.title);
    text.heading.first() = QCoreApplication::translate("SimulationLegend", "%1 (magnitude)").arg(text.heading.first());
  }
  if (!mesh.caseTitle.isEmpty()) {
    text.heading << mesh.caseTitle;
  }
  // The other results beside, on the same range (mitcad#5178).
  if (!mesh.besideStudy.isEmpty()) {
    const QString other =
        mesh.besideStudy == mesh.study || mesh.besideCase.isEmpty()
            ? (mesh.besideCase.isEmpty() ? mesh.besideStudy : mesh.besideCase)
            : QStringLiteral("%1, %2").arg(mesh.besideStudy, mesh.besideCase);
    text.title = QCoreApplication::translate("SimulationLegend", "%1; beside: %2").arg(text.title, other);
    text.heading << QCoreApplication::translate("SimulationLegend", "Beside: %1").arg(other);
  }
  if (!mesh.quantityTitle.isEmpty() && !mesh.study.isEmpty()) {
    text.heading << QCoreApplication::translate("SimulationLegend", "Study: %1").arg(mesh.study);
  }
  text.scene = mesh.scene.legend;
  if (!mesh.setting && mesh.quantity != QLatin1String("element_quality")) {
    text.notice = experimentalLine();
  }
  if (!mesh.hasScale()) {
    // Arrows alone (mitcad#6075): no scale, only what they are.
    text.title = mesh.scene.title.isEmpty() ? text.title : mesh.scene.title;
    if (!mesh.current) {
      text.footer = QCoreApplication::translate("SimulationLegend", "Out of date: the design changed");
    }
    return text;
  }
  text.low = mesh.valueText(mesh.colorMin());
  text.high = mesh.valueText(mesh.colorMax());
  // A range that three digits write as one value (1000 to 1000.2): more of
  // them, as many as the values, which are floats, have.
  for (int digits = 4; digits <= 7 && text.low == text.high && mesh.colorMax() > mesh.colorMin(); ++digits) {
    text.low = mesh.valueText(mesh.colorMin(), digits);
    text.high = mesh.valueText(mesh.colorMax(), digits);
  }
  // Another palette than the usual one (mitcad#6728): the bar shows it, a
  // report's words name it.
  if (mesh.colorScale != ColorScale::BlueToViolet) {
    text.palette = colorScaleName(mesh.colorScale);
    if (mesh.reversed()) {
      //: %1 a palette ("Traffic Palette") that runs the other way: red at the lowest value.
      text.palette = QCoreApplication::translate("SimulationLegend", "%1 (reversed)").arg(text.palette);
    }
  }
  if (mesh.rigid) {
    // A flow study's bodies do not deform (mitcad#6074).
    if (!mesh.current) {
      text.footer = QCoreApplication::translate("SimulationLegend", "Out of date: the design changed");
    }
    return text;
  }
  text.footer = mesh.scale > 0.0
                    ? QCoreApplication::translate("SimulationLegend", "Deformation \u00d7%1")
                          .arg(QString::number(mesh.scale, 'g', 3))
                    : QCoreApplication::translate("SimulationLegend", "Undeformed");
  // A fixed range and bands (mitcad#5178).
  if (mesh.fixedRange) {
    text.footer += QCoreApplication::translate("SimulationLegend", "; fixed range");
  }
  if (mesh.bands >= 2) {
    text.footer += QCoreApplication::translate("SimulationLegend", "; %1 bands").arg(mesh.bands);
  }
  if (mesh.withoutValue) {
    text.footer += QCoreApplication::translate("SimulationLegend", "; gray: not known");
  }
  for (const QString& hidden : mesh.hiddenTexts()) {
    text.footer += QStringLiteral("; ") + hidden;
  }
  if (!mesh.note.isEmpty()) {
    text.footer += QStringLiteral("; ") + mesh.note;
  }
  if (mesh.soFar > 0.0) {
    const double percent = std::round(mesh.soFar * 10000.0) / 100.0;
    //: %1 a share with its percent sign ("30 %").
    text.footer += QCoreApplication::translate("SimulationLegend", "; load %1 of the full load, still solving")
                       .arg(withUnit(QString::number(percent, 'g', 6), QStringLiteral("%")));
  }
  if (!mesh.current) {
    text.footer += QCoreApplication::translate("SimulationLegend", "; out of date: the design changed");
  }
  // Another load case of the same study is out of date with it.
  if (!mesh.besideCurrent && mesh.besideStudy != mesh.study) {
    text.footer +=
        QCoreApplication::translate("SimulationLegend", "; %1 out of date: the design changed").arg(mesh.besideStudy);
  }
  text.zones = infillZoneLines(mesh.zones);
  return text;
}

// The palette's name as the captions and the log have it; empty for the usual.
static QString paletteWords(const LegendText& text) {
  //: %1 the name of the colors the values are drawn in ("Traffic Palette").
  return text.palette.isEmpty() ? QString()
                                : QCoreApplication::translate("SimulationLegend", "palette: %1").arg(text.palette);
}

QString legendLog(const LegendText& text) {
  // A flow study's: its scale without a deformation, its scene's lines.
  if (!text.scene.isEmpty() || text.footer.isEmpty() || text.low.isEmpty()) {
    QStringList parts;
    if (!text.low.isEmpty()) {
      parts << QStringLiteral("%1 to %2").arg(text.low, text.high);
    }
    if (!text.footer.isEmpty()) {
      parts << text.footer;
    }
    if (!text.palette.isEmpty()) {
      parts << paletteWords(text);
    }
    parts << text.scene;
    return loggedText(QStringLiteral("Simulation legend: %1: %2").arg(text.title, parts.join(QStringLiteral("; "))));
  }
  QString line = QStringLiteral("Simulation legend: %1: %2 to %3; %4").arg(text.title, text.low, text.high, text.footer);
  if (!text.palette.isEmpty()) {
    line += QStringLiteral("; ") + paletteWords(text);
  }
  // The values and the zones' lines keep "15 %" together on the screen
  // (withUnit); a log line has ordinary spaces.
  return loggedText(text.zones.isEmpty() ? line
                                         : line + QStringLiteral("; zones ") + text.zones.join(QStringLiteral(", ")));
}

QString legendWords(const LegendText& text) {
  if (!text.scene.isEmpty() || text.footer.isEmpty() || text.low.isEmpty()) {
    QStringList parts;
    if (!text.low.isEmpty()) {
      parts << QCoreApplication::translate("SimulationLegend", "%1 to %2").arg(text.low, text.high);
    }
    if (!text.footer.isEmpty()) {
      parts << text.footer;
    }
    if (!text.palette.isEmpty()) {
      parts << paletteWords(text);
    }
    parts << text.scene;
    return parts.join(QStringLiteral("; "));
  }
  QString words =
      QCoreApplication::translate("SimulationLegend", "%1 to %2; %3").arg(text.low, text.high, text.footer);
  if (!text.palette.isEmpty()) {
    words += QStringLiteral("; ") + paletteWords(text);
  }
  return text.zones.isEmpty() ? words : words + QStringLiteral("; ") + text.zones.join(QStringLiteral(", "));
}

} // namespace mitcad::simulate
