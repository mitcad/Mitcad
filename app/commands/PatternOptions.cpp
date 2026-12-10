// SPDX-License-Identifier: MIT
#include "PatternOptions.hpp"

#include "../framework/Command.hpp"

#include <QJsonValue>
#include <QObject>
#include <QStringList>

namespace mitcad::cmd {
namespace {

// A count, distance or angle of a definition: a number, or the expression
// or parameter name the panel wrote.
QString valueText(const QJsonValue& value) {
  return value.isDouble() ? QString::number(value.toDouble(), 'g', 10) : value.toString();
}

QString directionWords(const QJsonObject& holder) {
  return directionTypeOf(holder) == symmetricDirection() ? QStringLiteral("symmetric")
                                                         : QStringLiteral("one direction");
}

QString distanceTypeOf(const QJsonObject& def) {
  const QString type = def.value(QStringLiteral("distance_type")).toString();
  return type == QStringLiteral("extent") ? type : QStringLiteral("spacing");
}

// A rectangular pattern direction's length in words: "spacing 20 mm",
// "extent 40 mm", or for To Object (mitcad#3316) "to object" with its
// offset when it has one.
QString directionLengthWords(const QJsonObject& def, const QJsonObject& direction) {
  if (def.value(QStringLiteral("distance_type")).toString() == toObjectDistance()) {
    const QJsonValue offset = direction.value(QStringLiteral("offset"));
    return offset.isUndefined() || offset.isNull()
               ? QStringLiteral("to object")
               : QStringLiteral("to object, offset %1").arg(valueText(offset));
  }
  return QStringLiteral("%1 %2").arg(distanceTypeOf(def), valueText(direction.value(QStringLiteral("distance"))));
}

} // namespace

QString toObjectDistance() { return QStringLiteral("to_object"); }

QString oneDirection() { return QStringLiteral("one"); }

QString symmetricDirection() { return QStringLiteral("symmetric"); }

QString directionTypeOf(const QJsonObject& holder) {
  return holder.value(QStringLiteral("symmetric")).toBool() ? symmetricDirection() : oneDirection();
}

void setDirectionType(QJsonObject& holder, const QString& type) {
  if (type == symmetricDirection()) {
    holder.insert(QStringLiteral("symmetric"), true);
  } else {
    holder.remove(QStringLiteral("symmetric"));
  }
}

bool flipApplies(const QString& directionType, bool flip) { return flip && directionType != symmetricDirection(); }

QString lengthLabel(const QString& distanceType, const QString& suffix) {
  // A sketch Rectangular Pattern's Fit to Extent (mitcad#3957) has an
  // extent too.
  const bool extent = distanceType == QStringLiteral("extent") || distanceType == QStringLiteral("fit");
  const QString name = extent ? QObject::tr("Extent") : QObject::tr("Spacing");
  return suffix.isEmpty() ? name : QStringLiteral("%1 %2").arg(name, suffix);
}

QString lengthDragHint(const QString& distanceType, const QString& suffix) {
  // The row the arrow drags, as the panel labels it (mitcad#4021).
  return QObject::tr("Drag: the %1 follows in steps of the grid (Shift or Alt: freely).")
      .arg(lengthLabel(distanceType, suffix));
}

QString patternOptionsText(const QJsonObject& def) {
  const QString type = def.value(QStringLiteral("type")).toString();
  if (type == QStringLiteral("rectangular_pattern")) {
    QStringList directions;
    for (const char* n : {"1", "2", "3"}) {
      const QString suffix = QString::fromLatin1(n);
      const QJsonObject direction = def.value(QStringLiteral("direction") + suffix).toObject();
      if (direction.isEmpty()) {
        continue;
      }
      directions << QStringLiteral("direction %1 %2, quantity %3, %4")
                        .arg(suffix, directionWords(direction),
                             valueText(direction.value(QStringLiteral("quantity"))),
                             directionLengthWords(def, direction));
    }
    // Two runs from the original (mitcad#3209).
    if (layoutOf(def) == twoSidedLayout()) {
      directions << QStringLiteral("two sides");
    }
    return directions.join(QStringLiteral("; "));
  }
  if (type == QStringLiteral("circular_pattern")) {
    const QString first = QStringLiteral("%1, quantity %2, angle %3")
                              .arg(directionWords(def), valueText(def.value(QStringLiteral("quantity"))),
                                   valueText(def.value(QStringLiteral("angle"))));
    // The second axis (mitcad#1588) as the first: "; axis 2 …".
    const QJsonObject axis2 = def.value(QStringLiteral("axis2")).toObject();
    if (axis2.isEmpty()) {
      return first;
    }
    return QStringLiteral("%1; axis 2 %2, quantity %3, angle %4")
        .arg(first, directionWords(axis2), valueText(axis2.value(QStringLiteral("quantity"))),
             valueText(axis2.value(QStringLiteral("angle"))));
  }
  if (type == QStringLiteral("path_pattern")) {
    return QStringLiteral("%1, quantity %2, %3 %4%5")
        .arg(directionWords(def), valueText(def.value(QStringLiteral("quantity"))), distanceTypeOf(def),
             valueText(def.value(QStringLiteral("distance"))),
             def.value(QStringLiteral("flip")).toBool() ? QStringLiteral(", flipped") : QString());
  }
  return QString();
}

void choosePreselectedPatternType(CommandState& state) {
  if (state.items(QStringLiteral("bodies")).isEmpty() && !state.items(QStringLiteral("features")).isEmpty()) {
    state.setChoice(QStringLiteral("object_type"), QStringLiteral("features"));
  } else if (state.items(QStringLiteral("bodies")).isEmpty() && !state.items(QStringLiteral("components")).isEmpty()) {
    // An occurrence picked in the browser (mitcad#3111).
    state.setChoice(QStringLiteral("object_type"), QStringLiteral("components"));
  }
}

QString newBodyOperation() { return QStringLiteral("new_body"); }

QString joinOperation() { return QStringLiteral("join"); }

QString patternOperationOf(const QJsonObject& def) {
  return def.value(QStringLiteral("combine")).toBool() ? joinOperation() : newBodyOperation();
}

void setPatternOperation(QJsonObject& def, const QString& objectType, const QString& operation) {
  if (objectType == QStringLiteral("bodies") && operation == joinOperation()) {
    def.insert(QStringLiteral("combine"), true);
  } else {
    def.remove(QStringLiteral("combine"));
  }
}

void loadCellNames(const QJsonObject& feature, CommandState& state) {
  state.setChecked(QStringLiteral("element_names"), !feature.value(QStringLiteral("cell_names")).toBool());
}

void setCellNames(QJsonObject& def, const QString& objectType, const CommandState& state) {
  // (Copies of components are occurrences, keyed by their steps, mitcad#3111.)
  if (objectType != QStringLiteral("bodies") && objectType != QStringLiteral("components") &&
      !state.checked(QStringLiteral("element_names"))) {
    def.insert(QStringLiteral("cell_names"), true);
  } else {
    def.remove(QStringLiteral("cell_names"));
  }
}

QString gridLayout() { return QStringLiteral("grid"); }

QString twoSidedLayout() { return QStringLiteral("two_sided"); }

QString layoutOf(const QJsonObject& def) {
  return def.value(QStringLiteral("layout")).toString() == twoSidedLayout() ? twoSidedLayout() : gridLayout();
}

void setLayout(QJsonObject& def, const QString& layout) {
  if (layout == twoSidedLayout()) {
    def.insert(QStringLiteral("layout"), twoSidedLayout());
  } else {
    def.remove(QStringLiteral("layout"));
  }
}

QString directionTypeIn(const QString& layout, const QString& directionType) {
  return layout == twoSidedLayout() ? oneDirection() : directionType;
}

} // namespace mitcad::cmd
