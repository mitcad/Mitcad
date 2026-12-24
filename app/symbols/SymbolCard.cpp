// SPDX-License-Identifier: MIT
#include "SymbolCard.hpp"

#include <algorithm>
#include <utility>

#include <QAbstractButton>
#include <QEvent>
#include <QGuiApplication>
#include <QInputMethod>
#include <QKeyEvent>
#include <QTimer>

#include "../framework/ChromeStyle.hpp"
#include "../framework/UiSizes.hpp"

namespace mitcad::symbols {

namespace {

// Between the card and the area's edges.
constexpr int kMargin = 12;

} // namespace

SymbolCard::SymbolCard(QWidget* window, std::function<QRect()> area)
    : GlassCard(window), m_window(window), m_area(std::move(area)) {
  hide();
  if (glassActive()) {
    setWindowed(true); // as the other cards: the system's glass and shadow
  }
  if (window != nullptr) {
    window->installEventFilter(this);
  }
}

void SymbolCard::setHeights(int wanted, int least) {
  m_wanted = wanted;
  m_least = least;
  if (m_open) {
    place();
  }
}

void SymbolCard::takeKeysOf(QWidget* widget) { widget->installEventFilter(this); }

void SymbolCard::open() {
  place();
  m_open = true;
  show();
  raise();
  opened();
}

void SymbolCard::dismiss() {
  if (!m_open) {
    return;
  }
  m_open = false;
  hide();
  emit closed();
}

void SymbolCard::place() {
  if (m_window == nullptr || !m_area) {
    return;
  }
  const QRect area = m_area().adjusted(kMargin, kMargin, -kMargin, -kMargin);
  const int width = std::min(commandPanelMinimumWidth(), std::max(1, area.width()));
  const int height = std::max(m_least, std::min(m_wanted, area.height()));
  const QPoint at(area.right() + 1 - width, area.top());
  setSlot(QRect(m_window->mapFromGlobal(at), QSize(width, height)));
}

bool SymbolCard::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_window) {
    if (event->type() == QEvent::Resize && m_open) {
      // After the window's own layout.
      QTimer::singleShot(0, this, [this] {
        if (m_open) {
          place();
        }
      });
    }
  } else if (event->type() == QEvent::ShortcutOverride || event->type() == QEvent::KeyPress) {
    const auto* key = static_cast<QKeyEvent*>(event);
    const bool escape = key->key() == Qt::Key_Escape && key->modifiers() == Qt::NoModifier;
    const bool enter = (key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter) &&
                       (key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) == Qt::NoModifier;
    if (escape || enter) {
      if (event->type() == QEvent::ShortcutOverride) {
        event->accept(); // this card's, not the window's Esc and Enter
        return true;
      }
      if (escape) {
        dismiss();
      } else if (auto* button = qobject_cast<QAbstractButton*>(watched)) {
        button->click();
      } else {
        QGuiApplication::inputMethod()->commit(); // what is being composed
        entered();
      }
      return true;
    }
  }
  return GlassCard::eventFilter(watched, event);
}

void SymbolCard::keyPressEvent(QKeyEvent* event) {
  if (event->key() == Qt::Key_Escape) {
    dismiss();
    return;
  }
  GlassCard::keyPressEvent(event);
}

} // namespace mitcad::symbols
