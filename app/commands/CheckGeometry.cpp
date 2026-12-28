// SPDX-License-Identifier: MIT
#include "CheckGeometry.hpp"

#include <algorithm>
#include <array>
#include <cstddef>

#include <QHash>
#include <QJsonValue>
#include <QObject>
#include <QStringList>

#include "../framework/LengthUnits.hpp"

namespace mitcad {

namespace {

// The severities in the order the result groups them.
constexpr std::array<const char*, 3> kSeverities = {{"invalid", "opening", "warning"}};

// A number without trailing zeros ("0.01", "2"), for links.
QString plain(double value) {
  QString text = QString::number(value, 'f', 6);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

QString groupTitle(const QString& severity) {
  if (severity == QStringLiteral("invalid")) {
    return QObject::tr("Invalid geometry");
  }
  if (severity == QStringLiteral("opening")) {
    return QObject::tr("Openings");
  }
  return QObject::tr("Warnings");
}

// The key of a body's placement in the answer.
QString placementOf(const QJsonObject& entry) {
  return entry.value(QStringLiteral("body")).toString() + QLatin1Char('@') +
         entry.value(QStringLiteral("occurrence")).toString();
}

// "%1, %2" folded over the parts.
QString joined(const QStringList& parts) {
  QString text;
  for (const QString& part : parts) {
    text = text.isEmpty() ? part : QObject::tr("%1, %2").arg(text, part);
  }
  return text;
}

// A body's summary: its kind and its findings by severity.
QString bodySummary(const QJsonObject& body, const QJsonArray& findings) {
  const bool solid = body.value(QStringLiteral("kind")).toString() == QStringLiteral("solid");
  const QString key = placementOf(body);
  int counts[3] = {0, 0, 0};
  for (const QJsonValue& value : findings) {
    const QJsonObject finding = value.toObject();
    // A gap between two bodies counts for both (mitcad#3307).
    const QJsonObject other = finding.value(QStringLiteral("other")).toObject();
    if (placementOf(finding) != key && (other.isEmpty() || placementOf(other) != key)) {
      continue;
    }
    const QString severity = finding.value(QStringLiteral("severity")).toString();
    for (std::size_t s = 0; s < kSeverities.size(); ++s) {
      if (severity == QLatin1String(kSeverities[s])) {
        ++counts[s];
      }
    }
  }
  QStringList parts;
  if (counts[0] > 0) {
    parts << QObject::tr("%n invalid", nullptr, counts[0]);
  }
  if (counts[1] > 0) {
    parts << QObject::tr("%n opening(s)", nullptr, counts[1]);
  }
  if (counts[2] > 0) {
    parts << QObject::tr("%n warning(s)", nullptr, counts[2]);
  }
  QString summary = parts.isEmpty()
                        ? (solid ? QObject::tr("Solid: no findings") : QObject::tr("Surface body: no findings"))
                        : (solid ? QObject::tr("Solid: %1") : QObject::tr("Surface body: %1")).arg(joined(parts));
  if (body.value(QStringLiteral("intersections_failed")).toBool()) {
    summary = QObject::tr("%1; the check for crossing faces could not finish").arg(summary);
  }
  return summary;
}

// What a finding is about, counted: its faces, else its edges, else its
// vertices.
QString partsCounted(const QJsonObject& finding) {
  const auto count = [&finding](const char* key) {
    return static_cast<int>(finding.value(QLatin1String(key)).toArray().size());
  };
  const int unnamed = finding.value(QStringLiteral("unnamed")).toInt();
  if (count("faces") > 0) {
    return QObject::tr("%n face(s)", nullptr, count("faces"));
  }
  if (count("edges") > 0) {
    return QObject::tr("%n edge(s)", nullptr, count("edges"));
  }
  if (count("vertices") > 0) {
    return QObject::tr("%n vertex(es)", nullptr, count("vertices"));
  }
  return unnamed > 0 ? QObject::tr("%n unnamed item(s)", nullptr, unnamed) : QString();
}

} // namespace

QJsonArray checkGeometryBodies(const Selection& picks) {
  QJsonArray bodies;
  QStringList seen;
  for (const SelectionItem& item : picks) {
    const bool takes = item.kind == SelectKind::Body || item.kind == SelectKind::Face ||
                       item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex;
    if (!takes || item.owner.isEmpty()) {
      continue;
    }
    const QString key = item.owner + QLatin1Char('@') + item.occurrence;
    if (seen.contains(key)) {
      continue;
    }
    seen << key;
    QJsonObject body{{QStringLiteral("body"), item.owner}};
    if (!item.occurrence.isEmpty()) {
      body.insert(QStringLiteral("occurrence"), item.occurrence);
    }
    bodies.append(body);
  }
  return bodies;
}

QJsonObject checkGeometryQuery(const QJsonArray& bodies, double gap, double small, bool intersections) {
  return {{QStringLiteral("query"), QStringLiteral("check_geometry")},
          {QStringLiteral("bodies"), bodies},
          {QStringLiteral("gap"), gap},
          {QStringLiteral("small"), small},
          {QStringLiteral("intersections"), intersections}};
}

QString checkFindingTitle(const QJsonObject& finding) {
  const QString kind = finding.value(QStringLiteral("kind")).toString();
  if (kind == QStringLiteral("opening")) {
    return finding.value(QStringLiteral("severity")).toString() == QStringLiteral("invalid")
               ? QObject::tr("Hole in the solid")
               : QObject::tr("Open boundary");
  }
  if (kind == QStringLiteral("gap")) {
    return finding.contains(QStringLiteral("other")) ? QObject::tr("Gap between bodies")
                                                     : QObject::tr("Gap between free edges");
  }
  if (kind == QStringLiteral("non_manifold_edge")) {
    return QObject::tr("Edge of three or more faces");
  }
  if (kind == QStringLiteral("non_manifold_vertex")) {
    return QObject::tr("Faces meeting at a point");
  }
  if (kind == QStringLiteral("collapsed_edge")) {
    return QObject::tr("Collapsed edge");
  }
  if (kind == QStringLiteral("small_edge")) {
    return QObject::tr("Small edge");
  }
  if (kind == QStringLiteral("collapsed_face")) {
    return QObject::tr("Collapsed face");
  }
  if (kind == QStringLiteral("small_face")) {
    return QObject::tr("Sliver face");
  }
  if (kind == QStringLiteral("self_intersecting_face")) {
    return QObject::tr("Face crossing itself");
  }
  if (kind == QStringLiteral("intersecting_faces")) {
    return QObject::tr("Faces crossing each other");
  }
  if (kind == QStringLiteral("orientation")) {
    return finding.value(QStringLiteral("faces")).toArray().size() == 1
               ? QObject::tr("Face turned against its neighbors")
               : QObject::tr("Faces turned against each other");
  }
  if (kind == QStringLiteral("inside_out")) {
    return QObject::tr("Solid inside out");
  }
  const QString part = finding.value(QStringLiteral("part")).toString();
  if (part == QStringLiteral("vertex")) {
    return QObject::tr("Vertex off its edges or faces");
  }
  if (part == QStringLiteral("edge")) {
    return QObject::tr("Edge off its faces");
  }
  if (part == QStringLiteral("face")) {
    return QObject::tr("Face boundary not valid");
  }
  if (part == QStringLiteral("shell")) {
    return QObject::tr("Faces not forming a valid shell");
  }
  return QObject::tr("Invalid geometry");
}

QString checkFindingMeasure(const QJsonObject& finding, const QString& unit) {
  const QString kind = finding.value(QStringLiteral("kind")).toString();
  const double value = finding.value(QStringLiteral("value")).toDouble();
  if (kind == QStringLiteral("opening")) {
    return finding.value(QStringLiteral("closed")).toBool()
               //: %1 the length around a closed opening, its perimeter; not a diameter, not a round shape.
               ? QObject::tr("%1 round").arg(lengthInUnit(value, unit))
               : QObject::tr("%1 long, not closed").arg(lengthInUnit(value, unit));
  }
  if (kind == QStringLiteral("gap")) {
    const double largest = finding.value(QStringLiteral("largest")).toDouble();
    const QString smallest = lengthInUnit(value, unit);
    const QString widest = lengthInUnit(largest, unit);
    return widest == smallest ? smallest : QObject::tr("%1 to %2").arg(smallest, widest);
  }
  if (kind == QStringLiteral("collapsed_edge") || kind == QStringLiteral("small_edge")) {
    return QObject::tr("%1 long").arg(lengthInUnit(value, unit));
  }
  if (kind == QStringLiteral("collapsed_face") || kind == QStringLiteral("small_face")) {
    return QObject::tr("%1 wide").arg(lengthInUnit(value, unit));
  }
  return partsCounted(finding);
}

QString checkFindingLink(const QJsonObject& finding) {
  const QJsonArray min = finding.value(QStringLiteral("min")).toArray();
  const QJsonArray max = finding.value(QStringLiteral("max")).toArray();
  if (min.size() != 3 || max.size() != 3) {
    return QString();
  }
  // A tenth of its size and half a millimetre around it, so that a small
  // edge is seen with what is around it.
  double size = 0.0;
  for (int k = 0; k < 3; ++k) {
    size = std::max(size, max.at(k).toDouble() - min.at(k).toDouble());
  }
  const double margin = size / 10.0 + 0.5;
  QStringList numbers;
  for (int k = 0; k < 3; ++k) {
    numbers << plain(min.at(k).toDouble() - margin);
  }
  for (int k = 0; k < 3; ++k) {
    numbers << plain(max.at(k).toDouble() + margin);
  }
  return QStringLiteral("box:%1").arg(numbers.join(QLatin1Char(',')));
}

void checkGeometryRows(const QJsonObject& answer, const QString& unit, Inspection& result) {
  const QJsonArray bodies = answer.value(QStringLiteral("bodies")).toArray();
  const QJsonArray findings = answer.value(QStringLiteral("findings")).toArray();
  const bool several = bodies.size() > 1;
  // Each body's summary, painted while the pointer is over it.
  QHash<QString, int> names;
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    Inspection::Value row;
    const QString name = body.value(QStringLiteral("name")).toString();
    const int seen = ++names[name];
    row.name = seen == 1 ? name : QStringLiteral("%1 (%2)").arg(name).arg(seen);
    row.value = bodySummary(body, findings);
    row.main = result.values.empty();
    QJsonObject place{{QStringLiteral("kind"), QStringLiteral("body")},
                      {QStringLiteral("body"), body.value(QStringLiteral("body")).toString()}};
    if (body.contains(QStringLiteral("occurrence"))) {
      place.insert(QStringLiteral("occurrence"), body.value(QStringLiteral("occurrence")).toString());
    }
    row.places.append(place);
    result.values.push_back(row);
  }
  const int unlisted = answer.value(QStringLiteral("unlisted")).toInt();
  if (unlisted > 0) {
    Inspection::Value row;
    row.name = QObject::tr("Not listed");
    row.value = QObject::tr("%n finding(s)", nullptr, unlisted);
    result.values.push_back(row);
  }
  // The findings by severity, each numbered among those of its title.
  for (const char* const severity : kSeverities) {
    Inspection::Group group;
    group.title = groupTitle(QLatin1String(severity));
    QHash<QString, int> numbers;
    int total = 0;
    int more = 0;
    for (const QJsonValue& value : findings) {
      const QJsonObject finding = value.toObject();
      if (finding.value(QStringLiteral("severity")).toString() != QLatin1String(severity)) {
        continue;
      }
      ++total;
      if (static_cast<int>(group.values.size()) >= kCheckGeometryRows) {
        ++more;
        continue;
      }
      const QString title = checkFindingTitle(finding);
      Inspection::Value row;
      row.name = QStringLiteral("%1 %2").arg(title).arg(++numbers[title]);
      const QString measure = checkFindingMeasure(finding, unit);
      QString body = finding.value(QStringLiteral("name")).toString();
      // A gap between two bodies names both (mitcad#3307).
      const QJsonObject other = finding.value(QStringLiteral("other")).toObject();
      if (!other.isEmpty()) {
        body = QObject::tr("%1 and %2").arg(body, other.value(QStringLiteral("name")).toString());
      }
      row.value = !several ? measure
                  : measure.isEmpty() ? body
                                      : QObject::tr("%1: %2").arg(body, measure);
      row.places = finding.value(QStringLiteral("places")).toArray();
      row.link = checkFindingLink(finding);
      // The kernel's status names in the tip only.
      const QString detail = finding.value(QStringLiteral("detail")).toString();
      row.tip = detail.isEmpty() ? QObject::tr("Click to show it in the view")
                                 : QObject::tr("%1; click to show it in the view").arg(detail);
      group.values.push_back(row);
    }
    if (more > 0) {
      Inspection::Value row;
      row.name = QObject::tr("More");
      row.value = QObject::tr("%n finding(s)", nullptr, more);
      group.values.push_back(row);
    }
    if (total > 0) {
      group.title = QObject::tr("%1 (%2)").arg(group.title).arg(total);
      result.groups.push_back(group);
    }
  }
}

QString checkGeometryText(const QJsonObject& answer, const QString& unit) {
  QStringList parts{QObject::tr("Gaps up to %1, small geometry under %2.")
                        .arg(lengthInUnit(answer.value(QStringLiteral("gap")).toDouble(kDefaultCheckGap), unit),
                             lengthInUnit(answer.value(QStringLiteral("small")).toDouble(kDefaultCheckSmall), unit))};
  Inspection rows;
  checkGeometryRows(answer, unit, rows);
  QStringList summaries;
  for (const Inspection::Value& row : rows.values) {
    summaries << QStringLiteral("<b>%1</b>: %2").arg(row.name.toHtmlEscaped(), row.value.toHtmlEscaped());
  }
  parts << summaries.join(QStringLiteral("<br>"));
  for (const Inspection::Group& group : rows.groups) {
    QStringList lines{QStringLiteral("<b>%1</b>").arg(group.title.toHtmlEscaped())};
    for (const Inspection::Value& row : group.values) {
      lines << (row.value.isEmpty() ? row.name.toHtmlEscaped()
                                    : QStringLiteral("%1: %2").arg(row.name.toHtmlEscaped(), row.value.toHtmlEscaped()));
    }
    parts << lines.join(QStringLiteral("<br>"));
  }
  return parts.join(QStringLiteral("<br><br>"));
}

QString checkGeometryLog(const QJsonObject& answer) {
  const QJsonObject counts = answer.value(QStringLiteral("counts")).toObject();
  QStringList parts;
  QStringList totals;
  for (const char* const severity : kSeverities) {
    totals << QStringLiteral("%1 %2").arg(QLatin1String(severity)).arg(counts.value(QLatin1String(severity)).toInt());
  }
  parts << totals.join(QStringLiteral(", "));
  const int between = answer.value(QStringLiteral("gaps_between")).toInt();
  if (between > 0) {
    parts << QStringLiteral("gaps between bodies %1").arg(between);
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject body = value.toObject();
    QString head = QStringLiteral("%1 %2").arg(body.value(QStringLiteral("name")).toString(),
                                              body.value(QStringLiteral("kind")).toString());
    if (!body.value(QStringLiteral("valid")).toBool(true)) {
      head += QStringLiteral(", checker invalid");
    }
    if (body.value(QStringLiteral("intersections_failed")).toBool()) {
      head += QStringLiteral(", crossing check unfinished");
    }
    QStringList kinds;
    const QJsonObject found = body.value(QStringLiteral("counts")).toObject();
    for (auto it = found.begin(); it != found.end(); ++it) {
      if (it.value().toInt() > 0) {
        kinds << QStringLiteral("%1 %2").arg(it.key()).arg(it.value().toInt());
      }
    }
    parts << QStringLiteral("%1: %2").arg(head, kinds.isEmpty() ? QStringLiteral("none") : kinds.join(QStringLiteral(", ")));
  }
  return parts.join(QStringLiteral("; "));
}

} // namespace mitcad
