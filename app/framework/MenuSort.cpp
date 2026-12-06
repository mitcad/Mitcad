// SPDX-License-Identifier: MIT
#include "MenuSort.hpp"

#include <algorithm>
#include <cstddef>
#include <memory>
#include <numeric>

#include <QAction>
#include <QCollator>
#include <QLatin1String>
#include <QMenu>
#include <QPointer>
#include <QSettings>
#include <QStringList>
#include <QVariant>
#include <QWidgetAction>
#include <QtLogging>

#include "Language.hpp"

namespace mitcad {
namespace {

constexpr const char* kKey = "menus/sort";
// An entry that stays at its place (pinMenuEntry).
constexpr const char* kPinnedProperty = "mitcadMenuPinned";
// A menu sortMenuWhenShown watches already.
constexpr const char* kWatchedProperty = "mitcadMenuSortWatched";
// A menu execMenu shows sorted (setMenuSortable).
constexpr const char* kSortableProperty = "mitcadMenuSortable";

// The interface language's collator, made once per language: case is
// folded before the comparison, so that every platform's collation sorts
// "apple" before "Banana".
const QCollator& collatorFor(const QLocale& locale) {
  static std::unique_ptr<QCollator> collator;
  static QString name;
  if (!collator || name != locale.name()) {
    collator = std::make_unique<QCollator>(locale);
    name = locale.name();
  }
  return *collator;
}

// Whether the menu and its submenus show their entries in the sorted order.
bool inSortedOrder(const QMenu* menu) {
  const QList<QAction*> actions = menu->actions();
  if (sortedMenuActions(actions) != actions) {
    return false;
  }
  for (const QAction* action : actions) {
    if (const QMenu* submenu = action->menu(); submenu != nullptr && !inSortedOrder(submenu)) {
      return false;
    }
  }
  return true;
}

// Whether the menu has a submenu, which may fill itself as it opens.
bool hasSubmenu(const QMenu* menu) {
  const QList<QAction*> actions = menu->actions();
  return std::any_of(actions.cbegin(), actions.cend(), [](const QAction* action) { return action->menu() != nullptr; });
}

QMenu* sortedCopyOf(QMenu* source, QWidget* parent);

// Fills the copy with the source's entries in the sorted order: the
// source's own actions, a separator and a submenu's row the copy's own (a
// submenu a sorted copy of its own). What an earlier fill made goes.
void fillSortedCopy(QMenu* copy, QMenu* source) {
  const QList<QAction*> earlier = copy->actions();
  for (QAction* action : earlier) {
    copy->removeAction(action);
    if (QMenu* submenu = action->menu(); submenu != nullptr && submenu->parent() == copy) {
      submenu->deleteLater(); // an earlier submenu copy, with its row
    } else if (action->parent() == copy) {
      action->deleteLater(); // an earlier separator
    }
  }
  for (QAction* action : sortedMenuActions(source->actions())) {
    if (action->isSeparator()) {
      QAction* separator = copy->addSeparator();
      separator->setText(action->text());
      separator->setVisible(action->isVisible());
      continue;
    }
    if (QMenu* submenu = action->menu()) {
      // The submenu's row as the source has it: enabled, shown, checked
      // (a material whose appearance is chosen inside), its tip.
      QAction* row = copy->addMenu(sortedCopyOf(submenu, copy));
      row->setText(action->text());
      row->setIcon(action->icon());
      row->setIconVisibleInMenu(action->isIconVisibleInMenu());
      row->setToolTip(action->toolTip());
      row->setCheckable(action->isCheckable());
      row->setChecked(action->isChecked());
      row->setEnabled(action->isEnabled());
      row->setVisible(action->isVisible());
      continue;
    }
    copy->addAction(action);
  }
}

// A sorted copy of the source with its parent: filled now and again each
// time it is about to show, after the source's own aboutToShow has run (a
// submenu that fills itself as it opens, the browser's Material); its
// aboutToHide, triggered and hovered also the source's, so that what is
// connected to the source (a context menu's "when it closes") still runs.
QMenu* sortedCopyOf(QMenu* source, QWidget* parent) {
  auto* copy = new QMenu(source->title(), parent);
  copy->setObjectName(source->objectName());
  copy->setIcon(source->icon());
  copy->setToolTipsVisible(source->toolTipsVisible());
  copy->setSeparatorsCollapsible(source->separatorsCollapsible());
  fillSortedCopy(copy, source);
  const QPointer<QMenu> from(source);
  QObject::connect(copy, &QMenu::aboutToShow, copy, [copy, from] {
    if (from) {
      emit from->aboutToShow();
    }
    if (from) {
      fillSortedCopy(copy, from);
    }
  });
  QObject::connect(copy, &QMenu::aboutToHide, source, &QMenu::aboutToHide);
  QObject::connect(copy, &QMenu::triggered, source, &QMenu::triggered);
  QObject::connect(copy, &QMenu::hovered, source, &QMenu::hovered);
  return copy;
}

} // namespace

QString sortMenusKey() { return QLatin1String(kKey); }

bool sortMenus() { return QSettings().value(QLatin1String(kKey), false).toBool(); }

bool saveSortMenus(bool on) {
  if (sortMenus() == on) {
    return false;
  }
  if (on) {
    QSettings().setValue(QLatin1String(kKey), true);
  } else {
    QSettings().remove(QLatin1String(kKey)); // off is the default
  }
  emit MenuSortNotifier::instance().sortMenusChanged(on);
  return true;
}

MenuSortNotifier& MenuSortNotifier::instance() {
  static MenuSortNotifier notifier;
  return notifier;
}

std::vector<int> menuSortOrder(const std::vector<MenuSortEntry>& entries, const QLocale& locale) {
  const QCollator& collator = collatorFor(locale);
  std::vector<QString> keys;
  keys.reserve(entries.size());
  for (const MenuSortEntry& entry : entries) {
    keys.push_back(entry.label.toCaseFolded());
  }
  std::vector<int> order(entries.size());
  std::iota(order.begin(), order.end(), 0);
  std::size_t start = 0;
  while (start < entries.size()) {
    if (entries[start].fixed) {
      ++start;
      continue;
    }
    std::size_t end = start;
    while (end < entries.size() && !entries[end].fixed) {
      ++end;
    }
    using Offset = std::vector<int>::difference_type;
    std::stable_sort(order.begin() + static_cast<Offset>(start), order.begin() + static_cast<Offset>(end),
                     [&keys, &collator](int a, int b) {
                       return collator.compare(keys[static_cast<std::size_t>(a)],
                                               keys[static_cast<std::size_t>(b)]) < 0;
                     });
    start = end;
  }
  return order;
}

QString menuSortLabel(const QString& text) {
  const QString shown = text.section(QLatin1Char('\t'), 0, 0);
  QString label;
  label.reserve(shown.size());
  for (qsizetype i = 0; i < shown.size(); ++i) {
    if (shown.at(i) == QLatin1Char('&')) {
      if (i + 1 < shown.size() && shown.at(i + 1) == QLatin1Char('&')) {
        label += QLatin1Char('&');
        ++i;
      }
      continue;
    }
    label += shown.at(i);
  }
  return label.trimmed();
}

void pinMenuEntry(QAction* action) {
  if (action != nullptr) {
    action->setProperty(kPinnedProperty, true);
  }
}

bool menuEntryFixed(const QAction* action) {
  return action == nullptr || action->isSeparator() || action->property(kPinnedProperty).toBool() ||
         qobject_cast<const QWidgetAction*>(action) != nullptr || menuSortLabel(action->text()).isEmpty();
}

QList<QAction*> sortedMenuActions(const QList<QAction*>& actions) {
  std::vector<MenuSortEntry> entries;
  entries.reserve(static_cast<std::size_t>(actions.size()));
  for (const QAction* action : actions) {
    const bool fixed = menuEntryFixed(action);
    entries.push_back({fixed ? QString() : menuSortLabel(action->text()), fixed});
  }
  QList<QAction*> sorted;
  sorted.reserve(actions.size());
  for (const int index : menuSortOrder(entries, QLocale(interfaceLanguage()))) {
    sorted.append(actions.at(index));
  }
  return sorted;
}

bool sortMenuEntries(QMenu* menu) {
  if (menu == nullptr) {
    return false;
  }
  const QList<QAction*> target = sortedMenuActions(menu->actions());
  if (target == menu->actions()) {
    return false;
  }
  // The places before `i` are right, so the entry that belongs at `i` is
  // after it in its own section: moved there, it shifts only entries of
  // that section, and the fixed entries never move.
  for (qsizetype i = 0; i < target.size(); ++i) {
    const QList<QAction*> current = menu->actions();
    if (current.at(i) != target.at(i)) {
      menu->insertAction(current.at(i), target.at(i));
    }
  }
  return true;
}

namespace {

// The menu's entries and its submenus' sorted where they are, each submenu
// watched for when it opens on its own (its entries may change by then);
// whether any order changed.
bool sortMenuTree(QMenu* menu, const QString& name) {
  bool changed = sortMenuEntries(menu);
  for (const QAction* action : menu->actions()) {
    if (QMenu* submenu = action->menu()) {
      const QString subname = name + QStringLiteral(" > ") + menuSortLabel(submenu->title());
      sortMenuWhenShown(submenu, subname);
      changed = sortMenuTree(submenu, subname) || changed;
    }
  }
  return changed;
}

} // namespace

void sortMenuWhenShown(QMenu* menu, const QString& name) {
  if (menu == nullptr || menu->property(kWatchedProperty).toBool()) {
    return;
  }
  menu->setProperty(kWatchedProperty, true);
  QObject::connect(menu, &QMenu::aboutToShow, menu, [menu, name] {
    if (sortMenus() && sortMenuTree(menu, name)) {
      qDebug().noquote() << QStringLiteral("Menu sorted %1: %2").arg(name, menuSortLog(menu));
    }
  });
}

void setMenuSortable(QMenu* menu) {
  if (menu != nullptr) {
    menu->setProperty(kSortableProperty, true);
  }
}

bool menuSortable(const QMenu* menu) { return menu != nullptr && menu->property(kSortableProperty).toBool(); }

QMenu* sortedMenuCopy(QMenu* menu) {
  // A submenu may fill itself as it opens (the browser's Material): only
  // its copy sorts what it gets then.
  if (menu == nullptr || (inSortedOrder(menu) && !hasSubmenu(menu))) {
    return nullptr;
  }
  return sortedCopyOf(menu, menu->parentWidget());
}

QMenu* sortedMenuToShow(QMenu* menu) {
  if (!menuSortable(menu) || !sortMenus()) {
    return nullptr;
  }
  return sortedMenuCopy(menu);
}

QString menuSortLog(const QMenu* menu) {
  QStringList entries;
  for (const QAction* action : menu->actions()) {
    if (action->isSeparator()) {
      entries << QStringLiteral("-");
      continue;
    }
    if (!action->isVisible()) {
      continue;
    }
    QString name = menuSortLabel(action->text());
    if (const QMenu* submenu = action->menu()) {
      name += QStringLiteral(" > [%1]").arg(menuSortLog(submenu));
    }
    entries << name;
  }
  return entries.join(QStringLiteral(" | "));
}

} // namespace mitcad
