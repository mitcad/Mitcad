// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QPoint>
#include <QPointer>
#include <QRect>
#include <QString>

#include "GlassCard.hpp"

#include "mitcad_bridge/lib.h"

class QEvent;
class QLabel;
class QWidget;

namespace mitcad {

class BusyMark;

// The wait for a long job that leaves the 3D view free (Generate): instead
// of a dialog over the window, a small card beside what is computed, with a
// turning mark, its name, the time so far and Cancel. Meanwhile the view
// turns, pans and zooms; every other press, key and wheel for the window and
// the windows that belong to it (Parameters, a floated panel) is dropped,
// since the job has the design. Esc and Cancel ask the job to stop.
class ViewWait : public GlassCard {
  Q_OBJECT

public:
  // Whether a press at a place of the view (in its coordinates) moves the
  // camera, and picks nothing.
  using Navigates = std::function<bool(const QPoint&, Qt::MouseButton, Qt::KeyboardModifiers)>;
  // Where what is computed now has its row, on the screen; empty: nowhere in
  // sight.
  using RowOf = std::function<QRect(const JobProgress&)>;

  ViewWait(QWidget* window, QWidget* view, Navigates navigates, RowOf rowOf);
  ~ViewWait() override;

  void showProgress(const QString& stage, const JobProgress& progress, qint64 elapsedMs);

signals:
  // The first time the user asks to stop.
  void cancelRequested();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void requestCancel();
  void place(const QRect& row);
  bool dropped(QWidget* widget, QEvent* event);

  QPointer<QWidget> m_window;
  QPointer<QWidget> m_view;
  Navigates m_navigates;
  RowOf m_rowOf;
  BusyMark* m_mark = nullptr;
  QLabel* m_name = nullptr;
  QLabel* m_time = nullptr;
  QToolButton* m_cancel = nullptr;
  bool m_dragging = false; // a press that moves the camera is held
  bool m_cancelling = false;
};

} // namespace mitcad
