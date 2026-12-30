// SPDX-License-Identifier: MIT
#include "InterferenceMotion.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <optional>
#include <utility>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRep_Builder.hxx>
#include <QJsonValue>
#include <QObject>
#include <QSet>
#include <QStringList>
#include <TopoDS_Compound.hxx>
#include <gp_Pnt.hxx>

#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/Selection.hpp"
#include "InterferenceResult.hpp"

namespace mitcad {

namespace {

constexpr double kDegrees = 57.295779513082320877;
// The shortest distance is drawn from here up, mm.
constexpr double kDrawnDistance = 1e-6;

// The shortest distance's line; null when the two touch or the answer has
// no points.
TopoDS_Shape distanceLine(const QJsonArray& points) {
  if (points.size() != 2) {
    return TopoDS_Shape();
  }
  const auto point = [&points](int i) {
    const QJsonArray at = points.at(i).toArray();
    return gp_Pnt(at.at(0).toDouble(), at.at(1).toDouble(), at.at(2).toDouble());
  };
  const gp_Pnt from = point(0);
  const gp_Pnt to = point(1);
  if (from.Distance(to) < kDrawnDistance) {
    return TopoDS_Shape();
  }
  return BRepBuilderAPI_MakeEdge(from, to).Shape();
}

// A position for the log: degrees, mm or steps with three decimals at most.
QString loggedPosition(MotionUnit unit, double position) {
  return plainDecimal(unit == MotionUnit::Angle ? position * kDegrees : position, 3);
}

// A step of a motion study, its number as a person reads it.
QString stepNumber(double position) { return plainDecimal(position, 2); }

QJsonObject warning(const QString& message) {
  return {{QStringLiteral("level"), QStringLiteral("warning")},
          {QStringLiteral("message"), message},
          {QStringLiteral("places"), QJsonArray()}};
}

// The rows of one answer.
class Rows {
public:
  Rows(const QJsonObject& answer, const InterferenceMotionView& view)
      : m_view(view), m_unit(motionUnitOf(answer.value(QStringLiteral("motion")).toObject())) {
    m_builder.MakeCompound(m_overlaps);
    m_builder.MakeCompound(m_lines);
  }

  MotionUnit unit() const { return m_unit; }
  QString position(double at) const { return motionPositionText(m_unit, at, m_view.lengthUnit); }
  // In a sentence or a tooltip: the number stays with its unit at the end of
  // a line (mitcad#7579).
  QString positionToRead(double at) const { return keptOnOneLine(position(at)); }
  QString between(const QJsonObject& range) const {
    return span(position(range.value(QStringLiteral("from")).toDouble()),
                position(range.value(QStringLiteral("to")).toDouble()));
  }
  QString betweenToRead(const QJsonObject& range) const {
    return span(positionToRead(range.value(QStringLiteral("from")).toDouble()),
                positionToRead(range.value(QStringLiteral("to")).toDouble()));
  }

  // What every row of a pair has: its name, its bodies, and its position,
  // which a click shows. Isolate leaves the bodies of a listed one.
  Inspection::Value row(const QJsonObject& pair, const std::array<QString, 2>& names, QSet<QString>& keys,
                        bool listed = true) {
    Inspection::Value value;
    value.name = interferencePairName(names, keys);
    for (const SelectionItem& body : interferenceSides(pair)) {
      if (!body.owner.isEmpty() && !value.marks.contains(body)) {
        value.marks.append(body);
      }
      if (listed && !body.owner.isEmpty() && !m_listed.contains(body)) {
        m_listed.append(body);
      }
    }
    const QJsonValue at = pair.value(QStringLiteral("at"));
    if (at.isDouble() && !m_view.positionInput.isEmpty()) {
      value.sets = m_view.positionInput;
      value.setsTo = motionPositionField(m_unit, at.toDouble(), m_view.lengthUnit);
    }
    return value;
  }

