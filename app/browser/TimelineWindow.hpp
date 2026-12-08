// SPDX-License-Identifier: MIT
#pragma once

#include <QList>
#include <QPointer>
#include <QTimer>
#include <QWidget>

#include <functional>

class QAction;
class QHBoxLayout;

namespace mitcad {

// The Floating layout's Timeline in a window of its own (mitcad#3663,
// GitHub mitcad/Mitcad#1238; app/COMMANDS.md "The Timeline hidden, revealed
// and in a window of its own"): a normal window of the design window with
// the system's title bar and borders (FloatingPanelWindow::windowFlags),
// which the system moves, resizes, maximizes and tiles on any display, the
// Docked layout's floating panels' kind. At its left a narrow strip with
// the button of View › Panels › Timeline in Separate Window (`back`), which
// puts the Timeline back at the bottom of the design window; then the
// timeline's place (the timeline, or the sketch's items while a sketch is
// edited).
//
// While it is active, the design window's actions whose window shortcuts
// work there are lent to it (as FloatingPanelWindow lends them to a
// floating panel), so that View › Panels › Timeline's key, Undo and the
// rest work with the keyboard in it; they are given back when it is hidden.
class TimelineWindow final : public QWidget {
  Q_OBJECT

public:
  // `designWindow`: the MainWindow it belongs to (its parent; the window
  // whose shortcuts are lent is that widget's top-level window, a document
  // frame's too). `back`: the action of its strip's button.
  TimelineWindow(QWidget* designWindow, QAction* back);

  // The timeline's place in it, and taken out again (null when none).
  void setPlace(QWidget* place);
  QWidget* takePlace();
  QWidget* place() const { return m_place; }

  // The system's close button: the window hides, `closed` is told (View ›
  // Panels › Timeline cleared).
  std::function<void()> closed;
  // Moved or resized by the user or the system, a moment after it settled
  // (its place kept).
  std::function<void()> placed;

protected:
  bool event(QEvent* event) override;

private:
  void lendShortcuts();
  void returnShortcuts();

  QPointer<QWidget> m_designWindow;
  QHBoxLayout* m_row = nullptr;
  QPointer<QWidget> m_place;
  QList<QPointer<QAction>> m_lent;
  QTimer m_settle;
};

} // namespace mitcad
