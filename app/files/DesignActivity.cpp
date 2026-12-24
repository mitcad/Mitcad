// SPDX-License-Identifier: MIT
#include "DesignActivity.hpp"

#include <utility>

#include <QCoreApplication>
#include <QEvent>
#include <QList>

namespace mitcad {
namespace {

// Every open design's; used on the UI thread only.
QList<const DesignActivity*>& designs() {
  static QList<const DesignActivity*> all;
  return all;
}

} // namespace

DesignActivity::DesignActivity(QWidget* window, std::function<bool()> isActive, QObject* parent)
    : QObject(parent), m_window(window), m_isActive(std::move(isActive)) {
  designs().append(this);
  // The application's, not the window's: panels and dialogs are windows of
  // their own.
  QCoreApplication::instance()->installEventFilter(this);
}

DesignActivity::~DesignActivity() { designs().removeAll(this); }

void DesignActivity::viewRested(quint64 revision, bool resized) {
  const bool moved = revision != m_viewRevision && !resized;
  m_viewRevision = revision;
  if (moved) {
    emit worked();
  } else {
    emit viewSettled();
  }
}

const DesignActivity* DesignActivity::ownerOf(const QWidget* widget) {
  // Dialogs and floating panels have the window as their parent.
  for (const QWidget* at = widget; at != nullptr; at = at->parentWidget()) {
    for (const DesignActivity* design : std::as_const(designs())) {
      if (design->m_window.data() == at) {
        return design;
      }
    }
  }
  return nullptr;
}

bool DesignActivity::eventFilter(QObject* watched, QEvent* event) {
  switch (event->type()) {
  case QEvent::KeyPress:
  case QEvent::ShortcutOverride: // a key a shortcut takes gives no KeyPress
  case QEvent::MouseButtonPress:
  case QEvent::MouseButtonDblClick:
  case QEvent::TabletPress:
  case QEvent::TouchBegin:
    if (watched->isWidgetType()) {
      const DesignActivity* owner = ownerOf(static_cast<QWidget*>(watched));
      if (owner == this || (owner == nullptr && m_isActive && m_isActive())) {
        emit input();
      }
    }
    break;
  default:
    break;
  }
  return false;
}

} // namespace mitcad