  // What the design's accepted overlaps say of a pair that has grown past
  // them (mitcad#7242), and where when that is not its worst position.
  QString grown(const QJsonObject& pair) const {
    const QJsonObject grown = pair.value(QStringLiteral("grown")).toObject();
    if (grown.isEmpty()) {
      return QString();
    }
    const double at = grown.value(QStringLiteral("at")).toDouble();
    std::optional<GrownPosition> where;
    if (!sameMotionPosition(m_unit, at, pair.value(QStringLiteral("at")).toDouble())) {
      const bool step = m_unit == MotionUnit::Step;
      where = GrownPosition{step ? stepNumber(at) : position(at), step};
    }
    return grownDetail(grown,
                       interferenceVolume(pair.value(QStringLiteral("volume")).toDouble(), m_view.lengthUnit),
                       m_view.lengthUnit, where);
  }

  bool shows(const QJsonObject& pair) const {
    const QJsonValue at = pair.value(QStringLiteral("at"));
    return m_view.at && at.isDouble() && sameMotionPosition(m_unit, *m_view.at, at.toDouble());
  }

  // The pair's overlap at the position shown.
  void drawOverlap(const QJsonObject& pair, Inspection::Value& value) {
    if (!shows(pair) || !m_view.overlapOf) {
      return;
    }
    value.emphasis = m_view.overlapOf({{QStringLiteral("shape"), QStringLiteral("interference")},
                                       {QStringLiteral("a"), interferencePart(pair, QStringLiteral("a"), 0)},
                                       {QStringLiteral("b"), interferencePart(pair, QStringLiteral("b"), 1)},
                                       {QStringLiteral("motion"), m_view.motion},
                                       {QStringLiteral("at"), *m_view.at}});
    if (!value.emphasis.IsNull()) {
      m_builder.Add(m_overlaps, value.emphasis);
      m_overlapping = true;
    }
  }

  // The pair's shortest distance there.
  void drawDistance(const QJsonObject& pair, Inspection::Value& value) {
    if (!shows(pair)) {
      return;
    }
    value.emphasis = distanceLine(pair.value(QStringLiteral("points")).toArray());
    if (!value.emphasis.IsNull()) {
      m_builder.Add(m_lines, value.emphasis);
      m_apart = true;
    }
  }

  // What the rows draw, and Isolate.
  void finish(Inspection& result) const {
    if (m_overlapping) {
      result.shape = m_overlaps;
      result.red = true;
      if (m_apart) {
        result.guide = m_lines;
      }
    } else if (m_apart) {
      result.shape = m_lines;
      result.measurementWire = true;
    }
    if (!m_listed.isEmpty()) {
      result.actions.push_back({QObject::tr("Isolate"),
                                QObject::tr("Shows only the bodies of the listed pairs until Unisolate"), m_listed});
    }
  }

private:
  static QString span(const QString& from, const QString& to) {
    return from == to ? QObject::tr("at %1", "a position of a motion").arg(from)
                      : QObject::tr("%1 to %2", "positions of a motion").arg(from, to);
  }

