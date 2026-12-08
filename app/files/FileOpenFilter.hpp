// SPDX-License-Identifier: MIT
#pragma once

#include <QObject>
#include <QString>
#include <QStringList>

#include <functional>

namespace mitcad {

// Takes the files the system asks the application to open: on macOS, a
// double-click or Open With in Finder, a file dropped on the Dock icon and
// `open -a Mitcad file` arrive as a QFileOpenEvent at the QApplication,
// possibly before the main window exists (elsewhere none ever arrives).
// A mitcad:// link the system opens there (mitcad#2403) comes the same way
// and is handed on as its text (the handler gives it to LinkReceiver).
// Installed on the application; the paths wait until setHandler says the
// window is ready, and then come one at a time, never while a modal dialog
// (a question at start-up, a save prompt) runs.
class FileOpenFilter : public QObject {
public:
  explicit FileOpenFilter(QObject* parent = nullptr);

  // The window is ready: opens what has been queued and what comes later.
  void setHandler(std::function<void(const QString&)> handler);
  // Whether a file or a link has arrived since the start (queued or
  // opened): the Start action waits for nothing then (mitcad#3546).
  bool received() const { return m_received; }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void schedule();
  void deliverNext();

  std::function<void(const QString&)> m_handler;
  QStringList m_pending;
  bool m_scheduled = false;
  bool m_received = false;
};

} // namespace mitcad
