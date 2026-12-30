// SPDX-License-Identifier: MIT
// The Object snap menu of 2D drafting (mitcad#7755,
// app/command-notes/object-snap-menu.md): its entries, and the gesture that
// opens it, Shift + right-click at a point prompt (or the keyboard's menu
// key). Plain Qt Widgets; DrawingWorkspaceSnapMenu.cpp shows it and keeps
// what is chosen in it.
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QPoint>
#include <QPointF>
#include <QString>

#include <functional>
#include <optional>

class QMenu;
class QWidget;

namespace mitcad::drawings {

// Whether an object snap runs: as the menu's choices for the drawing
// (`changes`, by the snap's name) have it, else as the drawing's saved
// running snaps do.
bool draftSnapRuns(const QString& kind, const QJsonArray& running, const QJsonObject& changes);

// Fills the menu: a checkable entry for each object snap, checked while it
// runs, its data the snap's name in the API ("midpoint"); after a separator
// the one-time actions, their data what is typed at the prompt for them
// ("m2p"), disabled when the step takes none (`oneTime` false).
void fillDraftSnapMenu(QMenu& menu, const QJsonArray& running, const QJsonObject& changes, bool oneTime);

// The menu's object snaps in English for the log: "Endpoint on, Midpoint
// off, …".
QString draftSnapMenuLog(const QMenu& menu);

// The gesture that opens the menu on one widget. A right press with Shift
// held and no other button down, while `asks` says that a point is asked, is
// taken whole: its press, its release and the context menu event the system
// sends with either never reach the widget, whose own right click (a
// command's Esc, a menu) then does nothing. `open` gets the release's place
// on the screen, unless the pointer was dragged away. The context menu event
// of the keyboard's menu key opens it too.
class DraftSnapMenuGesture : public QObject {
public:
  // What opens the menu: both, or on the command line's field, whose right
  // click is the text's, the key alone.
  enum class Takes { MouseAndKey, KeyOnly };

  DraftSnapMenuGesture(QWidget* area, Takes takes, std::function<bool()> asks,
                       std::function<void(const QPoint& global)> open);

  // How far a click may move between its press and its release, pixels.
  static constexpr double kClickPixels = 4.0;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  QWidget* area_;
  Takes takes_;
  std::function<bool()> asks_;
  std::function<void(const QPoint&)> open_;
  // Where the press taken was; none while none is held.
  std::optional<QPointF> pressed_;
  // Another button went down meanwhile: no click.
  bool spoiled_ = false;
  // The mouse's context menu event belongs to the press taken.
  bool ownsMenuEvent_ = false;
};

} // namespace mitcad::drawings
