// SPDX-License-Identifier: MIT
#include "EditSight.hpp"

#include <QApplication>
#include <QWidget>

#include "../framework/DesignWindows.hpp"
#include "DocumentHost.hpp"

namespace mitcad {

EditSight::EditSight(DocumentHost& host, QWidget* window) : m_host(host), m_window(window) {
  // Sent after the field left has committed what was typed in it.
  connect(qApp, &QApplication::focusChanged, this, [this](QWidget*, QWidget* now) {
    const bool here = now != nullptr && (now == m_window || m_window->isAncestorOf(now));
    m_focused = here ? m_host.showForEditLater() : ShowDesign();
  });
}

ShowDesign EditSight::onEdit() const {
  if (!designWindowKept(m_window)) {
    return [] {};
  }
  if (m_focused && !m_window->isActiveWindow()) {
    return m_focused;
  }
  return m_host.showForEditLater();
}

} // namespace mitcad
