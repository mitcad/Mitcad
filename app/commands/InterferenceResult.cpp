// SPDX-License-Identifier: MIT
#include "InterferenceResult.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <optional>
#include <utility>
#include <vector>

#include <BRep_Builder.hxx>
#include <QJsonArray>
#include <QJsonValue>
#include <QObject>
#include <QSet>
#include <QStringList>
#include <TopoDS_Compound.hxx>

#include "../framework/LengthUnits.hpp"
#include "../framework/Selection.hpp"

namespace mitcad {

namespace {

// A volume in mm³ for the log and a mm design's rows: three decimals
// without the zeros at their end.
QString cubicMillimetres(double value) {
  QString text = QString::number(value, 'f', 3);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

// The pairs' sides as the panel's table and log name them (mitcad#2685):
// each body by its name, and where another side of that name is placed
// elsewhere (the same body in two placements, or bodies of one name in
// sibling components) with its occurrence's names in brackets, from below
// the occurrences every placed side shares ("A:1", not "Component1:1/A:1").
std::vector<std::array<QString, 2>> interferenceLabels(const QJsonArray& pairs) {
  struct Side {
    QString name;
    QStringList place;
  };
  std::vector<std::array<Side, 2>> sides;
  for (const QJsonValue& value : pairs) {
    const QJsonObject pair = value.toObject();
    const QJsonArray names = pair.value(QStringLiteral("names")).toArray();
    const QJsonArray places = pair.value(QStringLiteral("occurrence_names")).toArray();
    std::array<Side, 2> both;
    for (int i = 0; i < 2; ++i) {
      both[static_cast<std::size_t>(i)] = {names.at(i).toString(),
                                           places.at(i).toString().split(QLatin1Char('/'), Qt::SkipEmptyParts)};
    }
    sides.push_back(both);
  }
  // The leading occurrences every placed side shares.
  std::optional<QStringList> shared;
  for (const auto& both : sides) {
    for (const Side& side : both) {
      if (side.place.isEmpty()) {
        continue;
      }
      if (!shared) {
        shared = side.place;
        continue;
      }
      qsizetype n = 0;
      while (n < shared->size() && n < side.place.size() && shared->at(n) == side.place.at(n)) {
        ++n;
      }
      *shared = shared->mid(0, n);
    }
  }
  const qsizetype skip = shared ? shared->size() : 0;
  const auto ambiguous = [&sides](const Side& side) {
    return std::any_of(sides.begin(), sides.end(), [&side](const std::array<Side, 2>& both) {
      return std::any_of(both.begin(), both.end(),
                         [&side](const Side& other) { return other.name == side.name && other.place != side.place; });
    });
  };
  std::vector<std::array<QString, 2>> labels;
  for (const auto& both : sides) {
    std::array<QString, 2> pair;
    for (std::size_t i = 0; i < 2; ++i) {
      const Side& side = both[i];
      pair[i] = side.name;
      if (!side.place.isEmpty() && ambiguous(side)) {
        // At least the last occurrence: a side placed where the others share.
        const QStringList below = side.place.mid(std::min(skip, side.place.size() - 1));
        pair[i] = QStringLiteral("%1 (%2)").arg(side.name, below.join(QLatin1Char('/')));
      }
    }
    labels.push_back(pair);
  }
  return labels;
}

// A pair's side for the overlap's request (mitcad#2685): the body at the
// occurrence that places it, or its uid in the root.
QJsonValue interferencePart(const QJsonObject& pair, const QString& key, int side) {
  const QString occurrence = pair.value(QStringLiteral("occurrences")).toArray().at(side).toString();
  if (occurrence.isEmpty()) {
    return pair.value(key);
  }
  return QJsonObject{{QStringLiteral("body"), pair.value(key)}, {QStringLiteral("occurrence"), occurrence}};
}

// A pair's two bodies, each at the occurrence that places it (none: the
// root's).
std::array<SelectionItem, 2> interferenceSides(const QJsonObject& pair) {
  const QJsonArray occurrences = pair.value(QStringLiteral("occurrences")).toArray();
  return {SelectionItem{SelectKind::Body, pair.value(QStringLiteral("a")).toString(), QString(), QString(),
                        occurrences.at(0).toString()},
          SelectionItem{SelectKind::Body, pair.value(QStringLiteral("b")).toString(), QString(), QString(),
                        occurrences.at(1).toString()}};
}

// The warning about the pairs whose overlap could not be computed
// (mitcad#6392), by the names `labels` gives their bodies, with the bodies
// as its places: {level, message, places}.
QJsonObject uncomputedNotice(const QJsonArray& uncomputed, const std::vector<std::array<QString, 2>>& labels) {
  QStringList names;
  QJsonArray places;
  for (qsizetype i = 0; i < uncomputed.size(); ++i) {
    const std::array<QString, 2>& label = labels[static_cast<std::size_t>(i)];
    names << QStringLiteral("%1 × %2").arg(label[0], label[1]);
    for (const SelectionItem& side : interferenceSides(uncomputed.at(i).toObject())) {
      QJsonObject place{{QStringLiteral("kind"), QStringLiteral("body")}, {QStringLiteral("body"), side.owner}};
      if (!side.occurrence.isEmpty()) {
        place.insert(QStringLiteral("occurrence"), side.occurrence);
      }
      if (!places.contains(place)) {
        places.append(place);
      }
    }
  }
  const QString message =
      uncomputed.size() == 1
          ? QObject::tr("The overlap of %1 and %2 could not be computed. They may overlap: look at them with Section "
                        "Analysis.")
                .arg(labels.front()[0], labels.front()[1])
          : QObject::tr("The overlaps of these pairs could not be computed: %1. They may overlap: look at them with "
                        "Section Analysis.")
                .arg(names.join(QStringLiteral(", ")));
  return {{QStringLiteral("level"), QStringLiteral("warning")},
          {QStringLiteral("message"), message},
          {QStringLiteral("places"), places}};
}

} // namespace

Inspection interferenceInspection(const QJsonObject& answer, const QString& unit,
                                  const std::function<TopoDS_Shape(const QJsonObject& request)>& overlapOf) {
  Inspection result;
  const QJsonArray pairs = answer.value(QStringLiteral("pairs")).toArray();
  const QJsonArray uncomputed = answer.value(QStringLiteral("uncomputed")).toArray();
  // The names of all the pairs together, so that a body has one name in the
  // rows and in the warning.
  QJsonArray named = pairs;
  for (const QJsonValue& pair : uncomputed) {
    named.append(pair);
  }
  const std::vector<std::array<QString, 2>> labels = interferenceLabels(named);
  TopoDS_Compound overlaps;
  BRep_Builder builder;
  builder.MakeCompound(overlaps);
  // Each pair as a row of the panel (mitcad#5423): its two bodies, its
  // volume, its overlap and the bodies at their placements.
  struct PairRow {
    std::array<QString, 2> names;
    double volume = 0.0; // mm³
    QString shownVolume;
    TopoDS_Shape overlap;
    Selection bodies;
  };
  std::vector<PairRow> found;
  QStringList log;
  Selection listed; // every body of a listed pair, at its placement (Isolate)
  for (qsizetype i = 0; i < pairs.size(); ++i) {
    const QJsonObject pair = pairs.at(i).toObject();
    PairRow row;
    row.names = labels[static_cast<std::size_t>(i)];
    row.volume = pair.value(QStringLiteral("volume")).toDouble();
    const QString volume = cubicMillimetres(row.volume);
    // Shown in the design's length unit (mitcad#3391); the log stays in
    // mm³, a mm design's row as it was.
    row.shownVolume =
        lengthUnitSize(unit) == 1.0 ? volume + QStringLiteral(" mm³") : volumeInUnit(row.volume, unit);
    // In the order the check found the pairs.
    log << QStringLiteral("%1 x %2: %3").arg(row.names[0], row.names[1], volume);
    // Where the two placements meet in the design (mitcad#2685).
    row.overlap = overlapOf({{QStringLiteral("shape"), QStringLiteral("interference")},
                             {QStringLiteral("a"), interferencePart(pair, QStringLiteral("a"), 0)},
                             {QStringLiteral("b"), interferencePart(pair, QStringLiteral("b"), 1)}});
    if (!row.overlap.IsNull()) {
      builder.Add(overlaps, row.overlap);
    }
    for (const SelectionItem& body : interferenceSides(pair)) {
      if (body.owner.isEmpty()) {
        continue;
      }
      if (!row.bodies.contains(body)) {
        row.bodies.append(body);
      }
      if (!listed.contains(body)) {
        listed.append(body);
      }
    }
    found.push_back(std::move(row));
  }
  // Largest first (mitcad#5423); the panel's Volume title reverses them.
  std::stable_sort(found.begin(), found.end(),
                   [](const PairRow& a, const PairRow& b) { return a.volume > b.volume; });
  QStringList rows;
  QSet<QString> keys;
  for (const PairRow& row : found) {
    rows << QStringLiteral("<tr><td>%1</td><td>%2</td><td align='right'>%3</td></tr>")
                .arg(row.names[0].toHtmlEscaped(), row.names[1].toHtmlEscaped(), row.shownVolume);
    Inspection::Value value;
    // A row's key is its name: two pairs of the same names apart by a number.
    value.name = QStringLiteral("%1 × %2").arg(row.names[0], row.names[1]);
    for (int again = 2; keys.contains(value.name); ++again) {
      value.name = QStringLiteral("%1 × %2 (%3)").arg(row.names[0], row.names[1]).arg(again);
    }
    keys.insert(value.name);
    value.value = row.shownVolume;
    value.emphasis = row.overlap;
    value.marks = row.bodies;
    result.values.push_back(std::move(value));
  }
  // The pairs without an answer (mitcad#6392): a warning, no rows.
  if (!uncomputed.isEmpty()) {
    const std::vector<std::array<QString, 2>> names(labels.begin() + static_cast<std::ptrdiff_t>(pairs.size()),
                                                    labels.end());
    result.notices.append(uncomputedNotice(uncomputed, names));
    for (const std::array<QString, 2>& pair : names) {
      log << QStringLiteral("%1 x %2: not computed").arg(pair[0], pair[1]);
    }
  }
  const int bodies = answer.value(QStringLiteral("bodies")).toInt();
  if (!pairs.isEmpty()) {
    // The text too (the panel's state for an agent), in the rows' order.
    result.text = QObject::tr("%n interference(s):", nullptr, static_cast<int>(pairs.size())) +
                  QStringLiteral("<table width='100%'>%1</table>").arg(rows.join(QString()));
    result.shape = overlaps;
    result.red = true;
    result.columns = {QObject::tr("Pair"), QObject::tr("Volume")};
    result.sortable = true;
    if (!listed.isEmpty()) {
      result.actions.push_back({QObject::tr("Isolate"),
                                QObject::tr("Shows only the bodies of the listed pairs until Unisolate"), listed});
    }
  } else if (uncomputed.isEmpty()) {
    result.text = QObject::tr("No interference between %1 bodies.").arg(bodies);
    log << QStringLiteral("none");
  } else if (static_cast<qint64>(bodies) * (bodies - 1) / 2 > uncomputed.size()) {
    result.text = QObject::tr("The other pairs of the %1 bodies do not overlap.").arg(bodies);
  }
  result.log = log.join(QStringLiteral("; "));
  return result;
}

} // namespace mitcad
