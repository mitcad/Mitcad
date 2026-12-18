// SPDX-License-Identifier: MIT
#include "MenuKeepOpen.hpp"

#include <utility>

#include <QAction>
#include <QDebug>
#include <QEvent>
#include <QKeyEvent>
#include <QLatin1Char>
#include <QMenu>
#include <QMouseEvent>
#include <QObject>
#include <QPoint>
#include <QPointer>
#include <QRect>
#include <QString>
#include <QTimer>
#include <QVariant>
#include <QWidget>

namespace mitcad {
namespace {

// A row marked by setKeepsMenuOpen.
constexpr const char* kKeepsOpenProperty = "mitcadKeepsMenuOpen";
// A menu given to keepMenuOpenOnMarkedRows.
constexpr const char* kMenuKeepsRowsOpenProperty = "mitcadKeepsMarkedRowsOpen";

// A text as the logs name it: without "&" and without a shortcut after a
// tab.
QString logText(const QString& text) {
  QString shown = text.section(QLatin1Char('\t'), 0, 0);
  shown.remove(QLatin1Char('&'));
  return shown;
}

// Whether the key chooses the current row of a menu: Return, Enter (the
// keypad's too), Space or Select, with no other modifier.
bool choosingKey(const QKeyEvent* key) {
  if ((key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) != Qt::NoModifier) {
    return false;
  }
  switch (key->key()) {
  case Qt::Key_Return:
  case Qt::Key_Enter:
  case Qt::Key_Space:
  case Qt::Key_Select:
    return true;
  default:
    return false;
  }
}

// The menu's events before the menu has them: a marked row chosen by the
// pointer or the keyboard runs here and the menu does not see the choice,
// so it stays open; everything else goes on to the menu unchanged.
class KeepOpenFilter : public QObject {
public:
  KeepOpenFilter(QMenu* menu, QWidget* window) : QObject(menu), m_menu(menu), m_window(window) {}

  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched != m_menu || m_menu.isNull()) {
      return false;
    }
    switch (event->type()) {
    case QEvent::MouseButtonPress: {
      // A click whose press was outside the menu closes it (Qt); only a
      // press in it makes the release a choice, as Qt's own rule is.
      const auto* mouse = static_cast<const QMouseEvent*>(event);
      m_pressed = m_menu->rect().contains(mouse->position().toPoint());
      return false;
    }
    case QEvent::MouseMove: {
      // The button held down from the menu's own button onto a row.
      const auto* mouse = static_cast<const QMouseEvent*>(event);
      if (mouse->buttons() != Qt::NoButton && m_menu->rect().contains(mouse->position().toPoint())) {
        m_pressed = true;
      }
      return false;
    }
    case QEvent::MouseButtonRelease: {
      const auto* mouse = static_cast<const QMouseEvent*>(event);
      const bool pressed = std::exchange(m_pressed, false);
      if (!pressed || mouse->button() != Qt::LeftButton) {
        return false;
      }
      QAction* action = m_menu->actionAt(mouse->position().toPoint());
      if (!keepsMenuOpen(action)) {
        return false;
      }
      choose(action);
      return true;
    }
    case QEvent::ShortcutOverride: {
      // The key is the menu's, not a shortcut's.
      auto* key = static_cast<QKeyEvent*>(event);
      if (choosingKey(key) && keepsMenuOpen(m_menu->activeAction())) {
        key->accept();
        return true;
      }
      return false;
    }
    case QEvent::KeyPress: {
      const auto* key = static_cast<const QKeyEvent*>(event);
      QAction* action = m_menu->activeAction();
      if (!choosingKey(key) || !keepsMenuOpen(action)) {
        return false;
      }
      choose(action);
      return true;
    }
    case QEvent::Show:
      // Once the popup is placed.
      QTimer::singleShot(0, this, [this] { logPlaces(); });
      return false;
    case QEvent::Hide:
      m_pressed = false;
      qDebug().noquote() << QStringLiteral("Menu %1 hidden").arg(logText(m_menu->title()));
      return false;
    default:
      return false;
    }
  }

private:
  // The row run as Qt runs a chosen one, the menu left open with the row
  // current. The menu's triggered signal comes from the trigger itself: QMenu
  // connects each row's triggered to its own and emits it (and its parent
  // menus') there, so it is not emitted here a second time.
  void choose(QAction* action) {
    const QPointer<QMenu> menu = m_menu;
    const QPointer<QAction> chosen(action);
    action->trigger();
    if (menu.isNull() || chosen.isNull()) {
      return;
    }
    if (menu->isVisible() && menu->activeAction() != chosen.data()) {
      menu->setActiveAction(chosen.data());
    }
  }

  void logPlaces() const {
    if (m_menu.isNull() || m_window.isNull() || !m_menu->isVisible()) {
      return;
    }
    const QPoint origin = m_window->mapToGlobal(QPoint(0, 0));
    const QString title = logText(m_menu->title());
    for (QAction* action : m_menu->actions()) {
      if (!keepsMenuOpen(action)) {
        continue;
      }
      const QRect row = m_menu->actionGeometry(action);
      if (row.isEmpty()) {
        continue;
      }
      const QPoint at = m_menu->mapToGlobal(row.center()) - origin;
      qDebug().noquote() << QStringLiteral("Menu %1 row %2 at %3,%4")
                                .arg(title, logText(action->text()))
                                .arg(at.x())
                                .arg(at.y());
    }
  }

  QPointer<QMenu> m_menu;
  QPointer<QWidget> m_window;
  bool m_pressed = false;
};

} // namespace

void setKeepsMenuOpen(QAction* action, bool keeps) {
  if (action != nullptr) {
    action->setProperty(kKeepsOpenProperty, keeps ? QVariant(true) : QVariant());
  }
}

bool keepsMenuOpen(const QAction* action) {
  return action != nullptr && action->property(kKeepsOpenProperty).toBool() && action->isEnabled() &&
         action->isVisible() && !action->isSeparator() && action->menu() == nullptr;
}

void keepMenuOpenOnMarkedRows(QMenu* menu, QWidget* window) {
  if (menu == nullptr || keepsMarkedRowsOpen(menu)) {
    return;
  }
  menu->setProperty(kMenuKeepsRowsOpenProperty, true);
  menu->installEventFilter(new KeepOpenFilter(menu, window));
}

bool keepsMarkedRowsOpen(const QMenu* menu) {
  return menu != nullptr && menu->property(kMenuKeepsRowsOpenProperty).toBool();
}

} // namespace mitcad
