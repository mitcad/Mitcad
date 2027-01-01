// SPDX-License-Identifier: MIT
#pragma once

#include <optional>
#include <vector>

#include <QPoint>
#include <QPointF>
#include <QString>
#include <QWidget>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "framework/EventFilterGuard.hpp"

namespace mitcad {

class OcctViewer;

// The resize handles of a selected construction plane or axis (mitcad#1748,
// GitHub mitcad/Mitcad#279; app/COMMANDS.md "Origin planes and the size of
// construction geometry"): a small square at each corner of the plane's
// square, a dot at each end of the axis's line, drawn over the 3D view in
// the handles' colour (the selection's while hovered or dragged). A left
// drag on one sets how large the plane or axis is drawn: the corner goes
// where the pointer's ray meets the plane while the opposite corner stays,
// so that width and height are set apart and the middle moves with them
// (mitcad#8084); the line stays centred with the dragged end nearest the
// pointer's ray. A plane has a round handle with a cross in its middle too,
// which moves its rectangle within the plane (mitcad#8084); not while it is
// so small on the screen that the corners' handles would touch it. The new
// outline is drawn while the drag lasts and the size or the shift, rounded
// to a step that fits the zoom, goes to the model on the release (resized,
// reshaped, moved: one undo step each). Only the drawing changes, never the
// datum. The mouse goes through to the view everywhere else; a press on a
// handle stays with it. The handles sit where the plane or axis is drawn
// (mitcad#1827); a handle's context menu offers Reset Size and Position
// while it has a size or a shift of its own (resetRequested: the window
// clears both, one undo step).
//
// For UI tests: "Datum handle <uid> corner <n> at x,y" (an axis's "end
// <n>") and "Datum handle <uid> move at x,y", window coordinates, whenever
// they move; "Datum handle <uid> resized to <mm> mm" (a plane's "<mm> x <mm>
// mm") and "Datum handle <uid> moved to <x>, <y> mm" on a release.
class DatumHandles : public QWidget {
  Q_OBJECT

public:
  struct Target {
    QString uid;
    bool plane = true;
    // In the design (placed by the occurrence that places it): a plane's
    // origin and its in-plane axes, an axis's origin and direction (xAxis).
    gp_Pnt centre;
    gp_Dir xAxis = gp_Dir(1, 0, 0);
    gp_Dir yAxis = gp_Dir(0, 1, 0);
    double size = 100.0;   // as drawn now, mm: the rectangle's width, the line's length
    double height = 100.0; // a plane's rectangle's height, mm
    // A plane's own x and y axes, which its shift is measured along, and
    // the shift it is drawn with now, mm (display_offset).
    gp_Dir planeX = gp_Dir(1, 0, 0);
    gp_Dir planeY = gp_Dir(0, 1, 0);
    double offsetX = 0.0;
    double offsetY = 0.0;
    // Drawn at a size or with a shift of its own (display_size,
    // display_offset): Reset Size and Position clears them.
    bool stored = false;
    bool operator==(const Target& other) const;
  };

  explicit DatumHandles(OcctViewer& viewer);
  ~DatumHandles() override;

  // The handles of a target, or none (hidden). A drag under way keeps its
  // target until it ends.
  void setTarget(const std::optional<Target>& target);
  bool isDragging() const { return m_drag >= 0; }

signals:
  // An axis's new length, mm.
  void resized(const QString& uid, double size);
  // A plane's new width and height and its shift with them, mm (mitcad#8084).
  void reshaped(const QString& uid, double width, double height, double offsetX, double offsetY);
  // A plane's new shift, mm along its x and y axes (mitcad#8084).
  void moved(const QString& uid, double offsetX, double offsetY);
  // Reset Size and Position in a handle's context menu (mitcad#1827,
  // mitcad#8084).
  void resetRequested(const QString& uid);

protected:
  void paintEvent(QPaintEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // What is drawn: a plane's rectangle with its shift, or an axis's line,
  // `width` long.
  struct Shape {
    gp_Pnt centre;
    double width = 0.0;
    double height = 0.0;
    double offsetX = 0.0;
    double offsetY = 0.0;
    bool operator==(const Shape& other) const;
    bool operator!=(const Shape& other) const { return !(*this == other); }
  };
  // As the target is drawn now, without a drag.
  Shape drawnShape() const;
  // The corners (or ends) in the design.
  std::vector<gp_Pnt> handlePoints(const Shape& shape) const;
  // Where the handles are in the view: the corners (or ends) and after a
  // plane's four corners its move handle, where it is clear of them.
  std::vector<QPointF> places(const Shape& shape) const;
  // A handle's context menu (mitcad#1827): Reset Size and Position, while a
  // size or a shift of its own is set.
  void showMenu(const QPoint& globalPosition);
  int handleAt(const QPointF& position) const;
  // What a drag of handle `index` gives with the pointer there; none while
  // the view looks along the plane.
  std::optional<Shape> draggedTo(int index, const QPointF& position) const;
  bool viewerEvent(QEvent* event);
  void publish(); // the handles' areas to the view and their places to the log

  OcctViewer& m_viewer;
  EventFilterGuard m_filter{this};
  std::optional<Target> m_target;
  int m_hover = -1;
  int m_pressed = -1;
  int m_drag = -1;
  bool m_menuPress = false; // a right press on a handle: its release is the handles' too
  QPointF m_pressAt;
  Shape m_dragged; // while m_drag >= 0: what the release gives
  QString m_loggedPlaces;
};

} // namespace mitcad
