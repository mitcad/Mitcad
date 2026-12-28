// SPDX-License-Identifier: MIT
#include "ShortcutGroups.hpp"

#include <algorithm>
#include <cstddef>
#include <utility>

#include <QHash>
#include <QSet>

#include "CommandLayout.hpp"
#include "MenuSort.hpp"

namespace mitcad {
namespace {

// The commands of `wanted` whose home is `here`, in the order of the group's
// entries, its submenus' among them.
void collectHere(const std::vector<LayoutEntry>& entries, const LayoutPlace& here,
                 const QHash<QString, LayoutPlace>& homes, QSet<QString>& wanted, QStringList& ids) {
  for (const LayoutEntry& entry : entries) {
    if (entry.kind == LayoutEntry::Kind::Submenu) {
      collectHere(entry.entries, here, homes, wanted, ids);
      continue;
    }
    if (entry.kind != LayoutEntry::Kind::Command || !wanted.contains(entry.id)) continue;
    const LayoutPlace home = homes.value(entry.id);
    if (home.tab != here.tab || home.group != here.group) continue;
    ids.append(entry.id);
    wanted.remove(entry.id);
  }
}

// The places of `names` in `sort`'s order.
std::vector<int> orderOf(const std::vector<MenuSortEntry>& names, ShortcutSort sort, const QLocale& locale) {
  std::vector<int> order = menuSortOrder(names, locale);
  if (sort == ShortcutSort::Descending) std::reverse(order.begin(), order.end());
  return order;
}

} // namespace

std::vector<ShortcutSection> shortcutSections(const CommandLayout& layout, const QStringList& ids,
                                              const std::function<QString(const QString& key)>& nameOf,
                                              const QString& general) {
  const QHash<QString, LayoutPlace> homes = layout.homes();
  QSet<QString> wanted(ids.cbegin(), ids.cend());
  std::vector<ShortcutSection> sections;
  for (const LayoutTab& tab : layout.tabs) {
    ShortcutSection section{tab.key, nameOf(tab.key), {}, {}};
    for (const LayoutGroup& group : tab.groups) {
      QStringList commands;
      collectHere(group.entries, LayoutPlace{tab.key, group.key}, homes, wanted, commands);
      if (commands.isEmpty()) continue;
      section.groups.push_back({tab.key + QLatin1Char('/') + group.key, nameOf(group.key), commands, {}});
    }
    if (!section.groups.empty()) sections.push_back(std::move(section));
  }
  ShortcutSection others{QString::fromLatin1(kGeneralShortcuts), general, {}, {}};
  for (const QString& id : ids) {
    if (wanted.contains(id)) others.commands.append(id);
  }
  sections.push_back(std::move(others));
  return sections;
}

QStringList sortedShortcuts(const QStringList& ids, const std::function<QString(const QString& id)>& nameOf,
                            ShortcutSort sort, const QLocale& locale) {
  if (sort == ShortcutSort::None) return ids;
  std::vector<MenuSortEntry> names;
  names.reserve(static_cast<std::size_t>(ids.size()));
  for (const QString& id : ids) names.push_back({nameOf(id), false});
  QStringList sorted;
  sorted.reserve(ids.size());
  for (const int index : orderOf(names, sort, locale)) sorted.append(ids.at(index));
  return sorted;
}

void sortShortcutSections(std::vector<ShortcutSection>& sections,
                          const std::function<QString(const QString& id)>& nameOf, ShortcutSort sort,
                          const QLocale& locale) {
  if (sort == ShortcutSort::None) return;
  std::vector<MenuSortEntry> names;
  names.reserve(sections.size());
  for (ShortcutSection& section : sections) {
    names.push_back({section.name, false});
    section.commands = sortedShortcuts(section.commands, nameOf, sort, locale);
    sortShortcutSections(section.groups, nameOf, sort, locale);
  }
  std::vector<ShortcutSection> sorted;
  sorted.reserve(sections.size());
  for (const int index : orderOf(names, sort, locale)) {
    sorted.push_back(std::move(sections[static_cast<std::size_t>(index)]));
  }
  sections = std::move(sorted);
}

} // namespace mitcad
