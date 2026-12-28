// SPDX-License-Identifier: MIT
#include "CamPatterns.hpp"

#include <algorithm>
#include <cmath>

#include <QCoreApplication>
#include <QRegularExpression>
#include <QStringList>

#include "../framework/LengthUnits.hpp"

namespace mitcad::cam {
namespace {

QString tr(const char* text) { return QCoreApplication::translate("mitcad::cam", text); }

// A length as the tooltip shows it: in mm at most 3 decimals, no trailing
// zeros; in another unit as the fields show it.
QString spacingText(double value, const QString& unit) {
  if (!millimetreUnit(unit)) {
    return fieldLengthInUnit(value, unit);
  }
  QString text = QString::number(value, 'f', 3);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return QStringLiteral("%1 mm").arg(text);
}

// The keys a pattern keeps in the design (core/model/src/cam/pattern.rs's
// CamPattern): the rest of a cam_setups row is worked out.
const char* const kStored[] = {"name", "operations", "kind", "order", "skipped", "suppressed", "work_offsets"};

QJsonObject stored(const QJsonObject& row) {
  QJsonObject out;
  for (const char* key : kStored) {
    const QString name = QString::fromLatin1(key);
    if (row.contains(name)) {
      out.insert(name, row.value(name));
    }
  }
  return out;
}

QJsonArray storedPatterns(const QJsonObject& setup) {
  QJsonArray out;
  for (const QJsonValue& row : setup.value(QStringLiteral("patterns")).toArray()) {
    out.append(stored(row.toObject()));
  }
  return out;
}

bool near(double a, double b) { return std::abs(a - b) < 1e-9; }

// How many copies along the pattern's `which` direction, as it comes to
// now; without that, as it is asked for.
QString quantityWords(const QJsonObject& pattern, const char* key, int which) {
  const QJsonArray counts = pattern.value(QStringLiteral("counts")).toArray();
  if (counts.size() > which) {
    return QString::number(counts.at(which).toInt());
  }
  return patternQuantityText(pattern.value(QStringLiteral("kind")).toObject().value(QLatin1String(key)));
}

// The pattern's `which` direction in words.
QString alongWords(const QJsonObject& pattern, const char* key, int which) {
  const QJsonValue stored = pattern.value(QStringLiteral("kind")).toObject().value(QLatin1String(key));
  if (stored.isObject()) {
    return tr("the picked direction");
  }
  if (stored.isArray()) {
    return patternDirectionWords(stored.toArray());
  }
  return which == 0 ? QStringLiteral("X") : QStringLiteral("Y");
}

} // namespace

QString patternDirectionChoice(const QJsonArray& direction) {
  const double x = direction.at(0).toDouble(1.0);
  const double y = direction.at(1).toDouble(0.0);
  const double length = std::hypot(x, y);
  if (!(length > 1e-12)) {
    return QStringLiteral("other");
  }
  const double ux = x / length;
  const double uy = y / length;
  if (near(ux, 1.0) && near(uy, 0.0)) {
    return QStringLiteral("x");
  }
  if (near(ux, 0.0) && near(uy, 1.0)) {
    return QStringLiteral("y");
  }
  if (near(ux, -1.0) && near(uy, 0.0)) {
    return QStringLiteral("-x");
  }
  if (near(ux, 0.0) && near(uy, -1.0)) {
    return QStringLiteral("-y");
  }
  return QStringLiteral("other");
}

QString patternDirectionChoice(const QJsonValue& direction, const QString& none) {
  if (direction.isObject()) {
    return QStringLiteral("pick");
  }
  return direction.isArray() ? patternDirectionChoice(direction.toArray()) : none;
}

QJsonArray patternDirection(const QString& choice) {
  if (choice == QStringLiteral("y")) {
    return {0.0, 1.0};
  }
  if (choice == QStringLiteral("-x")) {
    return {-1.0, 0.0};
  }
  if (choice == QStringLiteral("-y")) {
    return {0.0, -1.0};
  }
  return {1.0, 0.0};
}

QString patternDirectionWords(const QJsonArray& direction) {
  const QString choice = patternDirectionChoice(direction);
  if (choice == QStringLiteral("x")) {
    return QStringLiteral("X");
  }
  if (choice == QStringLiteral("y")) {
    return QStringLiteral("Y");
  }
  if (choice == QStringLiteral("-x")) {
    return QStringLiteral("−X");
  }
  if (choice == QStringLiteral("-y")) {
    return QStringLiteral("−Y");
  }
  return QStringLiteral("[%1, %2]")
      .arg(QString::number(direction.at(0).toDouble()), QString::number(direction.at(1).toDouble()));
}

QString patternWords(const QJsonObject& pattern, const QString& unit) {
  const QJsonObject kind = pattern.value(QStringLiteral("kind")).toObject();
  const QString type = kind.value(QStringLiteral("type")).toString();
  const QString count = quantityWords(pattern, "count", 0);
  const QString copies = count == QStringLiteral("1") ? tr("1 copy") : tr("%1 copies").arg(count);
  const QJsonArray spacings = pattern.value(QStringLiteral("spacings")).toArray();
  QString words;
  if (type == QStringLiteral("circular")) {
    // (Its angle is not known while the pattern is in error.)
    words = pattern.contains(QStringLiteral("angle"))
                ? tr("%1 round an axis over %2°")
                      .arg(copies, shortNumber(pattern.value(QStringLiteral("angle")).toDouble()))
                : tr("%1 round an axis").arg(copies);
    if (!kind.value(QStringLiteral("rotate_copies")).toBool(true)) {
      words += QStringLiteral(", ") + tr("not turned");
    }
  } else if (type == QStringLiteral("grid")) {
    words = tr("%1 × %2 copies").arg(count, quantityWords(pattern, "count2", 1));
    if (spacings.size() == 2) {
      words += QStringLiteral(", ") + tr("%1 along %2 and %3 along %4")
                                          .arg(spacingText(spacings.at(0).toDouble(), unit),
                                               alongWords(pattern, "direction", 0),
                                               spacingText(spacings.at(1).toDouble(), unit),
                                               alongWords(pattern, "direction2", 1));
    }
  } else {
    words = copies;
    if (spacings.size() == 1) {
      words += QStringLiteral(", ") +
               tr("%1 apart along %2")
                   .arg(spacingText(spacings.at(0).toDouble(), unit), alongWords(pattern, "direction", 0));
    }
  }
  const QString order = pattern.value(QStringLiteral("order")).toString();
  words += QStringLiteral(", ") + (order == QStringLiteral("preserve_order") ? tr("preserve order")
                                   : order == QStringLiteral("by_tool")      ? tr("order by tool")
                                                                             : tr("order by operation"));
  const QJsonArray skipped = pattern.value(QStringLiteral("skipped")).toArray();
  if (skipped.size() == 1) {
    words += QStringLiteral(", ") + tr("copy %1 skipped").arg(skipped.at(0).toInt());
  } else if (skipped.size() > 1) {
    words += QStringLiteral(", ") + tr("copies %1 skipped").arg(skippedCopiesText(skipped));
  }
  if (pattern.value(QStringLiteral("work_offsets")).toBool()) {
    words += QStringLiteral(", ") + tr("a work offset each");
  }
  return words;
}

std::vector<CopyPlace> copyPlaces(const QJsonObject& pattern) {
  std::vector<CopyPlace> places;
  for (const QJsonValue& value : pattern.value(QStringLiteral("copies")).toArray()) {
    const QJsonObject copy = value.toObject();
    const QJsonArray shift = copy.value(QStringLiteral("shift")).toArray();
    if (copy.value(QStringLiteral("number")).toInt() != 1 && shift.size() >= 2) {
      places.push_back({shift.at(0).toDouble(), shift.at(1).toDouble(), copy.value(QStringLiteral("turn")).toDouble()});
    }
  }
  return places;
}

void appendCopy(const std::vector<float>& segments, const WorkFrame& frame, const CopyPlace& place,
                std::vector<float>& out) {
  const double angle = place.turn * 3.14159265358979323846 / 180.0;
  const double c = std::cos(angle);
  const double s = std::sin(angle);
  out.reserve(out.size() + segments.size());
  for (std::size_t k = 0; k + 2 < segments.size(); k += 3) {
    const Point3 p = frame.toWork({segments[k], segments[k + 1], segments[k + 2]});
    const Point3 at = frame.toModel({c * p[0] - s * p[1] + place.x, s * p[0] + c * p[1] + place.y, p[2]});
    for (const double value : at) {
      out.push_back(static_cast<float>(value));
    }
  }
}

int patternOfOperation(const QJsonObject& setup, int operation) {
  const QJsonArray patterns = setup.value(QStringLiteral("patterns")).toArray();
  for (int p = 0; p < patterns.size(); ++p) {
    for (const QJsonValue& member : patterns.at(p).toObject().value(QStringLiteral("operations")).toArray()) {
      if (member.toInt() == operation) {
        return p;
      }
    }
  }
  return -1;
}

QList<int> patternOperations(const QJsonObject& setup, int pattern) {
  QList<int> out;
  const QJsonArray patterns = setup.value(QStringLiteral("patterns")).toArray();
  if (pattern < 0 || pattern >= patterns.size()) {
    return out;
  }
  const QJsonArray members = patterns.at(pattern).toObject().value(QStringLiteral("operations")).toArray();
  // In the setup's order.
  for (const QJsonValue& op : setup.value(QStringLiteral("operations")).toArray()) {
    const int id = op.toObject().value(QStringLiteral("id")).toInt();
    if (members.contains(id)) {
      out.append(id);
    }
  }
  return out;
}

QJsonArray patternsWith(const QJsonObject& setup, int index, const QJsonObject& pattern) {
  QJsonArray out = storedPatterns(setup);
  if (index >= 0 && index < out.size()) {
    out.replace(index, stored(pattern));
  } else {
    out.append(stored(pattern));
  }
  return out;
}

QJsonArray patternsWithout(const QJsonObject& setup, int index) {
  QJsonArray out = storedPatterns(setup);
  if (index >= 0 && index < out.size()) {
    out.removeAt(index);
  }
  return out;
}

QJsonArray patternsSuppressed(const QJsonObject& setup, int index, bool suppressed) {
  QJsonArray out = storedPatterns(setup);
  if (index >= 0 && index < out.size()) {
    QJsonObject pattern = out.at(index).toObject();
    if (suppressed) {
      pattern.insert(QStringLiteral("suppressed"), true);
    } else {
      pattern.remove(QStringLiteral("suppressed"));
    }
    out.replace(index, pattern);
  }
  return out;
}

QJsonArray patternsWithoutOperation(const QJsonObject& setup, int operation) {
  QJsonArray out;
  for (const QJsonValue& value : storedPatterns(setup)) {
    QJsonObject pattern = value.toObject();
    QJsonArray members = pattern.value(QStringLiteral("operations")).toArray();
    for (int k = static_cast<int>(members.size()) - 1; k >= 0; --k) {
      if (members.at(k).toInt() == operation) {
        members.removeAt(k);
      }
    }
    if (members.isEmpty()) {
      continue;
    }
    pattern.insert(QStringLiteral("operations"), members);
    out.append(pattern);
  }
  return out;
}

bool canLeavePattern(const QJsonObject& setup, int operation) {
  const QList<int> members = patternOperations(setup, patternOfOperation(setup, operation));
  return members.size() > 1 && (members.first() == operation || members.last() == operation);
}

QList<int> skippedCopies(const QString& text, QString* why) {
  QList<int> out;
  const QStringList words =
      text.split(QRegularExpression(QStringLiteral("[,;\\s]+")), Qt::SkipEmptyParts);
  for (const QString& word : words) {
    bool ok = false;
    const int number = word.toInt(&ok);
    if (!ok || number < 1) {
      *why = tr("Skipped Copies: give copy numbers, like 3, 5 (copy 1 is the operations where they are).");
      return {};
    }
    if (!out.contains(number)) {
      out.append(number);
    }
  }
  std::sort(out.begin(), out.end());
  return out;
}

QJsonValue patternQuantity(const QString& expression) {
  bool ok = false;
  const int number = expression.trimmed().toInt(&ok);
  return ok && number >= 1 ? QJsonValue(number) : QJsonValue(expression.trimmed());
}

QString patternQuantityText(const QJsonValue& count) {
  if (count.isString()) {
    return count.toString();
  }
  return shortNumber(count.toDouble(2.0));
}

bool isFullCircle(const QString& expression) {
  static const QRegularExpression full(QStringLiteral("^\\s*360(?:[.]0*)?\\s*(?:deg|°)?\\s*$"));
  return full.match(expression).hasMatch();
}

QString skippedCopiesText(const QJsonArray& skipped) {
  QStringList words;
  for (const QJsonValue& number : skipped) {
    words << QString::number(number.toInt());
  }
  return words.join(QStringLiteral(", "));
}

namespace {

QString toolChanges(int n) { return n == 1 ? tr("1 tool change") : tr("%1 tool changes").arg(n); }

QString operationName(const QJsonObject& setup, int id) {
  for (const QJsonValue& op : setup.value(QStringLiteral("operations")).toArray()) {
    if (op.toObject().value(QStringLiteral("id")).toInt() == id) {
      return op.toObject().value(QStringLiteral("name")).toString();
    }
  }
  return QString::number(id);
}

} // namespace

QString sortByToolWords(const QJsonObject& result, const QJsonObject& setup) {
  const int now = result.value(QStringLiteral("tool_changes")).toInt();
  const int before = result.value(QStringLiteral("tool_changes_before")).toInt();
  const QJsonArray kept = result.value(QStringLiteral("kept")).toArray();
  QString words;
  if (result.value(QStringLiteral("changed")).toBool()) {
    words = tr("Sorted by tool: %1, was %2.").arg(toolChanges(now), QString::number(before));
    // The time it saves (idea A4), from the timeline before and after;
    // tool changes count 0 s until a machine gives their time.
    const QJsonValue was = result.value(QStringLiteral("seconds_before"));
    const QJsonValue is = result.value(QStringLiteral("seconds_after"));
    if (was.isDouble() && is.isDouble()) {
      const double saved = was.toDouble() - is.toDouble();
      const auto span = [](double seconds) {
        const int s = static_cast<int>(std::lround(std::abs(seconds)));
        return s < 60 ? tr("%1 s").arg(s) : tr("%1 min %2 s").arg(s / 60).arg(s % 60);
      };
      if (saved >= 0.5) {
        words += QLatin1Char(' ') +
                 tr("About %1 less per run (moves only, tool change time not counted).").arg(span(saved));
      } else if (saved <= -0.5) {
        words += QLatin1Char(' ') +
                 tr("The moves take about %1 more (tool change time not counted).").arg(span(saved));
      }
    }
  } else if (kept.isEmpty()) {
    words = tr("The operations are in tool order already: %1.").arg(toolChanges(now));
  } else {
    words = tr("Nothing could move: %1.").arg(toolChanges(now));
  }
  if (kept.isEmpty()) {
    return words;
  }
  const QJsonObject first = kept.first().toObject();
  const QString op = operationName(setup, first.value(QStringLiteral("operation")).toInt());
  const QString after = operationName(setup, first.value(QStringLiteral("after")).toInt());
  const QString why = first.value(QStringLiteral("why")).toString();
  QString reason;
  if (why == QStringLiteral("rest")) {
    reason = tr("%1 stays after %2: it is a rest machining of it.");
  } else if (why == QStringLiteral("manual_code")) {
    reason = tr("%1 stays after %2: nothing moves past the manual G-code after it.");
  } else if (why == QStringLiteral("suppressed")) {
    reason = tr("%1 stays after %2: nothing moves past a suppressed operation.");
  } else if (why == QStringLiteral("rest_previous")) {
    reason = tr("%1 stays after %2: nothing moves past a rest machining of the previous operations.");
  } else {
    reason = tr("%1 stays after %2: it cuts where %2 cuts.");
  }
  words += QLatin1Char(' ') + reason.arg(op, after);
  const qsizetype more = kept.size() - 1;
  if (more == 1) {
    words += QLatin1Char(' ') + tr("1 more operation is kept apart from its tool.");
  } else if (more > 1) {
    words += QLatin1Char(' ') + tr("%1 more operations are kept apart from their tools.").arg(more);
  }
  return words;
}

} // namespace mitcad::cam
