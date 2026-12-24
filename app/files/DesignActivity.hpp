// SPDX-License-Identifier: MIT
#pragma once

// What the user does in a design's window (mitcad#6378), told from one place
// to what counts it: the edit lock's idle time (LockController::activity)
// and the design's Active time (WorkTime.hpp).

#include <functional>

#include <QObject>
#include <QPointer>
#include <QWidget>

class QEvent;

namespace mitcad {

class DesignActivity : public QObject {
  Q_OBJECT

public:
  // `window`: the design's window. `isActive`: whether it is the active
  // design's, which takes the keys and clicks of windows that belong to no
  // design (the document frame's tab bar, a window without a parent).
  DesignActivity(QWidget* window, std::function<bool()> isActive, QObject* parent);
  ~DesignActivity() override;

  // A command, a model command that ran, a selection: never a frame drawn
  // for a highlight under the mouse, an autosave or a job in the background.
  void work() { emit worked(); }
  // The 3D view came to rest (OcctViewer::cameraRested) with its camera's
  // `revision`: `worked` when the camera moved since the last rest and not
  // because the view was resized (`resized`). The view rests again also
  // with the camera where it was, when what lies around it changed: a
  // message that fades by itself, for one. That is `viewSettled`.
  void viewRested(quint64 revision, bool resized);

signals:
  void worked();
  // The view rested without a move of its camera. The edit lock counts it,
  // the design's Active time does not.
  void viewSettled();
  // A key press or a click in the design's window, its panels or its
  // dialogs. Moving the mouse is none. The edit lock does not count these.
  void input();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // The design whose window `widget` is in or belongs to, null for none.
  static const DesignActivity* ownerOf(const QWidget* widget);

  QPointer<QWidget> m_window;
  std::function<bool()> m_isActive;
  quint64 m_viewRevision = 0; // the camera's at the view's last rest
};

} // namespace mitcad
