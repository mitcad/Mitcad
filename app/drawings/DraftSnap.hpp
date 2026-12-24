// SPDX-License-Identifier: MIT
// 2D drafting snaps on a drawing's sheet (mitcad#4738, docs/ui-conventions.md
// "Drafting snaps and tracking", app/COMMANDS.md "2D drafting: snaps and
// tracking"): while a drafting command asks for a point, each move of the
// pointer over the sheet asks the model's drafting_snap query where a
// click there lands (the model looks only at the entities near the
// pointer, through the space's index). The view marks an object snap with
// the sketch's snap markers (sketch/SnapMarkers.hpp), shows its hint at the
// pointer, draws the tracking, polar, ortho and extension lines dotted and
// the acquired tracking points as small crosses; a left click gives the
// snapped point to the command line. The pointer resting on a snap point
// acquires it for tracking: the model keeps the acquired points, the view
// sends its clock with each move and asks again once the pointer has
// rested (kRestMs). At a point step that takes an object too
// (mitcad#5562: a dimension's first extension line origin) the answer names
// the object a click takes away from any snap point (`object`): the click
// gives that object, the pointer resting there highlights it (through the
// live preview, DraftPreview.hpp); Shift held keeps a plain point.
#pragma once

#include <QElapsedTimer>
#include <QJsonObject>
#include <QLineF>
#include <QObject>
#include <QPointF>
#include <QPointer>
#include <QString>
#include <QVector>
#include <QWidget>

#include <functional>
#include <optional>
#include <utility>

#include "sketch/SnapMarkers.hpp"

class QPainter;
class QTimer;

namespace mitcad::drawings {

// One answer of the model's drafting_snap query, as the view draws it.
struct DraftSnap {
  // An answer came (the query was not refused).
  bool valid = false;
  // Where a click lands, in the sheet's millimetres.
  QPointF point;
  // The object snap that holds it (endpoint, midpoint, center, node,
  // quadrant, intersection, apparent_intersection, extension, insertion,
  // perpendicular, tangent, nearest, parallel, origin); empty when none
  // does.
  QString snap;
  // The guide that holds it when no object snap does (polar, ortho,
  // tracking, grid); empty when none does.
  QString guide;
  // The model's hint: the snap's or the guide's English name, a guide's
  // length and angle after ": " in the drawing's formats.
  QString hint;
  // The tracking, polar, ortho, extension, parallel, perpendicular and
  // tangent lines, from where they start to the point.
  QVector<QLineF> lines;
  // The acquired and the temporary tracking points.
  QVector<QPointF> acquired;
  // At a point step that takes an object too (mitcad#5562): the object a
  // click there takes instead of the point, by its handle; empty for none.
  QString object;

  bool snapped() const { return !snap.isEmpty() || !guide.isEmpty(); }
  static DraftSnap fromAnswer(const QJsonObject& answer);
};

// The marker a drafting snap is drawn with: the sketch's square for an
// end and for the origin (as the sketch marks its origin), its triangle for a middle, its circle for a centre, its diamond for
// a quadrant, its x in the square for an intersection (also an apparent
// one, and where two guides cross), its small x on a curve for an
// extension and one guide; the drafting snaps' own for a tangent, a
// perpendicular, a node, an insertion, the nearest point and parallel;
// none for the grid and no snap.
sketch::SnapMarker draftSnapMarker(const DraftSnap& snap);
// A snap's or a guide's name as the hint shows it, translated.
QString draftSnapName(const QString& kind);
// The hint at the pointer, translated: the name, and a guide's length and
// angle as the model wrote them in the drawing's formats.
QString draftSnapHint(const DraftSnap& snap);
// One line for the log and the UI tests: "endpoint at 10,0", "tracking at
// 350,200 (2 acquired)", "object 2A at 30,10" (mitcad#5562), "none".
QString draftSnapLog(const DraftSnap& snap);

// The snaps of one drawing view: asks the model as the pointer moves and
// rests while a drafting command asks for a point, and draws the answer.
class DraftSnapper : public QObject {
public:
  // drafting_snap's answer for the pointer (sheet mm) with the aperture
  // (mm) and, when given, the pointer's clock (seconds); empty when the
  // query was refused.
  using Query = std::function<QJsonObject(const QPointF& at, double aperture, std::optional<double> time)>;

