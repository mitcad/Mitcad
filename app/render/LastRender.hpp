// SPDX-License-Identifier: MIT
#pragma once

// The newest finished final render of a design window (mitcad#4089, GitHub
// mitcad/Mitcad#1420): Render Image (RenderImageDialog) and the Render
// workspace's Output stage render with a panel each (RenderImagePanel).
// Each panel kept its own last image, so Save… in one wrote an older
// render than the one the other had just made. Both now share this one:
// Save… in either writes the newest render of the design, and a panel
// shows that render as soon as it is there. Qt Core only (the unit test
// last_render reads it).

#include <cstdint>
#include <functional>
#include <memory>
#include <utility>
#include <vector>

#include <QDateTime>
#include <QJsonObject>
#include <QObject>
#include <QPointer>
#include <QSize>
#include <QString>

class QTemporaryDir;

namespace mitcad::render {

// A finished final render: its image file and what Save… needs with it.
struct FinishedImage {
  // The render's temporary folder: kept as long as the render is offered,
  // also once the panel that made it starts another render.
  std::shared_ptr<QTemporaryDir> folder;
  QString path;    // the image file (the worker's "done" path)
  QString preview; // the small preview PNG beside it
  QString format;  // its output.format
  QJsonObject view; // render::finalView: the projection of the measurements drawn over it
  QSize size;
  int samples = 0;
  double seconds = 0.0;
  QDateTime finished;
  std::uint64_t number = 0; // 1, 2, …: the window's renders in turn; 0: none yet
  // Rendered through the view's own camera (not a shot, a named view or a
  // row of Render All Shots): the Render workspace's Save… numbers its
  // file (mitcad#5432).
  bool currentView = false;
};

// The render for the log: "render 2 of 320 x 240 pixels, finished
// 2026-12-10 14:03:12"; "no render" when there is none.
QString describeRender(const FinishedImage& image);

// One per owner (the design window's 3D view), a child of it, so that each
// design has its own newest render.
class LastRender : public QObject {
public:
  // The owner's, made at the first call.
  static LastRender& of(QObject& owner);

  // The newest finished render (number 0: none yet).
  const FinishedImage& image() const { return m_image; }
  // A render finished: it is the newest now, numbered after the last one
  // (its `number` is set here); each watcher is told.
  void set(FinishedImage image);
  // `callback` runs after each set() as long as `receiver` lives.
  void watch(QObject* receiver, std::function<void()> callback);

private:
  explicit LastRender(QObject* owner);

  FinishedImage m_image;
  std::uint64_t m_count = 0;
  std::vector<std::pair<QPointer<QObject>, std::function<void()>>> m_watchers;
};

} // namespace mitcad::render
