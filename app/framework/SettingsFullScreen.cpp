// SPDX-License-Identifier: MIT
#include "SettingsFullScreen.hpp"

#include <utility>

#include <QEvent>
#include <QPoint>
#include <QRect>
#include <QTimer>
#include <QWidget>
#include <QtLogging>

#include "DesignWindows.hpp"
#include "../platform/MacChrome.hpp"

namespace mitcad {

SettingsFullScreen::System SettingsFullScreen::system() {
  System system;
  system.fullScreen = [](QWidget* design) { return mac::inSystemFullScreen(design); };
  system.together = [](QWidget* settings, QWidget* design) { return mac::shownTogether(settings, design); };
  system.setAuxiliary = [](QWidget* settings, bool on) { mac::setFullScreenAuxiliary(settings, on); };
  system.attach = [](QWidget* settings, QWidget* design) { mac::attachAbove(settings, design); };
  system.detach = [](QWidget* settings) { mac::detachFromParent(settings); };
  system.follow = [](QWidget* design, QObject* context, std::function<void(bool, bool)> changed) {
    mac::followSystemFullScreen(design, context, std::move(changed));
  };
  return system;
}

SettingsFullScreen::SettingsFullScreen(QWidget* settings, System system)
    : QObject(settings), m_settings(settings), m_design(settings->parentWidget()), m_system(std::move(system)) {
  if (m_design.isNull()) {
    return;
  }
  m_design->installEventFilter(this);
  m_system.follow(m_design.data(), this, [this](bool on, bool ended) { systemChanged(on, ended); });
}

QWidget* SettingsFullScreen::designWindow() const { return m_design.isNull() ? nullptr : m_design->window(); }

bool SettingsFullScreen::overFullScreen() const {
  QWidget* const design = designWindow();
  return design != nullptr && (m_entering || m_leaving || m_system.fullScreen(design));
}

void SettingsFullScreen::beforeShowAgain() {
  QWidget* const design = designWindow();
  if (design == nullptr || !m_settings->isVisible()) {
    return;
  }
  if (!overFullScreen()) {
    if (m_auxiliary) {
      m_settings->hide(); // still over another document window's full screen
      release();
    }
    return;
  }
  const bool minimized = m_settings->isMinimized();
  if (m_attached == design && !minimized) {
    return; // over the design already
  }
  if (!minimized && m_system.together(m_settings, design)) {
    beforeShown();
    afterShown();
    return;
  }
  m_settings->hide();
  if (minimized) {
    m_settings->setWindowState(m_settings->windowState() & ~Qt::WindowMinimized);
  }
  if (m_settings->screen() != design->screen()) {
    QRect place = m_settings->frameGeometry();
    place.moveCenter(design->frameGeometry().center());
    m_settings->move(place.topLeft());
  }
}

void SettingsFullScreen::beforeShown() {
  if (!overFullScreen()) {
    release();
    return;
  }
  m_over = designWindow();
  if (!m_auxiliary) {
    m_auxiliary = true;
    m_system.setAuxiliary(m_settings, true);
  }
}

void SettingsFullScreen::afterShown() {
  // During the animation its end attaches it, or makes it ordinary again.
  if (m_auxiliary && !m_entering && !m_leaving && m_settings->isVisible()) {
    attachNow();
  }
}

void SettingsFullScreen::beforeHidden() {
  if (!m_attached.isNull()) {
    m_system.detach(m_settings);
    m_attached = nullptr;
  }
}

void SettingsFullScreen::beforeClosed() {
  QWidget* const design = m_attached.data();
  if (design == nullptr) {
    return;
  }
  const bool keyboard = m_settings->isActiveWindow();
  beforeHidden();
  if (keyboard) {
    design->activateWindow();
  }
}

void SettingsFullScreen::attachNow() {
  QWidget* const design = designWindow();
  if (design == nullptr || m_attached == design || !m_system.fullScreen(design)) {
    return;
  }
  beforeHidden();
  m_system.attach(m_settings, design);
  m_attached = design;
  qInfo().noquote() << QStringLiteral("Settings: over the full-screen design");
}

void SettingsFullScreen::release() {
  beforeHidden();
  m_over = nullptr;
  if (!m_auxiliary) {
    return;
  }
  m_auxiliary = false;
  m_system.setAuxiliary(m_settings, false);
  qInfo().noquote() << QStringLiteral("Settings: an ordinary window again");
}

void SettingsFullScreen::systemChanged(bool on, bool ended) {
  m_entering = on && !ended;
  m_leaving = !on && !ended;
  if (on && ended) {
    // Asked for during the animation. One that was open before stays where
    // it is until it is asked for (beforeShowAgain).
    afterShown();
  } else if (m_leaving) {
    // Not moved along as the design's window goes back to its place.
    beforeHidden();
  } else if (!on) {
    release();
  }
}

bool SettingsFullScreen::eventFilter(QObject* watched, QEvent* event) {
  if (event->type() == QEvent::ParentChange && watched == m_design.data() && !m_moveQueued) {
    // Taken from one document window before it is put in the other.
    m_moveQueued = true;
    QTimer::singleShot(0, this, [this] {
      m_moveQueued = false;
      designMoved();
    });
  }
  return QObject::eventFilter(watched, event);
}

void SettingsFullScreen::designMoved() {
  // The animation was the other window's.
  m_entering = false;
  m_leaving = false;
  // An ordinary one stays where it is until it is asked for.
  if (!m_auxiliary || m_over == designWindow()) {
    return;
  }
  if (!m_settings->isVisible()) {
    release();
    return;
  }
  showInDesignSpace();
}

void SettingsFullScreen::showInDesignSpace() {
  m_settings->hide();
  release();
  // The show event looks at the design's window now.
  showWithoutActivating(m_settings, [](QWidget* window) { window->show(); });
}

} // namespace mitcad