  explicit DraftSnapper(QObject* parent = nullptr);

  void setQuery(Query query) { query_ = std::move(query); }
  // Whether a drafting command asks for a point (or a length or an angle
  // from its base point) now.
  void setActive(std::function<bool()> active) { active_ = std::move(active); }
  // Gives the clicked point, snapped, to the command line.
  void setGive(std::function<void(const QPointF& at)> give) { give_ = std::move(give); }
  // Gives the object clicked (its handle) and where, to the command line,
  // at a point step that takes an object too (mitcad#5562).
  void setGivePick(std::function<void(const QString& handle, const QPointF& at)> give) {
    givePick_ = std::move(give);
  }
  // Whether Shift is held: a click then gives a plain point, never an
  // object, and none is highlighted. Left unset, the keyboard's state.
  void setPlainPoint(std::function<bool()> plain) { plain_ = std::move(plain); }
  // Where the pointer is (sheet mm), none when it left: the direction of
  // a typed direct distance.
  void setPointer(std::function<void(std::optional<QPointF> at)> pointer) { pointer_ = std::move(pointer); }
  // Where a click would land after each answer (the snapped point, the
  // pointer itself when the query was refused), with a pixel's reach there;
  // none when the snap is cleared: the live preview's pointer
  // (mitcad#5542, DraftPreview.hpp).
  void setSnapped(std::function<void(std::optional<QPointF> at, double pixel)> snapped) {
    snapped_ = std::move(snapped);
  }
  // The view repainted when the snap changes.
  void setView(QWidget* view) { view_ = view; }
  // Whether the area the snap is drawn on has a dark background
  // (mitcad#5227): the marker in the dark variant of its role there.
  void setDarkBackground(std::function<bool()> dark) { dark_ = std::move(dark); }

  // The view's hooks (DrawingSheetView::setDraftHooks): a move of the
  // pointer with the view's millimetres per pixel, a left press, the
  // pointer leaving; each returns whether it took the event.
  bool move(const QPointF& at, double mmPerPixel);
  bool press(const QPointF& at, double mmPerPixel);
  void leave();
  // Draws the snap over the sheet, `toWidget` mapping sheet mm to the
  // view's pixels.
  void paint(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) const;
  // The command line answered: asks again where the pointer is while a
  // point is asked, else clears the snap.
  void refresh();

  const DraftSnap& current() const { return current_; }
  // The object a click at the pointer would take now (mitcad#5562): the
  // answer's, unless Shift is held; empty for none.
  QString object() const;

  // The aperture: how far from the pointer an object snap reaches, view
  // pixels (as the 3D sketch's snaps' reach, Sketch3dTools.cpp).
  static constexpr double kAperturePixels = 10.0;
  // How long after the last move the view asks again, so that a pointer
  // resting on a snap point acquires it (the model's DWELL is 0.4 s).
  static constexpr int kRestMs = 450;

private:
  // Asks the model where the pointer is, with the clock.
  void ask();
  void show(const DraftSnap& snap);
  void clear();
  bool active() const;
  bool plain() const;

  Query query_;
  std::function<bool()> active_;
  std::function<void(const QPointF&)> give_;
  std::function<void(const QString&, const QPointF&)> givePick_;
  std::function<bool()> plain_;
  std::function<void(std::optional<QPointF>)> pointer_;
  std::function<void(std::optional<QPointF>, double)> snapped_;
  std::function<bool()> dark_;
  QPointer<QWidget> view_;
  QTimer* rest_ = nullptr;
  QElapsedTimer clock_;
  std::optional<QPointF> at_;
  double mmPerPixel_ = 1.0;
  DraftSnap current_;
  QString logged_;
};

} // namespace mitcad::drawings
