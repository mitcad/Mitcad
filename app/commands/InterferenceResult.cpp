// SPDX-License-Identifier: MIT
#include "InterferenceResult.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <optional>
#include <utility>
#include <vector>

#include <BRep_Builder.hxx>
#include <QHash>
#include <QJsonArray>
#include <QJsonValue>
#include <QObject>
#include <QSet>
#include <QStringList>
#include <TopoDS_Compound.hxx>

#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/Selection.hpp"

namespace mitcad {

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

QString interferencePairName(const std::array<QString, 2>& names, QSet<QString>& keys) {
  QString name = QStringLiteral("%1 × %2").arg(names[0], names[1]);
  for (int again = 2; keys.contains(name); ++again) {
    name = QStringLiteral("%1 × %2 (%3)").arg(names[0], names[1]).arg(again);
  }
  keys.insert(name);
  return name;
}

QString interferenceVolume(double volume, const QString& unit) {
  return lengthUnitSize(unit) == 1.0 ? cubicMillimetres(volume) + QStringLiteral(" mm³") : volumeInUnit(volume, unit);
}

namespace {

// A pair's bodies as a notice's places, each once in `places`.
void addPlaces(QJsonArray& places, const QJsonObject& pair) {
  for (const SelectionItem& side : interferenceSides(pair)) {
    QJsonObject place{{QStringLiteral("kind"), QStringLiteral("body")}, {QStringLiteral("body"), side.owner}};
    if (!side.occurrence.isEmpty()) {
      place.insert(QStringLiteral("occurrence"), side.occurrence);
    }
    if (!places.contains(place)) {
      places.append(place);
    }
  }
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
    addPlaces(places, uncomputed.at(i).toObject());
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

// Threaded joints (mitcad#6575): a pair's `threads`, each the relationship
// of an external and an internal cosmetic thread.

// A nominal parameter two threads differ in.
QString threadParameter(const QString& parameter) {
  if (parameter == QStringLiteral("profile")) {
    return QObject::tr("profile", "a thread's");
  }
  if (parameter == QStringLiteral("major_diameter")) {
    return QObject::tr("diameter", "a thread's");
  }
  if (parameter == QStringLiteral("pitch")) {
    return QObject::tr("pitch", "a thread's");
  }
  if (parameter == QStringLiteral("starts")) {
    return QObject::tr("starts", "a thread's");
  }
  if (parameter == QStringLiteral("hand")) {
    return QObject::tr("hand", "a thread's");
  }
  return parameter;
}

QString threadText(const QJsonObject& relation, const char* side, const char* key) {
  return relation.value(QLatin1String(side)).toObject().value(QLatin1String(key)).toString();
}

// The pair's threads that match, "M10x1.5 6H / M10x1.5 6g" each once.
QString matchingThreads(const QJsonObject& pair) {
  QStringList texts;
  for (const QJsonValue& value : pair.value(QStringLiteral("threads")).toArray()) {
    const QJsonObject relation = value.toObject();
    if (relation.value(QStringLiteral("status")).toString() == QStringLiteral("matching")) {
      texts << QStringLiteral("%1 / %2").arg(threadText(relation, "internal", "text_with_class"),
                                             threadText(relation, "external", "text_with_class"));
    }
  }
  texts.removeDuplicates();
  return texts.join(QStringLiteral(", "));
}

// The pair's threads that differ, "M10x1 in M10x1.5: pitch" each once.
QString mismatchingThreads(const QJsonObject& pair) {
  QStringList texts;
  for (const QJsonValue& value : pair.value(QStringLiteral("threads")).toArray()) {
    const QJsonObject relation = value.toObject();
    if (relation.value(QStringLiteral("status")).toString() != QStringLiteral("mismatching")) {
      continue;
    }
    QStringList differs;
    for (const QJsonValue& parameter : relation.value(QStringLiteral("differs")).toArray()) {
      differs << threadParameter(parameter.toString());
    }
    texts << QObject::tr("%1 in %2: %3", "a thread in another and what differs")
                 .arg(threadText(relation, "external", "text"), threadText(relation, "internal", "text"),
                      differs.join(QStringLiteral(", ")));
  }
  texts.removeDuplicates();
  return texts.join(QStringLiteral("; "));
}

// Why threads of a pair could not be compared or taken off its overlap, in
// the interface language, each once.
QStringList threadNotes(const QJsonObject& pair) {
  QStringList notes;
  for (const QJsonValue& value : pair.value(QStringLiteral("threads")).toArray()) {
    const QString explanation = value.toObject().value(QStringLiteral("explanation")).toString();
    if (!explanation.isEmpty()) {
      notes << modelMessage(explanation);
    }
  }
  for (const QJsonValue& value : pair.value(QStringLiteral("diagnostics")).toArray()) {
    notes << modelMessage(value.toString());
  }
  notes.removeDuplicates();
  return notes;
}

// The accepted overlaps (mitcad#7242).

// A number of a limit, without the zeros at its end.
QString limitText(double value) { return plainDecimal(value, 3); }

// Its state now, in the row's value; an overlap that is there has its
// volume instead.
QString acceptedState(const QString& state) {
  if (state == QStringLiteral("gone")) {
    return QObject::tr("No longer overlaps", "an accepted pair");
  }
  if (state == QStringLiteral("threads")) {
    return QObject::tr("Only its threads overlap", "an accepted pair");
  }
  if (state == QStringLiteral("uncomputed")) {
    return QObject::tr("Not computed", "an accepted pair");
  }
  return QObject::tr("Broken: a body is gone", "an accepted pair");
}

// The pair's two bodies, whichever way round, are these.
bool isOf(const QJsonObject& pair, const QString& a, const QString& b) {
  const QString first = pair.value(QStringLiteral("a")).toString();
  const QString second = pair.value(QStringLiteral("b")).toString();
  return (first == a && second == b) || (first == b && second == a);
}

// A placed body as checkedOrder names it.
QString placeName(const QString& body, const QString& occurrence) { return body + QLatin1Char('@') + occurrence; }

// `entries` by what `keyOf` says of each; equal ones stay as they are.
template <typename KeyOf> QJsonArray sortedBy(const QJsonArray& entries, const KeyOf& keyOf) {
  using Entry = std::pair<decltype(keyOf(QJsonObject())), QJsonValue>;
  std::vector<Entry> keyed;
  keyed.reserve(static_cast<std::size_t>(entries.size()));
  for (const QJsonValue& entry : entries) {
    keyed.emplace_back(keyOf(entry.toObject()), entry);
  }
  std::stable_sort(keyed.begin(), keyed.end(), [](const Entry& x, const Entry& y) { return x.first < y.first; });
  QJsonArray sorted;
  for (const Entry& entry : keyed) {
    sorted.append(entry.second);
  }
  return sorted;
}

} // namespace

QJsonObject acceptedOf(const QJsonObject& pair) {
  const QJsonObject grown = pair.value(QStringLiteral("grown")).toObject();
  return (grown.isEmpty() ? pair : grown).value(QStringLiteral("accepted")).toObject();
}

QString acceptedDetail(const QJsonObject& accepted, const QString& unit) {
  const QString from = accepted.value(QStringLiteral("from")).toString();
  // One text for each case (mitcad#7579). The space before the percent sign
  // is made nonbreaking in the text: the sign is the language's own.
  QString limits;
  if (accepted.value(QStringLiteral("every")).toBool()) {
    limits = from.isEmpty()
                 ? QObject::tr("may grow by %1 % and %2 in depth · every placement of both",
                               "an accepted overlap: percent of the volume, a length")
                 : QObject::tr("may grow by %1 % and %2 in depth · every placement of both · accepted in the design of %3",
                               "an accepted overlap: percent of the volume, a length, a linked component");
  } else {
    limits = from.isEmpty() ? QObject::tr("may grow by %1 % and %2 in depth",
                                          "an accepted overlap: percent of the volume, a length")
                            : QObject::tr("may grow by %1 % and %2 in depth · accepted in the design of %3",
                                          "an accepted overlap: percent of the volume, a length, a linked component");
  }
  limits = unitsJoined(limits, "1");
  const QString volume = limitText(accepted.value(QStringLiteral("volume_limit")).toDouble());
  const QString depth = keptOnOneLine(lengthInUnit(accepted.value(QStringLiteral("depth_limit")).toDouble(), unit));
  limits = from.isEmpty() ? limits.arg(volume, depth) : limits.arg(volume, depth, from);
  // The user's own words before it.
  const QString note = accepted.value(QStringLiteral("note")).toString();
  return note.isEmpty() ? limits : note + QStringLiteral(" · ") + limits;
}

QString grownDetail(const QJsonObject& grown, const QString& volumeNow, const QString& unit,
                    const std::optional<GrownPosition>& at) {
  const QJsonObject accepted = grown.value(QStringLiteral("accepted")).toObject();
  const QJsonArray in = grown.value(QStringLiteral("in")).toArray();
  const auto length = [&unit](const QJsonObject& of) {
    return keptOnOneLine(lengthInUnit(of.value(QStringLiteral("depth")).toDouble(), unit));
  };
  const QString before =
      keptOnOneLine(interferenceVolume(accepted.value(QStringLiteral("volume")).toDouble(), unit));
  const QString now = keptOnOneLine(volumeNow);
  const QString where = at ? keptOnOneLine(at->text) : QString();
  const bool step = at && at->step;
  const bool elsewhere = in.contains(QStringLiteral("place"));
  // A whole text for each case (mitcad#7579): a language orders and joins it
  // as it needs.
  if (in.contains(QStringLiteral("depth"))) {
    const QString deepBefore = length(accepted);
    const QString deepNow = length(grown);
    if (!at) {
      return (elsewhere ? QObject::tr("Grown: accepted %1, now %2; accepted %3 deep, now %4; at another place",
                                      "an overlap's volumes and depths")
                        : QObject::tr("Grown: accepted %1, now %2; accepted %3 deep, now %4",
                                      "an overlap's volumes and depths"))
          .arg(before, now, deepBefore, deepNow);
    }
    QString text;
    if (elsewhere) {
      text = step ? QObject::tr("Grown: accepted %1, now %2; accepted %3 deep, now %4; at another place; at step %5",
                                "an overlap's volumes and depths, a step of a motion study")
                  : QObject::tr("Grown: accepted %1, now %2; accepted %3 deep, now %4; at another place; at %5",
                                "an overlap's volumes and depths, a position of a motion");
    } else {
      text = step ? QObject::tr("Grown: accepted %1, now %2; accepted %3 deep, now %4; at step %5",
                                "an overlap's volumes and depths, a step of a motion study")
                  : QObject::tr("Grown: accepted %1, now %2; accepted %3 deep, now %4; at %5",
                                "an overlap's volumes and depths, a position of a motion");
    }
    return text.arg(before, now, deepBefore, deepNow, where);
  }
  if (!at) {
    return (elsewhere ? QObject::tr("Grown: accepted %1, now %2; at another place", "an overlap's volumes")
                      : QObject::tr("Grown: accepted %1, now %2", "an overlap's volumes"))
        .arg(before, now);
  }
  QString text;
  if (elsewhere) {
    text = step ? QObject::tr("Grown: accepted %1, now %2; at another place; at step %3",
                              "an overlap's volumes, a step of a motion study")
                : QObject::tr("Grown: accepted %1, now %2; at another place; at %3",
                              "an overlap's volumes, a position of a motion");
  } else {
    text = step ? QObject::tr("Grown: accepted %1, now %2; at step %3",
                              "an overlap's volumes, a step of a motion study")
                : QObject::tr("Grown: accepted %1, now %2; at %3", "an overlap's volumes, a position of a motion");
  }
  return text.arg(before, now, where);
}

QJsonObject overlapPair(const QJsonObject& pair) {
  return {{QStringLiteral("a"), interferencePart(pair, QStringLiteral("a"), 0)},
          {QStringLiteral("b"), interferencePart(pair, QStringLiteral("b"), 1)}};
}

QJsonObject withPairChecked(const QJsonObject& answer, const QString& a, const QString& b,
                            const QJsonObject& checked, const QStringList& order) {
  QHash<QString, qsizetype> places;
  for (const QString& place : order) {
    places.insert(place, places.size());
  }
  // Where a check finds a pair: at the earlier of its bodies, then at the
  // later one.
  const auto foundAt = [&places](const QJsonObject& pair) {
    const QJsonArray occurrences = pair.value(QStringLiteral("occurrences")).toArray();
    const auto placeOf = [&places, &pair, &occurrences](const QString& key, int side) {
      return places.value(placeName(pair.value(key).toString(), occurrences.at(side).toString()), places.size());
    };
    const qsizetype first = placeOf(QStringLiteral("a"), 0);
    const qsizetype second = placeOf(QStringLiteral("b"), 1);
    return std::pair<qsizetype, qsizetype>(std::min(first, second), std::max(first, second));
  };
  // The design's own accepted overlaps by their numbers, before the linked
  // designs', which have none.
  const auto numbered = [](const QJsonObject& pair) {
    const QJsonValue id = acceptedOf(pair).value(QStringLiteral("id"));
    return std::pair<bool, double>(id.isUndefined(), id.toDouble());
  };
  QJsonObject merged = answer;
  for (const QString& key :
       {QStringLiteral("pairs"), QStringLiteral("accepted"), QStringLiteral("uncomputed")}) {
    QJsonArray now;
    for (const QJsonValue& entry : checked.value(key).toArray()) {
      if (isOf(entry.toObject(), a, b)) {
        now.append(entry);
      }
    }
    // The new entries where the first old one was.
    QJsonArray entries;
    const auto addNow = [&entries, &now] {
      for (const QJsonValue& entry : std::as_const(now)) {
        entries.append(entry);
      }
      now = QJsonArray();
    };
    for (const QJsonValue& entry : answer.value(key).toArray()) {
      if (isOf(entry.toObject(), a, b)) {
        addNow();
      } else {
        entries.append(entry);
      }
    }
    addNow();
    entries = key == QStringLiteral("accepted") ? sortedBy(entries, numbered) : sortedBy(entries, foundAt);
    if (entries.isEmpty() && key != QStringLiteral("pairs")) {
      merged.remove(key);
    } else {
      merged.insert(key, entries);
    }
  }
  return merged;
}

QStringList checkedOrder(const QJsonArray& instances, const QJsonArray& asked) {
  QStringList order;
  QSet<QString> known;
  const auto add = [&order, &known](const QString& place) {
    if (!known.contains(place)) {
      known.insert(place);
      order << place;
    }
  };
  // Every placement of `body`; without one every instance.
  const auto addPlaced = [&instances, &add](const QString& body) {
    bool found = false;
    for (const QJsonValue& value : instances) {
      const QJsonObject instance = value.toObject();
      const QString uid = instance.value(QStringLiteral("body")).toString();
      // A machined occurrence's piece counts as the body it was cut from.
      if (!body.isEmpty() && instance.value(QStringLiteral("machined_from")).toString(uid) != body) {
        continue;
      }
      QStringList path;
      for (const QJsonValue& occurrence : instance.value(QStringLiteral("path")).toArray()) {
        path << occurrence.toString();
      }
      add(placeName(uid, path.join(QLatin1Char('/'))));
      found = true;
    }
    return found;
  };
  if (asked.isEmpty()) {
    addPlaced(QString());
    return order;
  }
  for (const QJsonValue& value : asked) {
    if (value.isObject()) {
      const QJsonObject placed = value.toObject();
      add(placeName(placed.value(QStringLiteral("body")).toString(),
                    placed.value(QStringLiteral("occurrence")).toString()));
    } else if (!addPlaced(value.toString())) {
      add(placeName(value.toString(), QString())); // its component is placed nowhere
    }
  }
  return order;
}

Inspection interferenceInspection(const QJsonObject& answer, const QString& unit,
                                  const std::function<TopoDS_Shape(const QJsonObject& request)>& overlapOf,
                                  bool showJoints) {
  Inspection result;
  const QJsonArray pairs = answer.value(QStringLiteral("pairs")).toArray();
  const QJsonArray uncomputed = answer.value(QStringLiteral("uncomputed")).toArray();
  const QJsonArray acceptedPairs = answer.value(QStringLiteral("accepted")).toArray();
  // The names of all the pairs together, so that a body has one name in the
  // rows and in the warning.
  QJsonArray named = pairs;
  for (const QJsonValue& pair : uncomputed) {
    named.append(pair);
  }
  for (const QJsonValue& pair : acceptedPairs) {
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
    QString tip;
    QString detail; // Grown (mitcad#7242)
    QJsonObject pair;
  };
  // Shown in the design's length unit (mitcad#3391); the log stays in mm³,
  // a mm design's row as it was.
  const auto shownVolume = [&unit](double volume) { return interferenceVolume(volume, unit); };
  std::vector<PairRow> found;
  // The pairs whose threads differ and those that are threaded joints
  // (mitcad#6575), each group's row names apart.
  Inspection::Group mismatches{QObject::tr("Thread Mismatches"), {}, {}};
  Inspection::Group joints{QObject::tr("Threaded Joints"), {}, {}};
  QSet<QString> mismatchKeys;
  QSet<QString> jointKeys;
  int hiddenJoints = 0;
  QStringList jointLog;
  // Why threads were not compared, by the message, with the pairs' bodies.
  std::vector<std::pair<QString, QJsonArray>> notes;
  QStringList log;
  Selection listed; // every body of a listed pair, at its placement (Isolate)
  for (qsizetype i = 0; i < pairs.size(); ++i) {
    const QJsonObject pair = pairs.at(i).toObject();
    PairRow row;
    row.names = labels[static_cast<std::size_t>(i)];
    for (const SelectionItem& body : interferenceSides(pair)) {
      if (!body.owner.isEmpty() && !row.bodies.contains(body)) {
        row.bodies.append(body);
      }
    }
    for (const QString& note : threadNotes(pair)) {
      const QString message = QStringLiteral("%1 × %2: %3").arg(row.names[0], row.names[1], note);
      auto same = std::find_if(notes.begin(), notes.end(),
                               [&message](const auto& known) { return known.first == message; });
      if (same == notes.end()) {
        same = notes.emplace(notes.end(), message, QJsonArray());
      }
      addPlaces(same->second, pair);
    }
    const QString kind = pair.value(QStringLiteral("kind")).toString();
    // Only a threaded joint (mitcad#6575): no interference.
    if (kind == QStringLiteral("thread")) {
      if (showJoints) {
        Inspection::Value joint;
        joint.name = interferencePairName(row.names, jointKeys);
        joint.value = matchingThreads(pair);
        joint.marks = row.bodies;
        jointLog << QStringLiteral("threaded joint %1 x %2: %3").arg(row.names[0], row.names[1], joint.value);
        joints.values.push_back(std::move(joint));
      } else {
        ++hiddenJoints;
      }
      continue;
    }
    // What is left without the overlap of matching threads; without any, and
    // with the threads not looked at, the whole overlap.
    const double whole = pair.value(QStringLiteral("volume")).toDouble();
    row.volume = pair.value(QStringLiteral("remaining_volume")).toDouble(whole);
    const double excused = pair.value(QStringLiteral("excused_volume")).toDouble();
    row.shownVolume = shownVolume(row.volume);
    // In the order the check found the pairs.
    QString entry = QStringLiteral("%1 x %2: %3").arg(row.names[0], row.names[1], cubicMillimetres(row.volume));
    if (excused > 0.0) {
      entry += QStringLiteral(" (threads %1)").arg(cubicMillimetres(excused));
      row.tip = QObject::tr("The threads %1 share %2 more by design").arg(matchingThreads(pair), keptOnOneLine(shownVolume(excused)));
    }
    if (kind == QStringLiteral("thread_mismatch")) {
      Inspection::Value mismatch;
      mismatch.name = interferencePairName(row.names, mismatchKeys);
      mismatch.value = mismatchingThreads(pair);
      mismatch.marks = row.bodies;
      entry += QStringLiteral(" (thread mismatch %1)").arg(mismatch.value);
      mismatches.values.push_back(std::move(mismatch));
    }
    log << entry;
    // Grown past what is accepted (mitcad#7242).
    row.pair = pair;
    if (const QJsonObject grown = pair.value(QStringLiteral("grown")).toObject(); !grown.isEmpty()) {
      const double before =
          grown.value(QStringLiteral("accepted")).toObject().value(QStringLiteral("volume")).toDouble();
      row.detail = grownDetail(grown, row.shownVolume, unit);
      log.last() += QStringLiteral(" (grown, accepted %1)").arg(cubicMillimetres(before));
      const QString accepted =
          acceptedDetail(grown.value(QStringLiteral("accepted")).toObject(), unit);
      row.tip = row.tip.isEmpty() ? accepted : row.tip + QLatin1Char('\n') + accepted;
    }
    // Where the two placements meet in the design (mitcad#2685).
    QJsonObject request = overlapPair(pair);
    request.insert(QStringLiteral("shape"), QStringLiteral("interference"));
    if (excused > 0.0) {
      request.insert(QStringLiteral("threads"), true);
    }
    row.overlap = overlapOf(request);
    if (!row.overlap.IsNull()) {
      builder.Add(overlaps, row.overlap);
    }
    for (const SelectionItem& body : row.bodies) {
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
  // The answer as text (mitcad#7242, Copy All): a line for each pair.
  QStringList copied;
  const auto copyLine = [&copied](const QStringList& cells) { copied << cells.join(QLatin1Char('\t')); };
  for (const PairRow& row : found) {
    rows << QStringLiteral("<tr><td>%1</td><td>%2</td><td align='right'>%3</td></tr>")
                .arg(row.names[0].toHtmlEscaped(), row.names[1].toHtmlEscaped(), row.shownVolume);
    if (!row.detail.isEmpty()) {
      rows << QStringLiteral("<tr><td colspan='3'>%1</td></tr>").arg(row.detail.toHtmlEscaped());
    }
    Inspection::Value value;
    value.name = interferencePairName(row.names, keys);
    value.value = row.shownVolume;
    value.tip = row.tip;
    value.emphasis = row.overlap;
    value.marks = row.bodies;
    // What the user can do with it (mitcad#7242): a pair of the root's
    // bodies too.
    value.detail = row.detail;
    value.subject = row.pair;
    value.commands << QString::fromLatin1(kAcceptOverlap);
    if (acceptedOf(row.pair).contains(QStringLiteral("id"))) {
      value.commands << QString::fromLatin1(kEditAcceptedOverlap) << QString::fromLatin1(kStopAcceptingOverlap);
    }
    copyLine({value.name, value.value, withPlainSpaces(row.detail)});
    result.values.push_back(std::move(value));
  }
  // The accepted overlaps (mitcad#7242), folded under the pairs.
  Inspection::Group acceptedGroup{QString(), {}, {}};
  acceptedGroup.folded = true;
  acceptedGroup.key = QStringLiteral("accepted");
  QSet<QString> acceptedKeys;
  QStringList acceptedLog;
  int acceptedNow = 0;
  bool own = false; // one of this design's, that can be changed here
  for (qsizetype i = 0; i < acceptedPairs.size(); ++i) {
    const QJsonObject pair = acceptedPairs.at(i).toObject();
    const QJsonObject accepted = acceptedOf(pair);
    const std::array<QString, 2>& names = labels[static_cast<std::size_t>(pairs.size() + uncomputed.size() + i)];
    const QString state = pair.value(QStringLiteral("state")).toString();
    Inspection::Value value;
    value.name = interferencePairName(names, acceptedKeys);
    QString logged = state;
    if (state == QStringLiteral("accepted")) {
      ++acceptedNow;
      const double volume = pair.value(QStringLiteral("remaining_volume"))
                                .toDouble(pair.value(QStringLiteral("volume")).toDouble());
      value.value = shownVolume(volume);
      value.tip = QObject::tr("%1 deep; accepted at %2 and %3 deep", "an overlap: depth, volume, depth")
                      .arg(keptOnOneLine(lengthInUnit(pair.value(QStringLiteral("depth")).toDouble(), unit)),
                           keptOnOneLine(shownVolume(accepted.value(QStringLiteral("volume")).toDouble())),
                           keptOnOneLine(lengthInUnit(accepted.value(QStringLiteral("depth")).toDouble(), unit)));
      logged = cubicMillimetres(volume);
      // Threads that differ are told whether the rest is accepted or not.
      if (pair.value(QStringLiteral("kind")).toString() == QStringLiteral("thread_mismatch")) {
        Inspection::Value mismatch;
        mismatch.name = interferencePairName(names, mismatchKeys);
        mismatch.value = mismatchingThreads(pair);
        for (const SelectionItem& body : interferenceSides(pair)) {
          mismatch.marks.append(body);
        }
        logged += QStringLiteral(" (thread mismatch %1)").arg(mismatch.value);
        mismatches.values.push_back(std::move(mismatch));
      }
    } else {
      value.value = acceptedState(state);
    }
    value.detail = acceptedDetail(accepted, unit);
    if (state != QStringLiteral("broken")) {
      for (const SelectionItem& body : interferenceSides(pair)) {
        if (!body.owner.isEmpty() && !value.marks.contains(body)) {
          value.marks.append(body);
        }
      }
    } else {
      // Its bodies cannot be drawn; the row is chosen all the same.
      value.marks.append(interferenceSides(pair)[0]);
    }
    if (accepted.contains(QStringLiteral("id"))) {
      own = true;
      value.subject = pair;
      value.commands << QString::fromLatin1(kEditAcceptedOverlap) << QString::fromLatin1(kStopAcceptingOverlap);
    }
    copyLine({value.name, value.value, withPlainSpaces(value.detail)});
    acceptedLog << QStringLiteral("accepted %1 x %2: %3").arg(names[0], names[1], logged);
    acceptedGroup.values.push_back(std::move(value));
  }
  //: %n: how many overlaps the design accepts as meant (the Interference panel's group)
  acceptedGroup.title = QObject::tr("Accepted (%n)", "overlaps", static_cast<int>(acceptedPairs.size()));
  // The pairs without an answer (mitcad#6392): a warning, no rows.
  if (!uncomputed.isEmpty()) {
    const auto firstLeft = labels.begin() + static_cast<std::ptrdiff_t>(pairs.size());
    const std::vector<std::array<QString, 2>> names(firstLeft,
                                                    firstLeft + static_cast<std::ptrdiff_t>(uncomputed.size()));
    result.notices.append(uncomputedNotice(uncomputed, names));
    for (const std::array<QString, 2>& pair : names) {
      log << QStringLiteral("%1 x %2: not computed").arg(pair[0], pair[1]);
    }
  }
  for (const auto& [message, places] : notes) {
    result.notices.append(QJsonObject{{QStringLiteral("level"), QStringLiteral("warning")},
                                      {QStringLiteral("message"), message},
                                      {QStringLiteral("places"), places}});
  }
  const int bodies = answer.value(QStringLiteral("bodies")).toInt();
  if (!found.empty()) {
    // The text too (the panel's state for an agent), in the rows' order.
    result.text = QObject::tr("%n interference(s):", nullptr, static_cast<int>(found.size())) +
                  QStringLiteral("<table width='100%'>%1</table>").arg(rows.join(QString()));
    result.shape = overlaps;
    result.red = true;
    result.columns = {QObject::tr("Pair"), QObject::tr("Volume")};
    result.sortable = true;
    if (!listed.isEmpty()) {
      result.actions.push_back({QObject::tr("Isolate"),
                                QObject::tr("Shows only the bodies of the listed pairs until Unisolate"), listed});
    }
  } else if (acceptedNow > 0) {
    // Never only that there is none (mitcad#7242).
    if (uncomputed.isEmpty()) {
      result.text = QObject::tr("No interference. %n overlap(s) accepted.", nullptr, acceptedNow);
      log << QStringLiteral("none");
    } else {
      result.text = QObject::tr("%n overlap(s) accepted, no other found.", nullptr, acceptedNow);
    }
    result.summary = result.text;
  } else if (uncomputed.isEmpty()) {
    result.text = QObject::tr("No interference between %1 bodies.").arg(bodies);
    log << QStringLiteral("none");
    if (!acceptedPairs.isEmpty()) {
      result.summary = result.text;
    }
  } else if (static_cast<qint64>(bodies) * (bodies - 1) / 2 > uncomputed.size()) {
    result.text = QObject::tr("The other pairs of the %1 bodies do not overlap.").arg(bodies);
    if (!acceptedPairs.isEmpty()) {
      result.summary = result.text;
    }
  }
  if (!result.text.isEmpty() && found.empty()) {
    copied.prepend(result.text);
  }
  log << acceptedLog;
  // The threads' groups (mitcad#6575), in the text too. The joints left out
  // are counted: in the text where nothing else is listed, else in their
  // group.
  const auto addGroup = [&result](Inspection::Group group) {
    if (group.values.empty()) {
      return;
    }
    QStringList lines;
    for (const Inspection::Value& value : group.values) {
      lines << QStringLiteral("<tr><td>%1</td><td>%2</td></tr>")
                   .arg(value.name.toHtmlEscaped(), value.value.toHtmlEscaped());
      if (!value.detail.isEmpty()) {
        lines << QStringLiteral("<tr><td colspan='2'>%1</td></tr>").arg(value.detail.toHtmlEscaped());
      }
    }
    result.text += QStringLiteral("<p>%1</p><table width='100%'>%2</table>").arg(group.title, lines.join(QString()));
    result.groups.push_back(std::move(group));
  };
  // The commands of the rows (mitcad#7242): the pairs' under the list, the
  // accepted ones' in their group, the first.
  if (!found.empty()) {
    result.rowCommands.push_back({QString::fromLatin1(kAcceptOverlap), QObject::tr("Accept Overlap…"),
                                  QObject::tr("Lists the chosen pairs as meant until their overlap grows"), true, -1});
  }
  if (own || std::any_of(result.values.cbegin(), result.values.cend(), [](const Inspection::Value& value) {
        return value.commands.contains(QString::fromLatin1(kStopAcceptingOverlap));
      })) {
    // Without a group of accepted ones only a grown pair's: under the list.
    const int group = own ? 0 : -1;
    result.rowCommands.push_back({QString::fromLatin1(kEditAcceptedOverlap), QObject::tr("Edit…"),
                                  QObject::tr("Changes the accepted overlap's note and limits"), false, group});
    result.rowCommands.push_back({QString::fromLatin1(kStopAcceptingOverlap), QObject::tr("Stop Accepting"),
                                  QObject::tr("Lists the chosen pairs as interferences again"), true, group});
  }
  if (!found.empty() || !acceptedPairs.isEmpty()) {
    result.copyText = copied.join(QLatin1Char('\n'));
  }
  addGroup(std::move(acceptedGroup));
  addGroup(std::move(mismatches));
  if (hiddenJoints > 0) {
    log << QStringLiteral("threaded joints: %1 hidden").arg(hiddenJoints);
    if (found.empty()) {
      const QString hidden = QObject::tr("%n threaded joint(s) hidden.", nullptr, hiddenJoints);
      result.text = result.text.isEmpty() ? hidden : result.text + QStringLiteral("<br>") + hidden;
    } else {
      Inspection::Value count;
      count.name = QObject::tr("Hidden", "threaded joints not listed");
      count.value = QString::number(hiddenJoints);
      joints.values.push_back(std::move(count));
    }
  }
  log << jointLog;
  addGroup(std::move(joints));
  result.log = log.join(QStringLiteral("; "));
  return result;
}

} // namespace mitcad
