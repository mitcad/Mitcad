// SPDX-License-Identifier: MIT
#include "ToolbarPins.hpp"

#include <algorithm>
#include <iterator>
#include <utility>
#include <vector>

#include <QtLogging>

#include "CommandLayout.hpp"

namespace mitcad {

namespace {

// What separates the command from the group in a pin that names its
// group ("solid.draft@CREATE"); neither command ids nor group keys have it.
constexpr QChar kGroupSeparator = QLatin1Char('@');

// Every toolbar group that holds the command ("SOLID/MODIFY"); without
// them, its home alone.
QStringList placesOf(const ToolbarPins::Command& command) {
  if (!command.places.isEmpty()) {
    return command.places;
  }
  if (command.tab.isEmpty() || command.group.isEmpty()) {
    return {};
  }
  return {command.tab + QLatin1Char('/') + command.group};
}

} // namespace

ToolbarPins ToolbarPins::load(const Resolve& resolve, CommandLayoutStore* store) {
  ToolbarPins pins;
  pins.m_resolve = resolve;
  pins.m_store = store != nullptr ? store : &CommandLayoutStore::instance();
  const QStringList tabs = pins.m_store->pinTabs();
  // A pin added to a tab's pins once.
  const auto keep = [&pins](const QString& tab, const QString& id, const QString& group) {
    QList<Pin>& kept = pins.m_pins[tab];
    const bool found = std::any_of(kept.cbegin(), kept.cend(),
                                   [&id, &group](const Pin& each) { return each.id == id && each.group == group; });
    if (!found) {
      kept.append(Pin{id, group});
    }
  };
  // The commands kept under another tab than their own: (own tab, id),
  // added at the end of their own tab's pins once all are read.
  std::vector<std::pair<QString, Command>> moved;
  for (const QString& tab : tabs) {
    for (const QString& raw : pins.m_store->pins(tab)) {
      const qsizetype separator = raw.indexOf(kGroupSeparator);
      const QString id = separator < 0 ? raw : raw.left(separator);
      const QString group = separator < 0 ? QString() : raw.mid(separator + 1);
      const Command command = resolve ? resolve(id) : Command{id, tab, QString(), {}};
      if (command.id.isEmpty()) {
        qInfo().noquote() << QStringLiteral("Toolbar pins: dropped %1 from %2: no such command").arg(id, tab);
        continue;
      }
      if (!group.isEmpty()) {
        const QString place = tab + QLatin1Char('/') + group;
        if (placesOf(command).contains(place)) {
          keep(tab, command.id, group);
          continue;
        }
        // The group no longer holds it (a later default, a layout
        // imported): the pin goes to the command's home.
        qInfo().noquote() << QStringLiteral("Toolbar pins: moved %1 from %2 to its home group").arg(command.id, place);
      }
      const QString own = command.tab.isEmpty() ? tab : command.tab;
      if (own != tab) {
        qInfo().noquote() << QStringLiteral("Toolbar pins: moved %1 from %2 to %3").arg(command.id, tab, own);
        moved.emplace_back(own, command);
        continue;
      }
      keep(tab, command.id, command.group);
    }
  }
  for (const auto& [own, command] : moved) {
    keep(own, command.id, command.group);
  }
  // A tab whose every pin was dropped has no list.
  for (auto it = pins.m_pins.begin(); it != pins.m_pins.end();) {
    it = it->isEmpty() ? pins.m_pins.erase(it) : std::next(it);
  }
  // Saved again where what is kept differs from what was read.
  QStringList changed = tabs;
  for (const QString& tab : pins.m_pins.keys()) {
    if (!changed.contains(tab)) {
      changed.append(tab);
    }
  }
  for (const QString& tab : std::as_const(changed)) {
    if (pins.stored(tab) != pins.m_store->pins(tab)) {
      pins.save(tab);
    }
  }
  return pins;
}

QString ToolbarPins::entry(const QString& id, const QString& group) {
  return group.isEmpty() ? id : id + kGroupSeparator + group;
}

QStringList ToolbarPins::pins(const QString& tab) const {
  QStringList ids;
  for (const Pin& each : m_pins.value(tab)) {
    if (!ids.contains(each.id)) {
      ids.append(each.id);
    }
  }
  return ids;
}

QStringList ToolbarPins::pins(const QString& tab, const QString& group) const {
  QStringList ids;
  if (!m_resolve || group.isEmpty()) {
    return ids;
  }
  for (const Pin& each : m_pins.value(tab)) {
    if (each.group == group) {
      ids.append(each.id);
    }
  }
  return ids;
}

bool ToolbarPins::isPinned(const QString& tab, const QString& id) const {
  const QList<Pin> list = m_pins.value(tab);
  return std::any_of(list.cbegin(), list.cend(), [&id](const Pin& each) { return each.id == id; });
}

bool ToolbarPins::isPinned(const QString& tab, const QString& group, const QString& id) const {
  return indexOf(tab, group, id) >= 0;
}

bool ToolbarPins::pin(const QString& tab, const QString& id) { return pin(tab, homeGroup(tab, id), id); }

bool ToolbarPins::pin(const QString& tab, const QString& group, const QString& id) {
  if (id.isEmpty() || isPinned(tab, group, id)) {
    return false;
  }
  // Only in a group that holds the command.
  if (m_resolve && !group.isEmpty() && !placesOf(m_resolve(id)).contains(tab + QLatin1Char('/') + group)) {
    return false;
  }
  m_pins[tab].append(Pin{id, group});
  save(tab);
  return true;
}

bool ToolbarPins::unpin(const QString& tab, const QString& id) {
  const auto found = m_pins.find(tab);
  if (found == m_pins.end() || found->removeIf([&id](const Pin& each) { return each.id == id; }) == 0) {
    return false;
  }
  if (found->isEmpty()) {
    m_pins.erase(found);
  }
  save(tab);
  return true;
}

bool ToolbarPins::unpin(const QString& tab, const QString& group, const QString& id) {
  const int at = indexOf(tab, group, id);
  if (at < 0) {
    return false;
  }
  const auto found = m_pins.find(tab);
  found->removeAt(at);
  if (found->isEmpty()) {
    m_pins.erase(found);
  }
  save(tab);
  return true;
}

bool ToolbarPins::move(const QString& tab, const QString& id, int index) {
  const auto found = m_pins.find(tab);
  if (found == m_pins.end()) {
    return false;
  }
  const auto first = std::find_if(found->cbegin(), found->cend(), [&id](const Pin& each) { return each.id == id; });
  if (first == found->cend()) {
    return false;
  }
  const int from = static_cast<int>(std::distance(found->cbegin(), first));
  const int to = std::clamp(index, 0, static_cast<int>(found->size()) - 1);
  if (to == from) {
    return false;
  }
  found->move(from, to);
  save(tab);
  return true;
}

bool ToolbarPins::moveInGroup(const QString& tab, const QString& id, int index) {
  return moveInGroup(tab, homeGroup(tab, id), id, index);
}

bool ToolbarPins::moveInGroup(const QString& tab, const QString& group, const QString& id, int index) {
  const int from = indexOf(tab, group, id);
  if (from < 0) {
    return false;
  }
  // The group's other pins; the command goes before the one at `index`,
  // or after the last of them.
  QStringList others = pins(tab, group);
  if (!others.removeOne(id) || others.isEmpty()) {
    return false;
  }
  QList<Pin> without = m_pins.value(tab);
  without.removeAt(from);
  const auto indexIn = [&without, &group](const QString& other) {
    for (int i = 0; i < static_cast<int>(without.size()); ++i) {
      if (without.at(i).id == other && without.at(i).group == group) {
        return i;
      }
    }
    return -1;
  };
  const int at = std::clamp(index, 0, static_cast<int>(others.size()));
  const int to = at < static_cast<int>(others.size()) ? indexIn(others.at(at)) : indexIn(others.last()) + 1;
  if (to == from) {
    return false;
  }
  m_pins[tab].move(from, to);
  save(tab);
  return true;
}

bool ToolbarPins::carry(LayoutUserLayer* layer, const QString& tab, const QString& id, const QString& from,
                        const QString& to, bool keep) const {
  if (layer == nullptr) {
    return false;
  }
  const bool pinned = isPinned(tab, from, id);
  QStringList list = stored(tab, id);
  if (pinned) {
    const qsizetype at = list.indexOf(entry(id, from));
    const QString target = entry(id, to);
    const bool hasTarget = to.isEmpty() || list.contains(target);
    if (keep) {
      if (!hasTarget) {
        list.append(target);
      }
    } else if (at >= 0 && !hasTarget) {
      list[at] = target;
    } else if (at >= 0) {
      list.removeAt(at);
    }
  }
  if (list.isEmpty()) {
    layer->pins.remove(tab);
  } else {
    layer->pins.insert(tab, list);
  }
  return pinned;
}

int ToolbarPins::clearGroup(LayoutUserLayer* layer, const QString& tab, const QString& group) const {
  if (layer == nullptr) {
    return 0;
  }
  int removed = 0;
  QStringList list;
  for (const Pin& each : m_pins.value(tab)) {
    if (!group.isEmpty() && each.group == group) {
      ++removed;
      continue;
    }
    list.append(entry(each.id, each.group));
  }
  if (list.isEmpty()) {
    layer->pins.remove(tab);
  } else {
    layer->pins.insert(tab, list);
  }
  return removed;
}

bool ToolbarPins::groupResettable(const LayoutUserLayer& layer, const QString& tab, const QString& group) const {
  return layer.groupChanged(tab, group) || !pins(tab, group).isEmpty();
}

QString ToolbarPins::homeGroup(const QString& tab, const QString& id) const {
  if (!m_resolve) {
    return QString();
  }
  const Command command = m_resolve(id);
  return command.tab.isEmpty() || command.tab == tab ? command.group : QString();
}

QStringList ToolbarPins::stored(const QString& tab, const QString& qualify) const {
  QStringList entries;
  for (const Pin& each : m_pins.value(tab)) {
    entries.append(storedEntry(tab, each, !qualify.isEmpty() && each.id == qualify));
  }
  return entries;
}

QString ToolbarPins::storedEntry(const QString& tab, const Pin& kept, bool qualify) const {
  if (kept.group.isEmpty()) {
    return kept.id;
  }
  if (qualify || !m_resolve) {
    return entry(kept.id, kept.group);
  }
  const Command command = m_resolve(kept.id);
  const QString prefix = tab + QLatin1Char('/');
  const QStringList places = placesOf(command);
  const auto onTab = std::count_if(places.cbegin(), places.cend(),
                                   [&prefix](const QString& place) { return place.startsWith(prefix); });
  return command.tab == tab && command.group == kept.group && onTab == 1 ? kept.id : entry(kept.id, kept.group);
}

int ToolbarPins::indexOf(const QString& tab, const QString& group, const QString& id) const {
  const auto found = m_pins.constFind(tab);
  if (found == m_pins.cend()) {
    return -1;
  }
  for (int i = 0; i < static_cast<int>(found->size()); ++i) {
    if (found->at(i).id == id && found->at(i).group == group) {
      return i;
    }
  }
  return -1;
}

void ToolbarPins::save(const QString& tab) const {
  if (m_store != nullptr) {
    m_store->setPins(tab, stored(tab));
  }
}

} // namespace mitcad
