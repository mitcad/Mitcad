// SPDX-License-Identifier: MIT
// The Results panel's note on the shown range: see ResultsRangeNote.hpp.
#include "ResultsRangeNote.hpp"

#include <QCoreApplication>
#include <QStringList>

#include "SimulationResults.hpp"

namespace mitcad::simulate {
namespace {

// The range on the bodies as they are (temperatures and heat fluxes,
// mitcad#3277, and a deformation of None).
QString rangeLine(const ResultsMesh& mesh, const QString& low, const QString& high) {
  switch (mesh.colorScale) {
  case ColorScale::BlueToViolet:
    break;
  case ColorScale::GreenToRed:
    if (mesh.reversed()) { // mitcad#6725
      //: %1 the lowest value, %2 the highest, both with their unit ("61.8 MPa").
      return QCoreApplication::translate("SimulationLegend", "Lowest %1 (red) to highest %2 (green)").arg(low, high);
    }
    //: %1 the lowest value, %2 the highest, both with their unit ("61.8 MPa").
    return QCoreApplication::translate("SimulationLegend", "Lowest %1 (green) to highest %2 (red)").arg(low, high);
  case ColorScale::Thermal:
    //: %1 the lowest value, %2 the highest, both with their unit ("61.8 MPa").
    return QCoreApplication::translate("SimulationLegend", "Lowest %1 (dark) to highest %2 (bright)").arg(low, high);
  case ColorScale::Rainbow: // mitcad#7830
    //: %1 the lowest value, %2 the highest, both with their unit ("61.8 MPa").
    return QCoreApplication::translate("SimulationLegend", "Lowest %1 (blue) to highest %2 (red)").arg(low, high);
  case ColorScale::Viridis:
    //: %1 the lowest value, %2 the highest, both with their unit ("61.8 MPa").
    return QCoreApplication::translate("SimulationLegend", "Lowest %1 (purple) to highest %2 (yellow)").arg(low, high);
  }
  //: %1 the lowest value, %2 the highest, both with their unit ("61.8 MPa").
  return QCoreApplication::translate("SimulationLegend", "Lowest %1 (blue) to highest %2 (violet)").arg(low, high);
}

// The same on the deformed bodies, `times` the deformation's scale.
QString deformedRangeLine(const ResultsMesh& mesh, const QString& low, const QString& high, const QString& times) {
  switch (mesh.colorScale) {
  case ColorScale::BlueToViolet:
    break;
  case ColorScale::GreenToRed:
    if (mesh.reversed()) { // mitcad#6725
      //: %1 the lowest value, %2 the highest, both with their unit ("61.8 MPa"), %3 the deformation's scale ("12.5").
      return QCoreApplication::translate("SimulationLegend",
                                         "Lowest %1 (red) to highest %2 (green); deformation ×%3")
          .arg(low, high, times);
    }
    //: %1 the lowest value, %2 the highest, both with their unit ("61.8 MPa"), %3 the deformation's scale ("12.5").
    return QCoreApplication::translate("SimulationLegend", "Lowest %1 (green) to highest %2 (red); deformation ×%3")
        .arg(low, high, times);
  case ColorScale::Thermal:
    //: %1 the lowest value, %2 the highest, both with their unit ("61.8 MPa"), %3 the deformation's scale ("12.5").
    return QCoreApplication::translate("SimulationLegend", "Lowest %1 (dark) to highest %2 (bright); deformation ×%3")
        .arg(low, high, times);
  case ColorScale::Rainbow: // mitcad#7830
    //: %1 the lowest value, %2 the highest, both with their unit ("61.8 MPa"), %3 the deformation's scale ("12.5").
    return QCoreApplication::translate("SimulationLegend", "Lowest %1 (blue) to highest %2 (red); deformation ×%3")
        .arg(low, high, times);
  case ColorScale::Viridis:
    //: %1 the lowest value, %2 the highest, both with their unit ("61.8 MPa"), %3 the deformation's scale ("12.5").
    return QCoreApplication::translate("SimulationLegend",
                                       "Lowest %1 (purple) to highest %2 (yellow); deformation ×%3")
        .arg(low, high, times);
  }
  //: %1 the lowest value, %2 the highest, both with their unit ("61.8 MPa"), %3 the deformation's scale ("12.5").
  return QCoreApplication::translate("SimulationLegend", "Lowest %1 (blue) to highest %2 (violet); deformation ×%3")
      .arg(low, high, times);
}

// Colors by the values' magnitudes (mitcad#7529): what they span, then the
// lowest and the highest value with their signs.
QString magnitudeLines(const ResultsMesh& mesh, const QString& low, const QString& high) {
  const QString from = mesh.valueText(mesh.colorMin());
  const QString to = mesh.valueText(mesh.colorMax());
  QString colors;
  if (!(mesh.colorMax() > 0.0)) {
    //: %1 zero with its unit ("0 mm").
    colors = QCoreApplication::translate("SimulationLegend", "Every value is %1 (green)").arg(to);
  } else if (mesh.scale > 0.0) {
    //: %1 the smallest magnitude, %2 the largest, both with their unit ("0.75 mm"), %3 the deformation's scale ("12.5").
    colors = QCoreApplication::translate("SimulationLegend", "Magnitude %1 (green) to %2 (red); deformation ×%3")
                 .arg(from, to, QString::number(mesh.scale, 'g', 3));
  } else {
    //: %1 the smallest magnitude, %2 the largest, both with their unit ("0.75 mm").
    colors = QCoreApplication::translate("SimulationLegend", "Magnitude %1 (green) to %2 (red)").arg(from, to);
  }
  //: %1 the lowest value, %2 the highest, both with their sign and unit ("-0.75 mm").
  return colors + QLatin1Char('\n') +
         QCoreApplication::translate("SimulationLegend", "Lowest value %1, highest %2").arg(low, high);
}

// What the colors do not reach: a value inside the bodies, or one a section
// leaves out. Empty when everything is shown.
QString hiddenLine(const ResultsMesh& mesh) {
  QString low;
  QString high;
  for (const ResultsMarker& marker : mesh.markers) {
    if (marker.kind == ResultsMarker::Kind::HiddenLowest) {
      low = mesh.valueText(marker.value);
    } else if (marker.kind == ResultsMarker::Kind::HiddenHighest) {
      high = mesh.valueText(marker.value);
    }
  }
  const bool section = mesh.cutTriangles > 0;
  if (!low.isEmpty() && !high.isEmpty()) {
    if (section) {
      //: %1 the lowest value, %2 the highest, both with their unit ("70 MPa").
      return QCoreApplication::translate("SimulationLegend",
                                         "The section does not show the lowest value, %1, or the highest, %2. "
                                         "Move it to see them.")
          .arg(low, high);
    }
    //: %1 the lowest value, %2 the highest, both with their unit ("70 MPa"). Section is the panel's check.
    return QCoreApplication::translate("SimulationLegend",
                                       "The surface does not show the lowest value inside, %1, or the highest, %2. "
                                       "Turn on Section to see them.")
        .arg(low, high);
  }
  if (!low.isEmpty()) {
    if (section) {
      //: %1 the value with its unit ("20 °C").
      return QCoreApplication::translate("SimulationLegend",
                                         "The section does not show the lowest value, %1. Move it to see the value.")
          .arg(low);
    }
    //: %1 the value with its unit ("20 °C"). Section is the panel's check.
    return QCoreApplication::translate("SimulationLegend",
                                       "The surface does not show the lowest value inside, %1. Turn on Section to see it.")
        .arg(low);
  }
  if (!high.isEmpty()) {
    if (section) {
      //: %1 the value with its unit ("70 MPa").
      return QCoreApplication::translate("SimulationLegend",
                                         "The section does not show the highest value, %1. Move it to see the value.")
          .arg(high);
    }
    //: %1 the value with its unit ("70 MPa"). Section is the panel's check.
    return QCoreApplication::translate("SimulationLegend",
                                       "The surface does not show the highest value inside, %1. Turn on Section to see it.")
        .arg(high);
  }
  return QString();
}

} // namespace

QString resultsRangeNote(const ResultsMesh& mesh, bool current) {
  const QString low = legendValue(mesh.min, mesh.unit);
  const QString high = legendValue(mesh.max, mesh.unit);
  QStringList lines;
  lines << (mesh.byMagnitude() ? magnitudeLines(mesh, low, high)
            : mesh.scale > 0.0 ? deformedRangeLine(mesh, low, high, QString::number(mesh.scale, 'g', 3))
                               : rangeLine(mesh, low, high));
  if (!current) {
    // The legend's own words where its last line says nothing else.
    lines << QCoreApplication::translate("SimulationLegend", "Out of date: the design changed");
  }
  if (const QString hidden = hiddenLine(mesh); !hidden.isEmpty()) {
    lines << hidden;
  }
  return lines.join(QLatin1Char('\n'));
}

} // namespace mitcad::simulate
