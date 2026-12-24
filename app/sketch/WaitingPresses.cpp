// SPDX-License-Identifier: MIT
#include "WaitingPresses.hpp"

#include <memory>
#include <utility>

#include <QDebug>
#include <QEvent>
#include <QMouseEvent>
#include <QSize>
#include <QWidget>

#include "SketchController.hpp"
#include "SketchView.hpp"

namespace mitcad::sketch {

namespace {

// What the view shows under a place of it.
struct Shown {
  QString camera; // SketchView::sketchCameraKey
  QSize size;
};

Shown shownBy(const SketchView& viewer) { return {viewer.sketchCameraKey(), viewer.viewWidget().size()}; }

bool sameShown(const Shown& a, const Shown& b) { return a.size == b.size && a.camera == b.camera; }

} // namespace

bool WaitingPresses::keep(SketchHost& host, QObject* context, const SketchView& viewer, const QEvent& event,
                          Take take) {
  const QEvent::Type type = event.type();
  const bool press = type == QEvent::MouseButtonPress || type == QEvent::MouseButtonDblClick;
  if (press || type == QEvent::MouseButtonRelease) {
    if (static_cast<const QMouseEvent&>(event).button() != Qt::LeftButton) {
      return false;
    }
  } else if (type != QEvent::MouseMove || !m_turn.any() ||
             (static_cast<const QMouseEvent&>(event).buttons() & Qt::LeftButton) == 0) {
    // A pointer that only moves hovers at once; with the button held it
    // follows the press that waits (a drag).
    return false;
  }
  const std::shared_ptr<QEvent> copy(event.clone());
  const bool waits =
      m_turn.waits(host, context, [copy, press, &viewer, shown = shownBy(viewer), take = std::move(take)] {
        if (!sameShown(shown, shownBy(viewer))) {
          // Another place is there now: as the view's own waiting click
          // (OcctViewer::takeSuspendedClick), it picks nothing.
          if (press) {
            qInfo().noquote() << QStringLiteral("Sketch press dropped: the view moved while the model computed");
          }
          return;
        }
        if (press) {
          qInfo().noquote() << QStringLiteral("Sketch press goes on: the model is idle");
        }
        take(copy.get());
      });
  if (waits && press) {
    qInfo().noquote() << QStringLiteral("Sketch press waits until the model is idle");
  }
  return waits;
}

void WaitingPresses::drop(const QString& why) {
  if (m_turn.drop() > 0) {
    qInfo().noquote() << QStringLiteral("Sketch presses that waited dropped: %1").arg(why);
  }
}

} // namespace mitcad::sketch
