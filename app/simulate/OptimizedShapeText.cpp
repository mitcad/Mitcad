// SPDX-License-Identifier: MIT
// A topology study's shape and iterations in words: see OptimizedShapeText.hpp.
#include "OptimizedShapeText.hpp"

#include "SimulationUnits.hpp"

#include <cmath>

#include <QCoreApplication>

namespace mitcad::simulate {

namespace {

// That holes or gaps of the bodies thinner than a voxel are lost on the
// voxels (mitcad#6634); empty otherwise.
QString filledLine(const QJsonObject& topology) {
  const QJsonObject space = topology.value(QStringLiteral("design_space")).toObject();
  if (space.value(QStringLiteral("filled_faces")).toInt() == 0) {
    return {};
  }
  return QCoreApplication::translate("SimulationTopology",
                                     "The bodies have holes or gaps thinner than a voxel, and the shape fills them. "
                                     "Choose a smaller Voxel Size, or cut them again into the shape.");
}

// The flat wall whose thickness the voxels change the most, as they are a
// whole number of voxels thick (mitcad#6634); empty when none is more than 5 %
// off.
QString wallLine(const QJsonObject& topology, const Units& units) {
  const QJsonObject space = topology.value(QStringLiteral("design_space")).toObject();
  const QJsonObject wall = space.value(QStringLiteral("wall")).toObject();
  const double thickness = wall.value(QStringLiteral("thickness")).toDouble();
  if (thickness <= 0.0) {
    return {};
  }
  const auto length = [&units](double mm) {
    return withUnit(threeDigits(toShown(mm, units.length)), units.length.name);
  };
  const double onVoxels = wall.value(QStringLiteral("on_voxels")).toDouble();
  if (onVoxels <= 0.0) {
    //: %1 a wall's thickness with its unit ("0.8 mm").
    return QCoreApplication::translate("SimulationTopology",
                                       "A wall %1 thick is lost between the voxels. Choose a smaller Voxel Size.")
        .arg(length(thickness));
  }
  return (onVoxels > thickness
              //: %1 a wall's thickness and %2 its thickness on the voxels, both with their unit ("5 mm", "6 mm").
              ? QCoreApplication::translate("SimulationTopology",
                                            "A wall %1 thick counts as %2, so it comes out too stiff in bending. "
                                            "Choose a Voxel Size that divides the walls evenly.")
              //: %1 a wall's thickness and %2 its thickness on the voxels, both with their unit ("5 mm", "4 mm").
              : QCoreApplication::translate("SimulationTopology",
                                            "A wall %1 thick counts as %2, so it comes out too soft in bending. "
                                            "Choose a Voxel Size that divides the walls evenly."))
      .arg(length(thickness), length(onVoxels));
}

// The flattest overhang the voxels hold when that is not the angle asked;
// empty otherwise. A voxel rests on the voxels of one layer below, so only
// some angles can be held.
QString overhangLine(const QJsonObject& topology) {
  const QJsonObject overhang = topology.value(QStringLiteral("overhang")).toObject();
  const double asked = overhang.value(QStringLiteral("asked")).toDouble();
  const double held = overhang.value(QStringLiteral("held")).toDouble();
  if (overhang.isEmpty() || std::abs(held - asked) <= 0.5) {
    return {};
  }
  const auto angle = [](double degrees) { return QString::number(degrees, 'f', 0) + QStringLiteral("°"); };
  if (held > 89.5) {
    //: %1 the Overhang Angle asked, with its degree sign ("50°").
    return QCoreApplication::translate("SimulationTopology",
                                       "The shape has only vertical walls: on voxels, an Overhang Angle of %1 allows "
                                       "no overhang.")
        .arg(angle(asked));
  }
  //: %1 the flattest overhang and %2 the Overhang Angle asked, both with their degree sign ("45°").
  return QCoreApplication::translate("SimulationTopology",
                                     "The shape's overhangs are %1 or steeper instead of the Overhang Angle of %2, "
                                     "as the voxels hold only some angles.")
      .arg(angle(held), angle(asked));
}

} // namespace

QString topologyShapeTitle(int iteration) {
  if (iteration <= 0) {
    return QCoreApplication::translate("SimulationTopology", "Optimized shape");
  }
  return QCoreApplication::translate("SimulationTopology", "Optimized shape, iteration %1").arg(iteration);
}

QString topologyHistoryLine(int iteration, const QString& compliance, const QString& volume) {
  //: %1 the iteration's number, %2 the compliance with its unit ("1230 N·mm"), %3 the volume with its percent sign ("35.2 %").
  return QCoreApplication::translate("SimulationTopology", "%1: compliance %2, volume %3")
      .arg(QString::number(iteration), compliance, volume);
}

QString topologyStressHistoryLine(int iteration, const QString& compliance, const QString& volume,
                                  const QString& stress, const QString& limit) {
  //: %1 the iteration's number, %2 the compliance with its unit ("1230 N·mm"), %3 the volume with its percent sign ("35.2 %"), %4 the largest stress and %5 its limit, both with their unit ("118 MPa").
  return QCoreApplication::translate("SimulationTopology", "%1: compliance %2, volume %3, stress %4 of %5")
      .arg(QString::number(iteration), compliance, volume, stress, limit);
}

QStringList topologyVoxelLines(const QJsonObject& topology, const Units& units) {
  QStringList lines;
  for (const QString& line : {wallLine(topology, units), filledLine(topology), overhangLine(topology)}) {
    if (!line.isEmpty()) {
      lines << line;
    }
  }
  return lines;
}

} // namespace mitcad::simulate
