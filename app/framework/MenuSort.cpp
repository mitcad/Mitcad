// SPDX-License-Identifier: MIT
#include "MenuSort.hpp"

#include <algorithm>
#include <cstddef>
#include <memory>
#include <numeric>
#include <utility>

#include <QAction>
#include <QActionEvent>
#include <QChar>
#include <QCollator>
#include <QEvent>
#include <QLatin1String>
#include <QMenu>
#include <QObject>
#include <QPointer>
#include <QSettings>
#include <QStringList>
#include <QTimer>
#include <QVariant>
#include <QWidgetAction>
#include <QtLogging>

#include "Language.hpp"

namespace mitcad {
namespace {

constexpr const char* kKey = "menus/sort";
// An entry that stays in the heading (pinMenuEntry).
constexpr const char* kPinnedProperty = "mitcadMenuPinned";
// An entry of a list that keeps its order below the commands (listMenuEntry).
constexpr const char* kListedProperty = "mitcadMenuListed";
// The original visibility of a separator hidden by in-place sorting.
constexpr const char* kSeparatorVisibilityProperty = "mitcadMenuSeparatorVisibility";
// A menu sortMenuWhenShown watches already.
constexpr const char* kWatchedProperty = "mitcadMenuSortWatched";
// A menu execMenu shows sorted (setMenuSortable).
constexpr const char* kSortableProperty = "mitcadMenuSortable";
constexpr const char* kMenuHeadingActionProperty = "mitcadMenuHeadingAction";

// The interface language's collator, made once per language: case is
// folded before the comparison, so that every platform's collation sorts
// "apple" before "Banana", and numbers are written out (collationKeys).
const QCollator& collatorFor(const QLocale& locale) {
  static std::unique_ptr<QCollator> collator;
  static QString name;
  if (!collator || name != locale.name()) {
    collator = std::make_unique<QCollator>(locale);
    name = locale.name();
  }
  return *collator;
}

// A piece of a label: text, or a number (its digits without leading zeros,
// and those of its fraction).
struct LabelPiece {
  QString text;
  QString fraction;
  bool number = false;
};

qsizetype digitsEnd(const QString& text, qsizetype from) {
  while (from < text.size() && text.at(from).isDigit()) {
    ++from;
  }
  return from;
}

// The digits text[from, end) as 0 to 9, whatever script they are in.
QString plainDigits(const QString& text, qsizetype from, qsizetype end) {
  QString digits;
  digits.reserve(end - from);
  for (qsizetype i = from; i < end; ++i) {
    digits += QLatin1Char(static_cast<char>('0' + text.at(i).digitValue()));
  }
  return digits;
}

LabelPiece numberPiece(const QString& digits, const QString& fraction) {
  qsizetype zeros = 0;
  while (zeros < digits.size() && digits.at(zeros) == QLatin1Char('0')) {
    ++zeros;
  }
  return {digits.mid(zeros), fraction, true};
}

// The label's texts and numbers in their order. Digits, a dot and digits are
// one number with a fraction; more dots with digits make a chain (1.2.10),
// whose parts are numbers each.
std::vector<LabelPiece> labelPieces(const QString& label) {
  std::vector<LabelPiece> pieces;
  qsizetype at = 0;
  while (at < label.size()) {
    qsizetype end = digitsEnd(label, at);
    if (end == at) {
      while (end < label.size() && !label.at(end).isDigit()) {
        ++end;
      }
      pieces.push_back({label.mid(at, end - at), QString(), false});
      at = end;
      continue;
    }
    QStringList parts;
    parts.append(plainDigits(label, at, end));
    while (end + 1 < label.size() && label.at(end) == QLatin1Char('.') && label.at(end + 1).isDigit()) {
      const qsizetype start = end + 1;
      end = digitsEnd(label, start);
      parts.append(plainDigits(label, start, end));
    }
    if (parts.size() == 2) {
      pieces.push_back(numberPiece(parts.at(0), parts.at(1)));
    } else {
      for (qsizetype i = 0; i < parts.size(); ++i) {
        if (i > 0) {
          pieces.push_back({QStringLiteral("."), QString(), false});
        }
        pieces.push_back(numberPiece(parts.at(i), QString()));
      }
    }
    at = end;
  }
  return pieces;
}

// What the collator compares for each entry: its label with the case folded
// and every number written as wide as the widest of them, zeros before it
// and after its fraction, so that any collation, which compares digit by
// digit, orders them by their value.
std::vector<QString> collationKeys(const std::vector<MenuSortEntry>& entries) {
  std::vector<std::vector<LabelPiece>> labels;
  labels.reserve(entries.size());
  qsizetype whole = 1;
  qsizetype fraction = 0;
  for (const MenuSortEntry& entry : entries) {
    labels.push_back(labelPieces(entry.label.toCaseFolded()));
    for (const LabelPiece& piece : labels.back()) {
      if (piece.number) {
        whole = std::max(whole, piece.text.size());
        fraction = std::max(fraction, piece.fraction.size());
      }
    }
  }
  std::vector<QString> keys;
  keys.reserve(entries.size());
  for (const std::vector<LabelPiece>& label : labels) {
    QString key;
    for (const LabelPiece& piece : label) {
      if (!piece.number) {
        key += piece.text;
        continue;
      }
      key += piece.text.rightJustified(whole, QLatin1Char('0'));
      if (fraction > 0) {
        key += QLatin1Char('.');
        key += piece.fraction.leftJustified(fraction, QLatin1Char('0'));
      }
    }
    keys.push_back(key);
  }
  return keys;
}

// Whether the menu and its submenus show their entries in the sorted order.
bool inSortedOrder(const QMenu* menu) {
  const QList<QAction*> actions = menu->actions();
  if (sortedMenuActions(actions, menu->property(kMenuHeadingActionProperty).value<QAction*>()) != actions) {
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

// The source menu a submenu copy was made of (a QObject*, cleared when the
// source goes), and a copy's refill on its way (SourceWatch).
constexpr const char* kCopySourceProperty = "mitcadMenuSortCopySource";
constexpr const char* kRefillPendingProperty = "mitcadMenuSortRefillPending";

QMenu* copySource(const QMenu* copy) {
  return qobject_cast<QMenu*>(copy->property(kCopySourceProperty).value<QObject*>());
}

// Fills the copy with the source's entries in the sorted order: the
// source's own actions, a separator and a submenu's row the copy's own (a
// submenu a sorted copy of its own). A submenu's copy made by an earlier
// fill is kept for the same submenu, filled again, so that a refill never
// deletes a submenu copy that is open or opening (mitcad#5273: Qt goes on
// with a submenu it opens after its aboutToShow); only those of submenus
// the source no longer has go, closed first. The entries stay where they
// are when the order is the same.
void fillSortedCopy(QMenu* copy, QMenu* source) {
  const QList<QAction*> earlier = copy->actions();
  QList<QMenu*> earlierCopies;
  QList<QAction*> earlierSeparators;
  for (QAction* action : earlier) {
    if (QMenu* submenu = action->menu(); submenu != nullptr && submenu->parent() == copy) {
      earlierCopies.append(submenu);
    } else if (action->isSeparator() && action->parent() == copy) {
      earlierSeparators.append(action);
    }
  }
  QList<QAction*> wanted;
  const auto* heading = source->property(kMenuHeadingActionProperty).value<QAction*>();
  for (QAction* action : sortedMenuActions(source->actions(), heading)) {
    if (action->isSeparator()) {
      QAction* separator = nullptr;
      if (!earlierSeparators.isEmpty()) {
        separator = earlierSeparators.takeFirst();
      } else {
        separator = new QAction(copy);
        separator->setSeparator(true);
      }
      separator->setText(action->text());
      separator->setVisible(action->isVisible());
      wanted.append(separator);
      continue;
    }
    if (QMenu* submenu = action->menu()) {
      QMenu* submenuCopy = nullptr;
      for (QMenu* candidate : std::as_const(earlierCopies)) {
        if (copySource(candidate) == submenu) {
          submenuCopy = candidate;
          break;
        }
      }
      if (submenuCopy != nullptr) {
        earlierCopies.removeOne(submenuCopy);
        fillSortedCopy(submenuCopy, submenu);
      } else {
        submenuCopy = sortedCopyOf(submenu, copy);
      }
      // The submenu's row as the source has it: enabled, shown, checked
      // (a material whose appearance is chosen inside), its tip.
      QAction* row = submenuCopy->menuAction();
      row->setText(action->text());
      row->setIcon(action->icon());
      row->setIconVisibleInMenu(action->isIconVisibleInMenu());
      row->setToolTip(action->toolTip());
      row->setShortcuts(action->shortcuts());
      row->setShortcutContext(action->shortcutContext());
      row->setShortcutVisibleInContextMenu(action->isShortcutVisibleInContextMenu());
      row->setCheckable(action->isCheckable());
      row->setChecked(action->isChecked());
      row->setEnabled(action->isEnabled());
      row->setVisible(action->isVisible());
      wanted.append(row);
      continue;
    }
    wanted.append(action);
  }
  if (wanted != earlier) {
    // What goes out first, then each entry at its place: those already in
    // the same order stay where they are (an open submenu's row too).
    for (QAction* action : earlier) {
      if (!wanted.contains(action)) {
        copy->removeAction(action);
      }
    }
    QList<QAction*> current = copy->actions();
    for (qsizetype i = 0; i < wanted.size(); ++i) {
      if (i < current.size() && current.at(i) == wanted.at(i)) {
        continue;
      }
      copy->insertAction(i < current.size() ? current.at(i) : nullptr, wanted.at(i));
      current = copy->actions();
    }
  }
  // What the source no longer has: an earlier submenu copy (closed if it
  // is open) with its row, an earlier separator.
  for (QMenu* gone : std::as_const(earlierCopies)) {
    if (gone->isVisible()) {
      gone->hide();
    }
    gone->deleteLater();
  }
  for (QAction* gone : std::as_const(earlierSeparators)) {
    gone->deleteLater();
  }
}

// A shown copy whose source got, lost or changed an entry after the copy
// opened (a submenu that fills itself once the model can be read,
// fillMenuWhenShown, mitcad#5273): filled again from the main loop, once
// for the changes of a moment, never inside a menu's opening.
class SourceWatch : public QObject {
public:
  SourceWatch(QMenu* copy, QMenu* source) : QObject(copy), m_copy(copy), m_source(source) {
    source->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    const QEvent::Type type = event->type();
    if (watched == m_source.data() &&
        (type == QEvent::ActionAdded || type == QEvent::ActionRemoved || type == QEvent::ActionChanged) &&
        !m_copy.isNull() && m_copy->isVisible() && !m_copy->property(kRefillPendingProperty).toBool()) {
      m_copy->setProperty(kRefillPendingProperty, true);
      const QPointer<QMenu> copy = m_copy;
      const QPointer<QMenu> source = m_source;
      QTimer::singleShot(0, m_copy.data(), [copy, source] {
        if (copy.isNull()) {
          return;
        }
        copy->setProperty(kRefillPendingProperty, QVariant());
        if (!source.isNull() && copy->isVisible()) {
          fillSortedCopy(copy, source);
        }
      });
    }
    return QObject::eventFilter(watched, event);
  }

private:
  QPointer<QMenu> m_copy;
  QPointer<QMenu> m_source;
};

// A sorted copy of the source with its parent: filled now and again each
// time it is about to show, after the source's own aboutToShow has run (a
// submenu that fills itself as it opens, the browser's Material), and
// while it is shown when the source's entries change (SourceWatch); its
// aboutToHide, triggered and hovered also the source's, so that what is
// connected to the source (a context menu's "when it closes") still runs.
QMenu* sortedCopyOf(QMenu* source, QWidget* parent) {
  auto* copy = new QMenu(source->title(), parent);
  copy->setObjectName(source->objectName());
  copy->setIcon(source->icon());
  copy->setToolTipsVisible(source->toolTipsVisible());
  copy->setSeparatorsCollapsible(source->separatorsCollapsible());
  copy->setProperty(kCopySourceProperty, QVariant::fromValue<QObject*>(source));
  QObject::connect(source, &QObject::destroyed, copy, [copy] { copy->setProperty(kCopySourceProperty, QVariant()); });
  fillSortedCopy(copy, source);
  new SourceWatch(copy, source);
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
  const std::vector<QString> keys = collationKeys(entries);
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

void listMenuEntry(QAction* action) {
  if (action != nullptr) {
    action->setProperty(kListedProperty, true);
  }
}

bool menuEntryFixed(const QAction* action) {
  return action == nullptr || action->isSeparator() || action->property(kPinnedProperty).toBool() ||
         qobject_cast<const QWidgetAction*>(action) != nullptr || menuSortLabel(action->text()).isEmpty();
}

QList<QAction*> sortedMenuActions(const QList<QAction*>& actions, const QAction* headingAction) {
  QList<QAction*> pinned;
  QList<QAction*> body;
  QList<QAction*> listed;
  QList<QAction*> markers;
  QAction* separator = nullptr;
  QAction* listSeparator = nullptr; // the last one above the list
  for (QAction* action : actions) {
    if (action->isSeparator()) {
      if (separator == nullptr && action->isVisible()) {
        separator = action;
      }
      if (listed.isEmpty() && action->isVisible()) {
        listSeparator = action;
      }
    } else if (action == headingAction || action->property(kPinnedProperty).toBool()) {
      pinned.append(action);
    } else if (action->property(kListedProperty).toBool()) {
      listed.append(action);
    } else if (!action->isVisible() && qobject_cast<const QWidgetAction*>(action) == nullptr &&
               menuSortLabel(action->text()).isEmpty()) {
      markers.append(action); // never seen: no anchor between the entries around it
    } else {
      body.append(action);
    }
  }
  std::vector<MenuSortEntry> entries;
  entries.reserve(static_cast<std::size_t>(body.size()));
  for (const QAction* action : body) {
    const bool fixed = menuEntryFixed(action);
    entries.push_back({fixed ? QString() : menuSortLabel(action->text()), fixed});
  }
  QList<QAction*> sorted = pinned;
  sorted.reserve(actions.size());
  const auto visible = [](const QAction* action) { return action->isVisible(); };
  const bool commands = std::any_of(body.cbegin(), body.cend(), visible);
  bool headed = false;
  if (separator != nullptr && commands && std::any_of(pinned.cbegin(), pinned.cend(), visible)) {
    sorted.append(separator);
    headed = true;
  }
  for (const int index : menuSortOrder(entries, QLocale(interfaceLanguage()))) {
    sorted.append(body.at(index));
  }
  if (listSeparator != nullptr && commands && !(headed && listSeparator == separator) &&
      std::any_of(listed.cbegin(), listed.cend(), visible)) {
    sorted.append(listSeparator);
  }
  sorted.append(listed);
  sorted.append(markers);
  return sorted;
}

namespace {

// Applies an order with the same entries and possibly fewer separators.
// Separators stay in the menu so that its configured order and visibility
// can be restored. Only the entries in the target are reordered.
bool putMenuEntries(QMenu* menu, const QList<QAction*>& target) {
  QList<QAction*> current;
  bool changed = false;
  for (QAction* action : menu->actions()) {
    if (action->isSeparator()) {
      const QVariant visibility = action->property(kSeparatorVisibilityProperty);
      if (!target.contains(action)) {
        if (!visibility.isValid()) {
          action->setProperty(kSeparatorVisibilityProperty, action->isVisible());
        }
        if (action->isVisible()) {
          action->setVisible(false);
          changed = true;
        }
        continue;
      }
      if (visibility.isValid()) {
        action->setProperty(kSeparatorVisibilityProperty, QVariant());
        action->setVisible(visibility.toBool());
        changed = true;
      }
    }
    current.append(action);
  }
  for (qsizetype i = 0; i < target.size(); ++i) {
    if (current.at(i) != target.at(i)) {
      // Move ordinary entries around anchored widget rows, so their
      // QWidgetAction widgets keep their association with this menu.
      QAction* wanted = target.at(i);
      if (qobject_cast<QWidgetAction*>(wanted) != nullptr) {
        const qsizetype end = current.indexOf(wanted, i + 1);
        QAction* afterWidget = end + 1 < current.size() ? current.at(end + 1) : nullptr;
        for (qsizetype j = i; j < end; ++j) {
          menu->insertAction(afterWidget, current.at(i));
          current.move(i, end);
        }
      } else {
        menu->insertAction(current.at(i), wanted);
        current.move(current.indexOf(wanted, i + 1), i);
      }
      changed = true;
    }
  }
  return changed;
}

} // namespace

bool sortMenuEntries(QMenu* menu) {
  if (menu == nullptr) {
    return false;
  }
  return putMenuEntries(menu, sortedMenuActions(menu->actions()));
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

namespace {

// The configured order of a menu orderMenuWhenShown watches: the order its
// entries would have had it never been sorted. It follows what the code
// does to the menu, sorted or not: an entry inserted before another goes
// before that one here too, one added at the end goes to the end, and a
// menu cleared and filled again starts anew. Only the sort's own moves
// (arrange) leave it alone.
class ConfiguredMenuOrder : public QObject {
public:
  ConfiguredMenuOrder(QMenu* menu, const QString& name) : QObject(menu), m_menu(menu), m_name(name) {
    for (QAction* action : menu->actions()) {
      m_order.append(action);
    }
    menu->installEventFilter(this);
    connect(menu, &QMenu::aboutToShow, this, [this] { arrange(); });
  }

  static ConfiguredMenuOrder* of(const QMenu* menu) {
    for (QObject* child : menu->children()) {
      if (auto* order = dynamic_cast<ConfiguredMenuOrder*>(child)) {
        return order;
      }
    }
    return nullptr;
  }

  // The menu's entries in their configured order.
  QList<QAction*> actions() const {
    const QList<QAction*> current = m_menu->actions();
    QList<QAction*> order;
    order.reserve(current.size());
    for (const QPointer<QAction>& action : m_order) {
      if (!action.isNull() && current.contains(action.data())) {
        order.append(action.data());
      }
    }
    for (QAction* action : current) {
      if (!order.contains(action)) {
        order.append(action);
      }
    }
    return order;
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    const QEvent::Type type = event->type();
    if (watched == m_menu && !m_arranging && (type == QEvent::ActionAdded || type == QEvent::ActionRemoved)) {
      const auto* change = static_cast<QActionEvent*>(event);
      if (const qsizetype old = indexOf(change->action()); old >= 0) {
        m_order.removeAt(old);
      }
      if (type == QEvent::ActionAdded) {
        const qsizetype at = change->before() != nullptr ? indexOf(change->before()) : -1;
        m_order.insert(at < 0 ? m_order.size() : at, QPointer<QAction>(change->action()));
      }
      // Filled again while it is open (the Window menu's designs): in order
      // again from the main loop, once for the changes of a moment.
      if (m_menu->isVisible() && !m_pending) {
        m_pending = true;
        QTimer::singleShot(0, this, [this] {
          m_pending = false;
          if (m_menu->isVisible()) {
            arrange();
          }
        });
      }
    }
    return QObject::eventFilter(watched, event);
  }

private:
  qsizetype indexOf(const QAction* action) const {
    for (qsizetype i = 0; i < m_order.size(); ++i) {
      if (m_order.at(i).data() == action) {
        return i;
      }
    }
    return -1;
  }

  void arrange() {
    const bool on = sortMenus();
    const QList<QAction*> configured = actions();
    m_arranging = true;
    const bool changed = putMenuEntries(m_menu, on ? sortedMenuActions(configured) : configured);
    m_arranging = false;
    if (changed && !m_name.isEmpty()) {
      qDebug().noquote() << QStringLiteral("%1 %2: %3")
                                .arg(on ? QStringLiteral("Menu sorted") : QStringLiteral("Menu in configured order"),
                                     m_name, menuSortLog(m_menu));
    }
  }

  QMenu* m_menu; // the parent
  QString m_name;
  QList<QPointer<QAction>> m_order;
  bool m_arranging = false;
  bool m_pending = false;
};

} // namespace

void orderMenuWhenShown(QMenu* menu, const QString& name) {
  if (menu == nullptr || menu->property(kWatchedProperty).toBool()) {
    return;
  }
  menu->setProperty(kWatchedProperty, true);
  new ConfiguredMenuOrder(menu, name);
}

QList<QAction*> configuredMenuActions(const QMenu* menu) {
  if (menu == nullptr) {
    return {};
  }
  const ConfiguredMenuOrder* order = ConfiguredMenuOrder::of(menu);
  return order != nullptr ? order->actions() : menu->actions();
}

void setMenuSortable(QMenu* menu, QAction* headingAction) {
  if (menu != nullptr) {
    menu->setProperty(kSortableProperty, true);
    menu->setProperty(kMenuHeadingActionProperty, QVariant::fromValue(headingAction));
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
    if (!action->isVisible()) {
      continue;
    }
    if (action->isSeparator()) {
      entries << QStringLiteral("-");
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
