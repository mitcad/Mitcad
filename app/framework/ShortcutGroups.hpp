// SPDX-License-Identifier: MIT
#pragma once

// Keyboard Shortcuts' commands sorted by name and grouped as the toolbar
// has them (mitcad#7315, GitHub mitcad/Mitcad#2001): the lists alone, which
// ShortcutDialog turns into rows and headings. Plain Qt Core.

#include <functional>
#include <vector>

#include <QLocale>
#include <QString>
#include <QStringList>

namespace mitcad {

class CommandLayout;

// The order of the Command column: the commands' own (the registry's, or
// the toolbar's under its headings), A to Z, or Z to A.
enum class ShortcutSort { None, Ascending, Descending };

// A heading: a toolbar tab with its groups, a group with its commands, or
// General, with the commands on no tab right under it.
struct ShortcutSection {
  QString key;  // "SOLID", "SOLID/CREATE", kGeneralShortcuts
  QString name; // as the toolbar shows it: "Solid", "Create", "General"
  QStringList commands;
  std::vector<ShortcutSection> groups;
};

// General's key; no tab's, whose keys are in capitals.
inline constexpr char kGeneralShortcuts[] = "general";

// `ids` under their home on the toolbar (CommandLayout::home, as the
// Keyboard and Mouse Overview's captions): the tabs, their groups and the
// groups' commands in the toolbar's order, a tab or group without any of
// them left out, and General last, always there, with the others in the
// order of `ids`. `nameOf` gives a tab's or group's key as shown.
std::vector<ShortcutSection> shortcutSections(const CommandLayout& layout, const QStringList& ids,
                                              const std::function<QString(const QString& key)>& nameOf,
                                              const QString& general);

// `ids` by their names in `sort`'s order: in `locale`'s collation, case
// aside (as sorted menus, menuSortOrder); as they
// are for ShortcutSort::None.
QStringList sortedShortcuts(const QStringList& ids, const std::function<QString(const QString& id)>& nameOf,
                            ShortcutSort sort, const QLocale& locale);

// The headings and the commands under each of them in `sort`'s order.
void sortShortcutSections(std::vector<ShortcutSection>& sections,
                          const std::function<QString(const QString& id)>& nameOf, ShortcutSort sort,
                          const QLocale& locale);

} // namespace mitcad
