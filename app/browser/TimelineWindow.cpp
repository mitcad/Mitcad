// SPDX-License-Identifier: MIT
#include "TimelineWindow.hpp"

#include <QAction>
#include <QCloseEvent>
#include <QEvent>
#include <QHBoxLayout>
#include <QToolButton>
#include <QVBoxLayout>

#include <utility>

#include "../framework/FloatingPanelWindow.hpp"

namespace mitcad {

TimelineWindow::TimelineWindow(QWidget* designWindow, QAction* back)
    : QWidget(designWindow, FloatingPanelWindow::windowFlags(true)), m_designWindow(designWindow) {
  setObjectName(QStringLiteral("timelineWindow"));
  setWindowTitle(tr("Timeline"));
  setAttribute(Qt::WA_DeleteOnClose, false);
  setAutoFillBackground(true);
  m_row = new QHBoxLayout(this);
  m_row->setContentsMargins(2, 4, 8, 4);
  m_row->setSpacing(4);
  // The strip at its left, as the Docked timeline's title strip: the way
  // back into the design window.
  auto* strip = new QVBoxLayout;
  strip->setContentsMargins(0, 0, 0, 0);
  auto* button = new QToolButton(this);
  button->setObjectName(QStringLiteral("timelineWindowBack"));
  button->setAutoRaise(true);
  button->setToolButtonStyle(Qt::ToolButtonIconOnly);
  button->setFocusPolicy(Qt::NoFocus);
  if (back != nullptr) {
    button->setDefaultAction(back);
  }
  strip->addWidget(button, 0, Qt::AlignTop);
  strip->addStretch(1);
  m_row->addLayout(strip);
  m_settle.setSingleShot(true);
  m_settle.setInterval(300);
  connect(&m_settle, &QTimer::timeout, this, [this] {
    if (placed && isVisible()) {
      placed();
    }
  });
}

void TimelineWindow::setPlace(QWidget* place) {
  if (place == nullptr || place == m_place) {
    return;
  }
  m_place = place;
  m_row->addWidget(place, 1);
  place->show();
}

QWidget* TimelineWindow::takePlace() {
  QWidget* place = m_place;
  if (place != nullptr) {
    m_row->removeWidget(place);
    m_place = nullptr;
  }
  return place;
}

bool TimelineWindow::event(QEvent* event) {
  switch (event->type()) {
  case QEvent::WindowActivate:
    lendShortcuts();
    break;
  case QEvent::Hide:
    returnShortcuts();
    break;
  case QEvent::Move:
  case QEvent::Resize:
  // Shown again where it was hidden (back in its window after Restore
  // Default Layout forgot its place, at the same default place): no move
  // follows, so its place is kept from the showing too.
  case QEvent::Show:
    m_settle.start();
    break;
  case QEvent::Close:
    // The system's close button hides it as clearing View › Panels ›
    // Timeline does; the window stays for the next showing.
    if (closed) {
      event->ignore();
      closed();
      return true;
    }
    break;
  default:
    break;
  }
  return QWidget::event(event);
}

void TimelineWindow::lendShortcuts() {
  returnShortcuts();
  if (m_designWindow == nullptr) {
    return;
  }
  const QList<QAction*> own = actions();
  for (QAction* action : FloatingPanelWindow::windowShortcuts(m_designWindow->window())) {
    if (!own.contains(action)) {
      addAction(action);
      m_lent.append(action);
    }
  }
}

void TimelineWindow::returnShortcuts() {
  for (const QPointer<QAction>& action : std::as_const(m_lent)) {
    if (action != nullptr) {
      removeAction(action);
    }
  }
  m_lent.clear();
}

} // namespace mitcad
