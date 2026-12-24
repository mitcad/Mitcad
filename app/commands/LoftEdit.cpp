// SPDX-License-Identifier: MIT
#include "LoftEdit.hpp"

#include <QObject>
#include <QStringList>

namespace mitcad::cmd {
namespace {

const QString kPanelChain = QStringLiteral("panel_chain");
const QString kPaths = QStringLiteral("paths");
const QString kChain = QStringLiteral("chain");
const QString kReversed = QStringLiteral("reversed");

// A pick as a key: what SelectionItem::operator== compares.
QString itemKey(const SelectionItem& item) {
  const QChar unit(0x1f);
  return QString::number(static_cast<unsigned>(item.kind)) + unit + item.owner + unit + item.name + unit +
         item.occurrence;
}

// A path's picks as one key, in their order.
QString pathKey(const Selection& picks) {
  QStringList keys;
  for (const SelectionItem& item : picks) {
    keys << itemKey(item);
  }
  return keys.join(QChar(0x1e));
}

// What `kept` holds of the path of `picks`; empty when nothing.
QJsonObject keptPath(const QJsonObject& kept, const Selection& picks) {
  if (picks.isEmpty()) {
    return QJsonObject();
  }
  return kept.value(kPaths).toObject().value(pathKey(picks)).toObject();
}

// Whether a saved path is of fixed geometry (a line, a helix, fixed
// curves) rather than of curves or edges a panel could pick.
bool fixedPath(const QJsonValue& path) {
  const QJsonObject o = path.toObject();
  for (const char* key : {"curves", "curve", "edges", "openings", "feature", "spatial_sketch"}) {
    if (o.contains(QLatin1String(key))) {
      return false;
    }
  }
  return true;
}

} // namespace

void keepPathFlags(QJsonObject& kept, const Selection& picks, const QJsonValue& path) {
  if (picks.isEmpty() || !path.isObject()) {
    return;
  }
  const QJsonObject o = path.toObject();
  QJsonObject paths = kept.value(kPaths).toObject();
  paths.insert(pathKey(picks),
               QJsonObject{{kChain, o.value(kChain).toBool()},
                           // A planar sketch's path; a 3D sketch's keeps its
                           // direction by keepPathDirection.
                           {kReversed, o.contains(QStringLiteral("sketch")) && o.value(kReversed).toBool()}});
  kept.insert(kPaths, paths);
}

void keepPanelChain(QJsonObject& kept, bool chain) { kept.insert(kPanelChain, chain); }

bool pathChainFlag(const QJsonObject& kept, const Selection& picks, bool panelChain) {
  if (!kept.contains(kPanelChain) || kept.value(kPanelChain).toBool() != panelChain) {
    return panelChain;
  }
  const QJsonObject path = keptPath(kept, picks);
  return path.isEmpty() ? panelChain : path.value(kChain).toBool();
}

bool pathSavedChain(const QJsonObject& kept, const Selection& picks) {
  return keptPath(kept, picks).value(kChain).toBool();
}

void addKeptReversed(QJsonValue& path, const QJsonObject& kept, const Selection& picks) {
  if (!path.isObject()) {
    return;
  }
  QJsonObject o = path.toObject();
  if (!o.contains(QStringLiteral("sketch")) || o.value(kReversed).toBool() ||
      !keptPath(kept, picks).value(kReversed).toBool()) {
    return;
  }
  o.insert(kReversed, true);
  path = o;
}

QJsonArray sectionGroupKeys(const QVector<Selection>& groups) {
  QJsonArray result;
  for (const Selection& group : groups) {
    QJsonArray keys;
    for (const SelectionItem& item : group) {
      keys.append(itemKey(item));
    }
    if (!keys.isEmpty()) {
      result.append(keys);
    }
  }
  return result;
}

QVector<Selection> keptSectionGroups(const Selection& picks, const QJsonArray& kept,
                                     const std::function<QVector<Selection>(const Selection&)>& group) {
  QVector<QStringList> sections;
  for (const QJsonValue& value : kept) {
    QStringList keys;
    for (const QJsonValue& key : value.toArray()) {
      keys << key.toString();
    }
    if (!keys.isEmpty()) {
      sections.append(keys);
    }
  }
  QStringList keys;
  for (const SelectionItem& item : picks) {
    keys << itemKey(item);
  }
  const qsizetype count = keys.size();
  // The length of the longest saved section found whole from pick `at`.
  const auto savedAt = [&sections, &keys, count](qsizetype at) {
    qsizetype best = 0;
    for (const QStringList& section : sections) {
      const qsizetype length = section.size();
      if (length <= best || at + length > count) {
        continue;
      }
      bool same = true;
      for (qsizetype k = 0; k < length && same; ++k) {
        same = keys.at(at + k) == section.at(k);
      }
      if (same) {
        best = length;
      }
    }
    return best;
  };
  const auto grouped = [&group](const Selection& run) {
    return group ? group(run) : QVector<Selection>{run};
  };
  QVector<Selection> result;
  qsizetype i = 0;
  // Picks before the first saved section, as a new loft groups them.
  Selection before;
  while (i < count && savedAt(i) == 0) {
    before.append(picks.at(i++));
  }
  if (!before.isEmpty()) {
    result += grouped(before);
  }
  while (i < count) {
    const qsizetype length = savedAt(i);
    const Selection section = picks.mid(i, length);
    i += length;
    Selection added;
    while (i < count && savedAt(i) == 0) {
      added.append(picks.at(i++));
    }
    if (added.isEmpty()) {
      result.append(section);
    } else {
      result += grouped(section + added);
    }
  }
  return result;
}

bool loftPanelEdits(const QJsonObject& feature, LoftPanel panel) {
  return feature.value(QStringLiteral("surface")).toBool() == (panel == LoftPanel::Surface);
}

QString loftEditBlocker(const QJsonObject& feature, LoftPanel panel, const LoftInputChecks& checks) {
  const bool solid = panel == LoftPanel::Solid;
  const QJsonArray sections = feature.value(QStringLiteral("sections")).toArray();
  for (qsizetype i = 0; i < sections.size(); ++i) {
    const QJsonObject section = sections.at(i).toObject();
    if (!checks.section || checks.section(section)) {
      continue;
    }
    const QString type = section.value(QStringLiteral("type")).toString();
    const int n = static_cast<int>(i) + 1;
    if (type == QStringLiteral("point")) {
      return solid ? QObject::tr("Profile %1 is a point the panel cannot pick.").arg(n)
                   : QObject::tr("Section %1 is a point the panel cannot pick.").arg(n);
    }
    if (type == QStringLiteral("profile_curves")) {
      return solid ? QObject::tr("Profile %1 is a profile of curves the panel cannot show: its curves are chained "
                                 "differently or keep only portions of curves.")
                         .arg(n)
                   : QObject::tr("Section %1 is a profile of curves, which the panel cannot show.").arg(n);
    }
    if (type == QStringLiteral("edges")) {
      return QObject::tr("Section %1 is a chain of edges the panel cannot show.").arg(n);
    }
    if (type == QStringLiteral("curves")) {
      return QObject::tr("Section %1 holds sketch curves the panel cannot show.").arg(n);
    }
    return solid ? QObject::tr("Profile %1 is an input the panel cannot show.").arg(n)
                 : QObject::tr("Section %1 is an input the panel cannot show.").arg(n);
  }
  const QJsonArray rails = feature.value(QStringLiteral("rails")).toArray();
  for (qsizetype i = 0; i < rails.size(); ++i) {
    if (!checks.rail || checks.rail(rails.at(i))) {
      continue;
    }
    const int n = static_cast<int>(i) + 1;
    return fixedPath(rails.at(i))
               ? QObject::tr("Rail %1 is a path of fixed geometry, which the panel cannot pick.").arg(n)
               : QObject::tr("Rail %1 holds curves or edges the panel cannot show.").arg(n);
  }
  const QJsonValue centerline = feature.value(QStringLiteral("centerline"));
  if (centerline.isObject() && checks.centerline && !checks.centerline(centerline)) {
    return fixedPath(centerline)
               ? QObject::tr("The centerline is a path of fixed geometry, which the panel cannot pick.")
               : QObject::tr("The centerline holds curves or edges the panel cannot show.");
  }
  return QString();
}

QString keptSectionWhat(const QJsonObject& section) {
  const QString type = section.value(QStringLiteral("type")).toString();
  if (type == QStringLiteral("point")) {
    return QStringLiteral("fixed_point");
  }
  if (type == QStringLiteral("profile_curves")) {
    return QStringLiteral("profile_curves");
  }
  if (type == QStringLiteral("curves") || type == QStringLiteral("edges")) {
    return QStringLiteral("curves");
  }
  return QStringLiteral("section");
}

QString keptPathWhat(const QJsonValue& path) {
  return fixedPath(path) ? QStringLiteral("fixed_path") : QStringLiteral("curves");
}

SelectionItem keptSection(const QJsonObject& section) { return keptInputItem(section, keptSectionWhat(section)); }

SelectionItem keptPath(const QJsonValue& path) { return keptInputItem(path, keptPathWhat(path)); }

QJsonValue keptAlone(const Selection& picks) {
  if (picks.size() != 1 || !isKeptInput(picks.first())) {
    return QJsonValue(QJsonValue::Undefined);
  }
  return keptInputValue(picks.first());
}

Selection withoutKept(const Selection& picks) {
  Selection result;
  for (const SelectionItem& item : picks) {
    if (!isKeptInput(item)) {
      result.append(item);
    }
  }
  return result;
}

} // namespace mitcad::cmd
