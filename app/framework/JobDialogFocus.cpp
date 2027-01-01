// SPDX-License-Identifier: MIT
#include "JobDialogFocus.hpp"

#include <QApplication>
#include <QtGlobal>

#include "DesignWindows.hpp"
#include "Dialogs.hpp"

#if defined(Q_OS_UNIX) && !defined(Q_OS_MACOS)
#define MITCAD_QT_XCB
#include <QWindow>
// Only in this private header (Qt6::GuiPrivate).
#include <QtGui/private/qguiapplication_p.h>
#endif

namespace mitcad {
namespace {

void showQuietly(QWidget* dialog) {
#ifdef MITCAD_QT_XCB
  // On X11 Qt asks for the activation of a window that is the modal one as it
  // shows, whatever WA_ShowWithoutActivating says (QXcbWindow::show). So it
  // shows as one that is not modal, and enters Qt's list of modal windows
  // right after, before any event is handled. Hiding it takes it out again.
  const Qt::WindowModality modality = dialog->windowModality();
  if (modality != Qt::NonModal && QGuiApplication::platformName() == QLatin1String("xcb")) {
    dialog->setWindowModality(Qt::NonModal);
    showWithoutActivating(dialog, showDialog);
    dialog->setWindowModality(modality);
    if (QWindow* handle = dialog->windowHandle()) {
      QGuiApplicationPrivate::showModalWindow(handle);
    }
    return;
  }
#endif
  showWithoutActivating(dialog, showDialog);
}

} // namespace

void JobDialogFocus::show(QWidget* dialog) {
  m_before = QApplication::activeWindow();
  m_quiet = m_before.isNull();
  if (m_quiet) {
    showQuietly(dialog);
  } else {
    showDialog(dialog);
  }
}

QString JobDialogFocus::logNote() const { return m_quiet ? QStringLiteral(" (without the keys)") : QString(); }

QWidget* JobDialogFocus::back(const QWidget* dialog) const {
  if (m_quiet) {
    return nullptr;
  }
  return m_before ? m_before.data() : dialog->parentWidget()->window();
}

} // namespace mitcad