  const InterferenceMotionView& m_view;
  MotionUnit m_unit;
  BRep_Builder m_builder;
  TopoDS_Compound m_overlaps;
  TopoDS_Compound m_lines;
  bool m_overlapping = false;
  bool m_apart = false;
  Selection m_listed;
};

// The rows as the result's text (the panel's state for an agent).
QString table(const std::vector<Inspection::Value>& values) {
  QString rows;
  for (const Inspection::Value& value : values) {
    rows += QStringLiteral("<tr><td>%1</td><td>%2</td></tr>")
                .arg(value.name.toHtmlEscaped(),
                     value.value.toHtmlEscaped().replace(QLatin1Char('\n'), QStringLiteral("<br>")));
    if (!value.detail.isEmpty()) {
      rows += QStringLiteral("<tr><td colspan='2'>%1</td></tr>").arg(value.detail.toHtmlEscaped());
    }
  }
  return QStringLiteral("<table width='100%'>%1</table>").arg(rows);
}

} // namespace

MotionUnit motionUnitOf(const QJsonObject& motion) {
  const QString unit = motion.value(QStringLiteral("unit")).toString();
  return unit == QStringLiteral("rad")  ? MotionUnit::Angle
         : unit == QStringLiteral("mm") ? MotionUnit::Length
                                        : MotionUnit::Step;
}

QString motionPositionText(MotionUnit unit, double position, const QString& lengthUnit) {
  switch (unit) {
  case MotionUnit::Angle:
    return plainDecimal(position * kDegrees, 3) + QChar(0x00B0);
  case MotionUnit::Length:
    return lengthInUnit(position, lengthUnit);
  case MotionUnit::Step:
    break;
  }
  return QObject::tr("step %1", "of a motion study").arg(stepNumber(position));
}

QString motionPositionField(MotionUnit unit, double position, const QString& lengthUnit) {
  switch (unit) {
  case MotionUnit::Angle:
    return plainDecimal(position * kDegrees, 4) + QStringLiteral(" deg");
  case MotionUnit::Length: {
    // To 0.1 µm in every unit.
    const double size = lengthUnitSize(lengthUnit);
    const int decimals = 4 + std::max(0, static_cast<int>(std::ceil(std::log10(size))));
    return plainDecimal(position / size, decimals) + QLatin1Char(' ') +
           (lengthUnit.isEmpty() ? QStringLiteral("mm") : lengthUnit);
  }
  case MotionUnit::Step:
    break;
  }
  return plainDecimal(position, 4);
}

bool sameMotionPosition(MotionUnit unit, double a, double b) {
  // As motionPositionField rounds: four decimals of a degree or a step,
  // 0.1 µm.
  const double tolerance = unit == MotionUnit::Angle ? 2e-6 : 1e-4;
  return std::abs(a - b) <= tolerance;
}

std::vector<std::pair<double, double>> badMotionRanges(const QJsonObject& answer) {
  std::vector<std::pair<double, double>> ranges;
  for (const QJsonValue& pair : answer.value(QStringLiteral("pairs")).toArray()) {
    for (const QJsonValue& value : pair.toObject().value(QStringLiteral("ranges")).toArray()) {
      const double from = value.toObject().value(QStringLiteral("from")).toDouble();
      const double to = value.toObject().value(QStringLiteral("to")).toDouble();
      ranges.emplace_back(std::min(from, to), std::max(from, to));
    }
  }
  std::sort(ranges.begin(), ranges.end());
  std::vector<std::pair<double, double>> joined;
  for (const auto& range : ranges) {
    if (!joined.empty() && range.first <= joined.back().second) {
      joined.back().second = std::max(joined.back().second, range.second);
    } else {
      joined.push_back(range);
    }
  }
  return joined;
}

Inspection interferenceMotionInspection(const QJsonObject& answer, const InterferenceMotionView& view) {
  Inspection result;
  Rows rows(answer, view);
  const auto list = [&answer](const char* key) { return answer.value(QLatin1String(key)).toArray(); };
  const QJsonArray pairs = list("pairs");
  const QJsonArray overlapping = list("overlapping");
  const QJsonArray unchecked = list("unchecked");
  const QJsonArray acceptedPairs = list("accepted");
  const QJsonObject least = answer.value(QStringLiteral("least")).toObject();
  // The names of all the pairs together, so that a body has one name.
  QJsonArray named = pairs;
  for (const QJsonArray& more : {overlapping, unchecked, acceptedPairs}) {
    for (const QJsonValue& pair : more) {
      named.append(pair);
    }
  }
  named.append(least);
  const std::vector<std::array<QString, 2>> labels = interferenceLabels(named);
  std::size_t next = 0;
  const auto names = [&labels, &next]() -> const std::array<QString, 2>& { return labels[next++]; };

  // Why a pair could not be compared with the overlap accepted of it
  // (mitcad#7242).
  const auto noteDiagnostics = [&result](const QJsonObject& pair, const std::array<QString, 2>& both) {
    for (const QJsonValue& value : pair.value(QStringLiteral("diagnostics")).toArray()) {
      result.notices.append(
          warning(QStringLiteral("%1 × %2: %3").arg(both[0], both[1], modelMessage(value.toString()))));
    }
  };

  // The pairs that collide, as the answer has them: worst first; those only
  // closer than wanted in a group of their own.
  QSet<QString> hitKeys;
  QSet<QString> closeKeys;
  QStringList log;
  Inspection::Group close{QObject::tr("Closer Than Wanted"), {}, {}};
  for (const QJsonValue& value : pairs) {
    const QJsonObject pair = value.toObject();
    const std::array<QString, 2>& both = names();
    const bool hits = pair.value(QStringLiteral("kind")).toString() == QStringLiteral("collides");
    Inspection::Value row = rows.row(pair, both, hits ? hitKeys : closeKeys);
    const QJsonArray ranges = pair.value(QStringLiteral("ranges")).toArray();
    const double at = pair.value(QStringLiteral("at")).toDouble();
    const double first = pair.value(QStringLiteral("first")).toDouble();
    const QString worst = hits ? interferenceVolume(pair.value(QStringLiteral("volume")).toDouble(), view.lengthUnit)
                               : lengthInUnit(pair.value(QStringLiteral("distance")).toDouble(), view.lengthUnit);
    QString where = rows.between(ranges.first().toObject());
    if (ranges.size() > 1) {
      where = QObject::tr("%1 and %n more", "positions of a motion", static_cast<int>(ranges.size() - 1)).arg(where);
    }
    // On two lines: one would be cut at the panel's default width.
    row.value = where + QLatin1Char('\n') +
                QObject::tr("%1 at %2", "the largest overlap or least clearance, its position in a motion")
                    .arg(worst, rows.position(at));
    QStringList every;
    for (const QJsonValue& range : ranges) {
      every << rows.betweenToRead(range.toObject());
    }
    row.tip = (hits ? QObject::tr("First contact at %1. Overlaps: %2") : QObject::tr("First closer at %1. Closer: %2"))
                  .arg(rows.positionToRead(first), every.join(QStringLiteral(", ")));
    if (const QJsonValue before = pair.value(QStringLiteral("volume_at_start")); before.isDouble()) {
      row.tip += QLatin1Char('\n') + QObject::tr("The two overlap by %1 from the start, and more on the way")
                                         .arg(keptOnOneLine(interferenceVolume(before.toDouble(), view.lengthUnit)));
    }
    row.detail = rows.grown(pair);
    noteDiagnostics(pair, both);
    if (hits) {
      rows.drawOverlap(pair, row);
    } else {
      rows.drawDistance(pair, row);
    }
    QStringList logged;
    for (const QJsonValue& range : ranges) {
      logged << QStringLiteral("%1..%2").arg(
          loggedPosition(rows.unit(), range.toObject().value(QStringLiteral("from")).toDouble()),
          loggedPosition(rows.unit(), range.toObject().value(QStringLiteral("to")).toDouble()));
    }
    log << QStringLiteral("%1 x %2 %3 %4, worst %5 at %6")
               .arg(both[0], both[1], hits ? QStringLiteral("collides") : QStringLiteral("close"), logged.join(QLatin1Char('+')),
                    plainDecimal(pair.value(hits ? QStringLiteral("volume") : QStringLiteral("distance")).toDouble(), 3),
                    loggedPosition(rows.unit(), at));
    if (!row.detail.isEmpty()) {
      log.last() += QStringLiteral(" (grown)");
    }
    (hits ? result.values : close.values).push_back(std::move(row));
  }
  // Those that overlap from the start and never more.
  QSet<QString> startKeys;
  Inspection::Group start{QObject::tr("Overlapping From the Start"), {}, {}};
  for (const QJsonValue& value : overlapping) {
    const QJsonObject pair = value.toObject();
    const std::array<QString, 2>& both = names();
    Inspection::Value row = rows.row(pair, both, startKeys);
    const double volume = pair.value(QStringLiteral("volume")).toDouble();
    row.value = interferenceVolume(volume, view.lengthUnit);
    row.tip = QObject::tr("The overlap does not grow over the motion");
    rows.drawOverlap(pair, row);
    row.detail = rows.grown(pair);
    noteDiagnostics(pair, both);
    log << QStringLiteral("%1 x %2 overlaps from the start: %3").arg(both[0], both[1], cubicMillimetres(volume));
    if (!row.detail.isEmpty()) {
      log.last() += QStringLiteral(" (grown)");
    }
    start.values.push_back(std::move(row));
  }
  // What was not checked: never silent, and then the motion is not clear.
  QSet<QString> uncheckedKeys;
  Inspection::Group open{QObject::tr("Not Checked"), {}, {}};
  for (const QJsonValue& value : unchecked) {
    const QJsonObject span = value.toObject();
    const std::array<QString, 2>& both = names();
    // Where the motion cannot be made no pair is checked; else one pair
    // (its span has no worst position to show).
    const bool motion = span.value(QStringLiteral("reason")).toString() == QStringLiteral("motion");
    Inspection::Value row;
    if (motion) {
      row.name = QObject::tr("All Pairs");
      for (int again = 2; uncheckedKeys.contains(row.name); ++again) {
        row.name = QStringLiteral("%1 (%2)").arg(QObject::tr("All Pairs")).arg(again);
      }
      uncheckedKeys.insert(row.name);
    } else {
      row = rows.row(span, both, uncheckedKeys);
    }
    row.value = rows.between(span);
    row.tip = motion ? QObject::tr("The motion cannot be made there")
                     : QObject::tr("The two are too close to each other there to rule a collision out");
    log << QStringLiteral("not checked %1..%2")
               .arg(loggedPosition(rows.unit(), span.value(QStringLiteral("from")).toDouble()),
                    loggedPosition(rows.unit(), span.value(QStringLiteral("to")).toDouble()));
    open.values.push_back(std::move(row));
  }
  // Those the design accepts as meant (mitcad#7242), folded. Changed in the
  // check of the design as it is shown.
  QSet<QString> acceptedKeys;
  Inspection::Group accepted{QString(), {}, {}};
  accepted.folded = true;
  accepted.key = QStringLiteral("accepted");
  QStringList acceptedLog;
  for (const QJsonValue& value : acceptedPairs) {
    const QJsonObject pair = value.toObject();
    const std::array<QString, 2>& both = names();
    Inspection::Value row = rows.row(pair, both, acceptedKeys, false);
    const double volume = pair.value(QStringLiteral("volume")).toDouble();
    row.value = QObject::tr("%1 at %2", "the largest overlap or least clearance, its position in a motion")
                    .arg(interferenceVolume(volume, view.lengthUnit),
                         rows.position(pair.value(QStringLiteral("at")).toDouble()));
    row.detail = acceptedDetail(acceptedOf(pair), view.lengthUnit);
    acceptedLog << QStringLiteral("accepted %1 x %2: %3").arg(both[0], both[1], cubicMillimetres(volume));
    accepted.values.push_back(std::move(row));
  }
  if (!acceptedPairs.isEmpty()) {
    //: %n: how many overlaps the design accepts as meant (the Interference panel's group)
    accepted.title = QObject::tr("Accepted (%n)", "overlaps", static_cast<int>(acceptedPairs.size()));
  }
  if (unchecked.size() == 1) {
    const QJsonObject span = unchecked.first().toObject();
    result.notices.append(
        warning(QObject::tr("Not checked between %1 and %2.", "positions of a motion")
                    .arg(rows.position(span.value(QStringLiteral("from")).toDouble()),
                         rows.position(span.value(QStringLiteral("to")).toDouble()))));
  } else if (unchecked.size() > 1) {
    result.notices.append(
        warning(QObject::tr("%n span(s) of the motion could not be checked: see Not Checked.", nullptr,
                            static_cast<int>(unchecked.size()))));
  }
  const QJsonObject stopped = answer.value(QStringLiteral("stopped")).toObject();
  if (!stopped.isEmpty()) {
    result.notices.append(warning(
        QObject::tr("The check stopped before every pair was checked: %1 of %2 pairs are done. What was found is listed.")
            .arg(stopped.value(QStringLiteral("checked")).toInt())
            .arg(answer.value(QStringLiteral("of")).toInt())));
    log << QStringLiteral("stopped: %1").arg(stopped.value(QStringLiteral("reason")).toString());
  }
  if (view.changed) {
    result.notices.append(
        warning(QObject::tr("The design has changed since this check was kept. This is the result now.")));
    log << QStringLiteral("changed since kept");
  }

  // Nothing listed: that it is so, in a row the panel shows with the others.
  const bool clear = answer.value(QStringLiteral("clear")).toBool();
  Inspection::Group nearest{QObject::tr("Least Clearance"), {}, {}};
  if (!least.isEmpty()) {
    const std::array<QString, 2>& both = names();
    QSet<QString> keys;
    Inspection::Value row = rows.row(least, both, keys);
    const double distance = least.value(QStringLiteral("distance")).toDouble();
    const double at = least.value(QStringLiteral("at")).toDouble();
    row.value = QObject::tr("%1 at %2", "a distance, its position in a motion")
                    .arg(lengthInUnit(distance, view.lengthUnit), rows.position(at));
    row.tip = QObject::tr("The pair that comes closest over the whole motion");
    rows.drawDistance(least, row);
    log << QStringLiteral("least %1 x %2: %3 at %4")
               .arg(both[0], both[1], plainDecimal(distance, 3), loggedPosition(rows.unit(), at));
    nearest.values.push_back(std::move(row));
  }
  if (result.values.empty()) {
    Inspection::Value none;
    none.name = QObject::tr("Collisions");
    none.value = clear ? QObject::tr("None over the whole motion")
                 : !unchecked.isEmpty() || !stopped.isEmpty() ? QObject::tr("None where it was checked")
                                                              : QObject::tr("None");
    if (!acceptedPairs.isEmpty()) {
      // Never only that there is none (mitcad#7242).
      none.value += QLatin1Char('\n') + QObject::tr("%n overlap(s) accepted", nullptr, static_cast<int>(acceptedPairs.size()));
    }
    log.prepend(clear ? QStringLiteral("clear") : QStringLiteral("no collisions"));
    result.values.push_back(std::move(none));
  } else {
    log.prepend(QStringLiteral("%1 collide").arg(result.values.size()));
    result.columns = {QObject::tr("Pair"), QObject::tr("Collides")};
  }
  if (const int touching = answer.value(QStringLiteral("touching")).toInt(); touching > 0) {
    // Contacts from the start: no collisions, but not silent either.
    Inspection::Value touches;
    touches.name = QObject::tr("Touching From the Start");
    touches.value = QObject::tr("%n pair(s)", nullptr, touching);
    touches.tip = QObject::tr("Pairs that touch where the motion begins; an overlap that grows is a collision");
    start.values.push_back(std::move(touches));
    log << QStringLiteral("touching from the start: %1").arg(touching);
  }

  log << acceptedLog;

  result.text = table(result.values);
  for (Inspection::Group* group : {&close, &nearest, &start, &open, &accepted}) {
    if (!group->values.empty()) {
      result.text += QStringLiteral("<p>%1</p>").arg(group->title) + table(group->values);
      result.groups.push_back(std::move(*group));
    }
  }
  rows.finish(result);
  result.log = log.join(QStringLiteral("; "));
  return result;
}

} // namespace mitcad
