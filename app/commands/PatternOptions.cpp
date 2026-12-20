// SPDX-License-Identifier: MIT
#include "PatternOptions.hpp"

#include "../framework/Command.hpp"

#include <algorithm>

#include <QJsonValue>
#include <QList>
#include <QObject>
#include <QRegularExpression>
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

// A direction's (or a circular or path pattern's own) increments in words
// (mitcad#5440): ", distance step -2.5 mm, size per step 90 %, 1 parameter
// step"; empty without any, so the words stay as they were.
QString incrementWords(const QJsonObject& holder, const QString& distanceKey, const QString& distanceName) {
  QString words;
  const QJsonValue step = holder.value(distanceKey);
  if (!step.isUndefined() && !step.isNull()) {
    words += QStringLiteral(", %1 %2").arg(distanceName, valueText(step));
  }
  const QJsonValue size = holder.value(QStringLiteral("size_step"));
  if (!size.isUndefined() && !size.isNull()) {
    words += QStringLiteral(", size per step %1 %").arg(valueText(size));
  }
  const auto params = holder.value(QStringLiteral("param_steps")).toArray().size();
  if (params == 1) {
    words += QStringLiteral(", 1 parameter step");
  } else if (params > 1) {
    words += QStringLiteral(", %1 parameter steps").arg(params);
  }
  return words;
}

QString distanceStepWords(const QJsonObject& holder) {
  return incrementWords(holder, QStringLiteral("distance_step"), QStringLiteral("distance step"));
}

QString angleStepWords(const QJsonObject& holder) {
  return incrementWords(holder, QStringLiteral("angle_step"), QStringLiteral("angle step"));
}

