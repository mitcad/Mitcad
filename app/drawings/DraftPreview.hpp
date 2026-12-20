// SPDX-License-Identifier: MIT
// Live previews of the 2D drafting commands (mitcad#5542,
// docs/ui-conventions.md "Drafting previews", app/COMMANDS.md "2D drafting:
// live previews"): while a drafting command runs, the drawing area shows
// what its next step would do before the click. A step with a base point
// (the prompt's `base`: a line's last point, Move's base point, a circle's
// centre) draws the rubber band from it to the snapped pointer at once,
// without asking the model; after each snap answer the view asks the
// model's `drafting_preview` with the snapped pointer (an entity step: the
// entity a click there would pick) and draws the entities the step would
// add and the new form of those it would change in the preview color, over
// the present form of those it would change or remove, dimmed into the
// background. At a step that takes entities of some types (a dimension's
// line, also its first extension line origin's step, which takes the
// object clicked away from a snap point: mitcad#5562) the object a click
// would pick is drawn in the hover color, a polyline's segment alone.
//
// The question is asked at most once per frame of the pointer (kFrameMs),
// after the moves waiting in the event queue, never from the move itself;
// an answer of a pointer or a step that is no longer the current one is
// dropped and asked again. Logs (for the UI tests) "Drafting preview:
// <what it draws>" (draftPreviewLog) when that changes.
#pragma once

#include <QColor>
#include <QElapsedTimer>
#include <QJsonObject>
#include <QObject>
#include <QPointF>
#include <QPointer>
#include <QRectF>
#include <QString>
#include <QWidget>

#include <functional>
#include <optional>
#include <utility>

#include "DraftingTiles.hpp"

class QPainter;
class QTimer;

namespace mitcad::drawings {

// One answer of `drafting_preview` (core/model-api/src/reference/drafting.md, "2D
// drafting: live previews of the running command"), as the view draws it.
struct DraftPreviewShapes {
  // The model gave the step the pointer.
  bool previewed = false;
  QString command;
  QString ask;
  std::optional<QPointF> base;
  int added = 0;
  int changed = 0;
  int removed = 0;
  // The added and changed entities in their new form, and the changed and
  // removed ones in their present form, each one pen group.
  DraftingTile draw;
  DraftingTile hide;
  int drawn = 0;
  bool more = false;
  // Why the step refuses the pointer, in words.
  QString message;
  // The object a click would pick (mitcad#5562), by its handle, and how
  // it is drawn; empty for none.
  QString picked;
  DraftingTile pickedDraw;

  static DraftPreviewShapes fromAnswer(const QJsonObject& answer);
  // The box of what `draw` draws (its lines, fills, dots and texts'
  // starts), in the space's coordinates; none when it draws nothing.
  std::optional<QRectF> drawBox() const;
};

// What the preview draws, one line for the log and the UI tests:
// "line point at 50,0 from 0,0: 1 added, 0 changed, 0 removed, draws 1
// within 0,0 50,0" (no band: no "from"; nothing drawn: no "within"), a
// refused step's "… not previewed: <message>", "none" for no preview; the
// object a click would pick after it: ", picks 2A" (mitcad#5562).
QString draftPreviewLog(const std::optional<QPointF>& pointer, const std::optional<QPointF>& base,
                        const DraftPreviewShapes& shapes);

// The preview of one drawing area (the sheet's paper space or the Model
// tab's model space): told each answer of the command line and each snap
// answer, asks the model and draws.
class DraftPreviewer : public QObject {
public:
  // `drafting_preview` for the pointer (the space's units; `pixel`: how
  // far a pixel reaches there); empty when the query was refused or not
  // asked (an entity step with nothing under the pointer).
  using Query = std::function<QJsonObject(const QPointF& at, double pixel)>;

  explicit DraftPreviewer(QObject* parent = nullptr);

  void setQuery(Query query) { query_ = std::move(query); }
  // Whether this area's drawing runs the command now (the area is the one
  // shown).
  void setActive(std::function<bool()> active) { active_ = std::move(active); }
  // The area repainted when the preview changes.
  void setView(QWidget* view) { view_ = view; }
  // The background drawn (the dimmed entities are painted over in it) and
  // whether it is a dark one (the preview color's variant there).
  void setBackground(std::function<QColor()> background) { background_ = std::move(background); }
  // The color the object a click would pick is drawn in (the hover's);
  // left unset, the preview's.
  void setPickColor(std::function<QColor()> color) { pickColor_ = std::move(color); }

  // The command line answered: the step and its base point (the prompt's
  // `base`); what was previewed for the step before is gone.
  void takeResponse(const QJsonObject& response);
  // The pointer, snapped, where a click would give it (the space's units)
  // with a pixel's reach there; none when it left the area or no point is
  // asked. `band`: the step takes a point (or a distance or an angle from
  // its base), so that the rubber band is drawn.
  void pointAt(std::optional<QPointF> at, double pixel, bool band);
  // Draws the preview, `toWidget` mapping the space's points to the
  // painter's: under the snap's marker, over the drawing.
  void paint(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) const;

  const DraftPreviewShapes& shapes() const { return shapes_; }
  std::optional<QPointF> pointer() const { return point_; }
  std::optional<QPointF> base() const { return base_; }

  // At most one question a frame of the pointer.
  static constexpr int kFrameMs = 16;

private:
  void schedule();
  void ask();
  void log();
  void repaint();
  bool active() const { return !active_ || active_(); }

  Query query_;
  std::function<bool()> active_;
  std::function<QColor()> background_;
  std::function<QColor()> pickColor_;
  QPointer<QWidget> view_;
  QTimer* frame_ = nullptr;
  QElapsedTimer sinceAsked_;
  // The step's count (each command line answer is a new step) and the
  // running command.
  quint64 step_ = 0;
  QString command_;
  std::optional<QPointF> base_;
  std::optional<QPointF> point_;
  double pixel_ = 1.0;
  bool band_ = false;
  // The answer drawn, and the pointer and step it was asked for.
  DraftPreviewShapes shapes_;
  std::optional<QPointF> shapesAt_;
  quint64 shapesStep_ = 0;
  QString logged_;
};

} // namespace mitcad::drawings
