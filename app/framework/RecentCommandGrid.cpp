// SPDX-License-Identifier: MIT
#include "RecentCommandGrid.hpp"

#include "CommandSearchRank.hpp"

#include <algorithm>
#include <climits>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QMetaType>
#include <QSettings>
#include <QVariant>
#include <QtLogging>

namespace mitcad {
namespace {

// The ids of a settings value: a string of ids joined by commas, or a list
// (an INI file's unquoted "a,b", a platform store's string list).
QStringList idsOf(const QVariant& value) {
  const QStringList parts = value.metaType().id() == QMetaType::QStringList ? value.toStringList()
                                                                            : QStringList{value.toString()};
  QStringList ids;
  for (const QString& part : parts) {
    for (const QString& id : part.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
      const QString trimmed = id.trimmed();
      if (!trimmed.isEmpty()) {
        ids.append(trimmed);
      }
    }
  }
  return ids;
}

QString countsGroup() {
  return QStringLiteral("recentCommandCounts");
}

} // namespace

QString RecentCommandPins::settingsKey() {
  return QStringLiteral("recentCommandPins");
}

RecentCommandPins RecentCommandPins::load(const Resolve& resolve) {
  RecentCommandPins pins;
  QSettings settings;
  const QStringList ids = idsOf(settings.value(settingsKey()));
  bool changed = false;
  for (const QString& id : ids) {
    const QString command = resolve ? resolve(id) : id;
    if (command.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Recent command pins: dropped %1: no such command").arg(id);
      changed = true;
      continue;
    }
    if (command != id || pins.m_pins.contains(command)) {
      changed = true;
    }
    if (!pins.m_pins.contains(command)) {
      pins.m_pins.append(command);
    }
  }
  if (changed) {
    pins.save();
  }
  return pins;
}

bool RecentCommandPins::pin(const QString& id) {
  if (id.isEmpty() || isPinned(id)) {
    return false;
  }
  m_pins.append(id);
  save();
  return true;
}

bool RecentCommandPins::unpin(const QString& id) {
  if (!m_pins.removeOne(id)) {
    return false;
  }
  save();
  return true;
}

bool RecentCommandPins::move(const QString& id, int index) {
  const int from = static_cast<int>(m_pins.indexOf(id));
  if (from < 0) {
    return false;
  }
  const int to = std::clamp(index, 0, static_cast<int>(m_pins.size()) - 1);
  if (to == from) {
    return false;
  }
  m_pins.move(from, to);
  save();
  return true;
}

void RecentCommandPins::save() const {
  QSettings settings;
  if (m_pins.isEmpty()) {
    settings.remove(settingsKey());
  } else {
    settings.setValue(settingsKey(), m_pins.join(QLatin1Char(',')));
  }
}

namespace search {

QString recentCommandOrderKey() {
  return QStringLiteral("recentCommandOrder");
}

RecentOrder recentCommandOrder() {
  return QSettings().value(recentCommandOrderKey()).toString() == QLatin1String("mostUsed") ? RecentOrder::MostUsed
                                                                                           : RecentOrder::Newest;
}

void setRecentCommandOrder(RecentOrder order) {
  QSettings settings;
  if (order == RecentOrder::MostUsed) {
    settings.setValue(recentCommandOrderKey(), QStringLiteral("mostUsed"));
  } else {
    // The default: no key.
    settings.remove(recentCommandOrderKey());
  }
}

namespace {

QHash<QString, int> countsIn(const QString& group) {
  QHash<QString, int> counts;
  QSettings settings;
  settings.beginGroup(group);
  for (const QString& id : settings.childKeys()) {
    bool number = false;
    const int count = settings.value(id).toInt(&number);
    if (number && count > 0) {
      counts.insert(id, count);
    }
  }
  settings.endGroup();
  return counts;
}

void countIn(const QString& group, const QString& id, QSettings& settings) {
  if (id.isEmpty() || id.contains(QLatin1Char('/'))) {
    return;
  }
  const QString key = group + QLatin1Char('/') + id;
  const int count = std::max(0, settings.value(key).toInt());
  settings.setValue(key, count < INT_MAX ? count + 1 : count);
}

// The sketch's own counts (mitcad#4127).
QString sketchCountsGroup() {
  return QStringLiteral("recentSketchCommandCounts");
}

} // namespace

QHash<QString, int> recentCommandCounts() {
  return countsIn(countsGroup());
}

void countRecentStart(const QString& id, QSettings& settings) {
  countIn(countsGroup(), id, settings);
}

QHash<QString, int> recentSketchCommandCounts() {
  return countsIn(sketchCountsGroup());
}

void countRecentSketchStart(const QString& id, QSettings& settings) {
  countIn(sketchCountsGroup(), id, settings);
}

void rememberStart(const QString& id, bool sketchEditing) {
  // The search itself would head its own empty list.
  if (id == QLatin1String("tools.search") || id == QLatin1String("tools.recent")) {
    return;
  }
  // One object: it writes the file when it goes, with every value set.
  QSettings settings;
  rememberRecentCommand(id, settings);
  if (recordsRecentStart(id, sketchEditing)) {
    rememberRecentListCommand(id, settings);
    countRecentStart(id, settings);
  }
  if (recordsRecentSketchStart(id, sketchEditing)) {
    rememberRecentSketchCommand(id, settings);
    countRecentSketchStart(id, settings);
  }
}

QStringList recentGrid(const QStringList& used, const QStringList& pinned, const QHash<QString, int>& counts,
                       RecentOrder order) {
  QStringList grid;
  for (const QString& id : used) {
    if (!id.isEmpty() && !pinned.contains(id) && !grid.contains(id)) {
      grid.append(id);
    }
  }
  if (order == RecentOrder::MostUsed) {
    // Stable: equal counts keep the newest first.
    std::vector<std::pair<int, QString>> ranked;
    ranked.reserve(static_cast<size_t>(grid.size()));
    for (const QString& id : std::as_const(grid)) {
      ranked.emplace_back(counts.value(id, 0), id);
    }
    std::stable_sort(ranked.begin(), ranked.end(),
                     [](const auto& a, const auto& b) { return a.first > b.first; });
    grid.clear();
    for (const auto& entry : ranked) {
      grid.append(entry.second);
    }
  }
  return grid;
}

int gridRows(int count) {
  return count <= 0 ? 0 : (count + kGridColumns - 1) / kGridColumns;
}

int gridRowsShown(int count) {
  return std::min(gridRows(count), kGridRowsShown);
}

QRect placeInArea(const QRect& wanted, const QRect& area) {
  if (area.isEmpty()) {
    return wanted;
  }
  QRect placed(wanted.topLeft(), QSize(std::min(wanted.width(), area.width()), std::min(wanted.height(), area.height())));
  if (placed.right() > area.right()) {
    placed.moveRight(area.right());
  }
  if (placed.bottom() > area.bottom()) {
    placed.moveBottom(area.bottom());
  }
  if (placed.left() < area.left()) {
    placed.moveLeft(area.left());
  }
  if (placed.top() < area.top()) {
    placed.moveTop(area.top());
  }
  return placed;
}

QString iconToolTip(const QString& name, const QString& place, const QString& why) {
  const QString tip = place.isEmpty() ? name : QCoreApplication::translate("CommandSearch", "%1 (%2)").arg(name, place);
  return why.isEmpty() ? tip : tip + QLatin1Char('\n') + why;
}

} // namespace search
} // namespace mitcad