// The copies placed by hand of a rectangular or circular pattern (mitcad#5440):
// "; 2 copies placed by hand"; empty without.
QString overrideWords(const QJsonObject& def) {
  const auto count = def.value(QStringLiteral("overrides")).toArray().size();
  if (count == 0) {
    return QString();
  }
  return count == 1 ? QStringLiteral("; 1 copy placed by hand")
                    : QStringLiteral("; %1 copies placed by hand").arg(count);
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
      directions << QStringLiteral("direction %1 %2, quantity %3, %4%5")
                        .arg(suffix, directionWords(direction),
                             valueText(direction.value(QStringLiteral("quantity"))),
                             directionLengthWords(def, direction), distanceStepWords(direction));
    }
    // Two runs from the original (mitcad#3209).
    if (layoutOf(def) == twoSidedLayout()) {
      directions << QStringLiteral("two sides");
    }
    // A Boundary (mitcad#5440).
    if (def.contains(QStringLiteral("boundary"))) {
      directions << QStringLiteral("inside a boundary");
    }
    // Scale Across the Pattern Only (mitcad#5710).
    if (scalesAcrossPatternOnly(def)) {
      directions << QStringLiteral("sized across the pattern only");
    }
    return directions.join(QStringLiteral("; ")) + overrideWords(def);
  }
  if (type == QStringLiteral("circular_pattern")) {
    const QString first = QStringLiteral("%1, quantity %2, angle %3%4")
                              .arg(directionWords(def), valueText(def.value(QStringLiteral("quantity"))),
                                   valueText(def.value(QStringLiteral("angle"))), angleStepWords(def));
    // The second axis (mitcad#1588) as the first: "; axis 2 …".
    const QJsonObject axis2 = def.value(QStringLiteral("axis2")).toObject();
    if (axis2.isEmpty()) {
      return first + overrideWords(def);
    }
    return QStringLiteral("%1; axis 2 %2, quantity %3, angle %4%5%6")
        .arg(first, directionWords(axis2), valueText(axis2.value(QStringLiteral("quantity"))),
             valueText(axis2.value(QStringLiteral("angle"))), angleStepWords(axis2), overrideWords(def));
  }
  if (type == QStringLiteral("path_pattern")) {
    return QStringLiteral("%1, quantity %2, %3 %4%5%6")
        .arg(directionWords(def), valueText(def.value(QStringLiteral("quantity"))), distanceTypeOf(def),
             valueText(def.value(QStringLiteral("distance"))),
             def.value(QStringLiteral("flip")).toBool() ? QStringLiteral(", flipped") : QString(),
             distanceStepWords(def));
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

InputDef patternOperationInput(const QString& tooltip) {
  return choiceInput(QStringLiteral("operation"), QObject::tr("Operation"),
                     {{newBodyOperation(), QStringLiteral("New Body")}, {joinOperation(), QStringLiteral("Join")}},
                     newBodyOperation())
      .withTooltip(tooltip)
      .withVisible([](const CommandState& state) {
        return state.choice(QStringLiteral("object_type")) == QStringLiteral("bodies");
      });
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

bool isDefaultStep(const QString& expression, double value, double defaultValue) {
  // A number with an optional unit ("0 mm", "100", "-0.0 in"): nothing that
  // could change later.
  static const QRegularExpression literal(QStringLiteral("^[-+]?[0-9]*[.,]?[0-9]+\\s*[A-Za-z%\"']*$"));
  const QString text = expression.trimmed();
  if (text.isEmpty()) {
    return true;
  }
  return literal.match(text).hasMatch() && value == defaultValue;
}

namespace {

// The positions along a direction (the model's `positions`): 0 … q − 1, or
// symmetric 0 … q − 1 − ⌊q / 2⌋, then −1 … −⌊q / 2⌋.
QVector<int> positionsOf(int quantity, bool symmetric) {
  QVector<int> out;
  if (symmetric && quantity > 1) {
    const int before = quantity / 2;
    const int after = quantity - 1 - before;
    for (int i = 0; i <= after; ++i) {
      out.append(i);
    }
    for (int i = 1; i <= before; ++i) {
      out.append(-i);
    }
  } else {
    for (int i = 0; i < quantity; ++i) {
      out.append(i);
    }
  }
  return out;
}

QJsonArray trimmedCell(QVector<int> steps) {
  while (!steps.isEmpty() && steps.last() == 0) {
    steps.removeLast();
  }
  QJsonArray cell;
  for (const int step : steps) {
    cell.append(step);
  }
  return cell;
}

} // namespace

QJsonArray elementCell(int element, const QVector<int>& quantities, const QVector<bool>& symmetric, bool twoSided) {
  if (element <= 0 || quantities.isEmpty()) {
    return QJsonArray();
  }
  QVector<QVector<int>> along;
  for (int d = 0; d < quantities.size(); ++d) {
    along.append(positionsOf(std::max(quantities[d], 1), d < symmetric.size() && symmetric[d]));
  }
  if (twoSided && along.size() >= 2) {
    if (element < along[0].size()) {
      return trimmedCell({along[0][element]});
    }
    const int j = element - along[0].size() + 1;
    return j < along[1].size() ? trimmedCell({0, along[1][j]}) : QJsonArray();
  }
  QVector<int> steps;
  int rest = element;
  for (const QVector<int>& positions : along) {
    steps.append(positions[rest % positions.size()]);
    rest /= positions.size();
  }
  return rest > 0 ? QJsonArray() : trimmedCell(steps);
}

QString cellText(const QJsonArray& cell) {
  QStringList parts;
  for (const QJsonValue& step : cell) {
    parts << QString::number(step.toInt());
  }
  return parts.join(QStringLiteral(", "));
}

QJsonArray cellOf(const QString& text) {
  QVector<int> steps;
  for (const QString& part : text.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
    bool ok = false;
    const int step = part.trimmed().toInt(&ok);
    if (!ok) {
      return QJsonArray();
    }
    steps.append(step);
  }
  return trimmedCell(steps);
}

QString toggledNumbers(const QString& text, int element) {
  QList<int> numbers;
  for (const QString& part : text.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
    bool ok = false;
    const int number = part.trimmed().toInt(&ok);
    if (ok && !numbers.contains(number)) {
      numbers.append(number);
    }
  }
  if (numbers.contains(element)) {
    numbers.removeAll(element);
  } else {
    numbers.append(element);
  }
  std::sort(numbers.begin(), numbers.end());
  QStringList texts;
  for (const int number : numbers) {
    texts << QString::number(number);
  }
  return texts.join(QStringLiteral(", "));
}

bool scalesAcrossPatternOnly(const QJsonObject& def) {
  return def.value(QStringLiteral("size_step_mode")).toString() == QStringLiteral("in_plane");
}

void setSizeStepMode(QJsonObject& def, bool inPlane) {
  if (inPlane) {
    def.insert(QStringLiteral("size_step_mode"), QStringLiteral("in_plane"));
  } else {
    def.remove(QStringLiteral("size_step_mode"));
  }
}

} // namespace mitcad::cmd
