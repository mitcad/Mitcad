// SPDX-License-Identifier: MIT
// Sketch tools that pick geometry: Trim, Extend, Break and Split at Point
// (a click on a curve),
// the sketch dimension (the kind follows what is picked and where the value
// is placed) and the geometric constraints.
#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>
#include <optional>
#include <tuple>
#include <utility>
#include <vector>

#include <QFontMetricsF>
#include <QHash>
#include <QJsonArray>
#include <QLineF>
#include <QObject>
#include <QPointer>
#include <QPolygonF>
#include <QRectF>
#include <QtLogging>

#include "../OcctViewer.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "FieldClearance.hpp"
#include "MiddlePick.hpp"
#include "OffsetPointPick.hpp"
#include "OffsetPoints.hpp"
#include "SketchConflict.hpp"
#include "SketchController.hpp"
#include "SketchLengthText.hpp"
#include "SketchOverlay.hpp"
#include "SketchPreferences.hpp"
#include "SketchTool.hpp"
#include "SymbolFilter.hpp"
#include "ToolSupport.hpp"
#include "TrimPiece.hpp"

namespace mitcad::sketch {
namespace {

using Style = ToolPreview::Style;

bool isPoint(const SketchModel& model, const QString& id) { return model.point(id) != nullptr; }

// A point or the midpoint of a line or an arc (mitcad#3356): what a
// constraint's point takes.
bool isPosition(const SketchModel& model, const QString& id) { return isPoint(model, id) || model.isMidpoint(id); }

// A position, or the tip of a Fit Point Spline's tangent handle
// (mitcad#6707): what Coincident and the alignment of two points take.
bool isPositionOrTip(const SketchModel& model, const QString& id) {
  return isPosition(model, id) || model.isHandle(id);
}

// The constraints whose points take the midpoint of a line or an arc
// (mitcad#3356).
bool takesMidpoints(const QString& type) {
  return type == QStringLiteral("coincident") || type == QStringLiteral("horizontal_vertical") ||
         type == QStringLiteral("symmetric");
}

bool isLine(const SketchModel& model, const QString& id) {
  const CurveData* c = model.curve(id);
  return c != nullptr && c->isLine();
}

// The kind of the item `id` that blocks a change (mitcad#3303): what the
// Replace notices say of it. Read while the sketch still has it.
BlockerKind blockerKind(const SketchModel& model, const QString& id) {
  if (model.dimension(id) != nullptr) {
    return BlockerKind::Dimension;
  }
  if (model.constraint(id) != nullptr) {
    return BlockerKind::Constraint;
  }
  return BlockerKind::Unknown;
}

// ---------------------------------------------------------------------------
// Trim and Extend

// The piece of a curve between its cuts around `at` (TrimPiece.hpp, the
// model's rule, mitcad#3681): the curves crossing it and the sketch points
// lying on it.
PieceRange pieceRange(const SketchModel& model, const CurveData& c, const V2& at) {
  return trimRange(model.curves, model.points, c, at);
}

std::vector<V2> trimPiece(const SketchModel& model, const CurveData& c, const V2& at, double step) {
  return piecePoints(c, pieceRange(model, c, at), step);
}

// What a click on a curve does: Trim, Extend, Break (split at the crossings
// around the click) or Split at Point (mitcad#2108).
enum class ClickMode { Trim, Extend, Break, Split };

// The constraints and dimensions on any of `pieces` or their ends (the
// split points among them), as "collinear c3 c9, coincident p10 c4,
// radius c5", for the log (mitcad#2108).
QString piecesHeld(const SketchModel& model, const QStringList& pieces) {
  QStringList held;
  QStringList items = pieces;
  for (const QString& piece : pieces) {
    if (const CurveData* c = model.curve(piece)) {
      for (const QString& end : {c->start, c->end}) {
        if (!end.isEmpty() && !items.contains(end)) {
          items << end;
        }
      }
    }
  }
  const auto on = [&items](const QStringList& refs) {
    return std::any_of(refs.begin(), refs.end(), [&items](const QString& r) { return items.contains(r); });
  };
  for (const ConstraintData& k : model.constraints) {
    if (on(k.refs)) {
      held << QStringLiteral("%1 %2").arg(k.type, k.refs.join(QLatin1Char(' ')));
    }
  }
  for (const DimensionData& d : model.dimensions) {
    // The label of an offset without a dimension holds nothing (mitcad#7206).
    if (on(d.refs) && !d.isDerivedOffset()) {
      held << QStringLiteral("%1 %2%3").arg(d.type, d.refs.join(QLatin1Char(' ')),
                                             d.driven ? QStringLiteral(" (driven)") : QString());
    }
  }
  return held.isEmpty() ? QStringLiteral("nothing") : held.join(QStringLiteral(", "));
}

class TrimTool : public SketchTool {
public:
  TrimTool(SketchController& c, ClickMode mode) : SketchTool(c), m_mode(mode) {}

  QString name() const override {
    switch (m_mode) {
    case ClickMode::Extend:
      return QObject::tr("Extend");
    case ClickMode::Break:
      return QObject::tr("Break");
    case ClickMode::Split:
      return QObject::tr("Split at Point");
    case ClickMode::Trim:
      break;
    }
    return QObject::tr("Trim");
  }
  // Split at Point snaps to an existing point, a middle or a crossing.
  bool snaps() const override { return m_mode == ClickMode::Split; }
  bool bodySnaps() const override { return false; }

  void start() override {
    switch (m_mode) {
    case ClickMode::Extend:
      m_c.hint(QObject::tr("Extend: click near the end of a line or an arc to extend it."));
      return;
    case ClickMode::Break:
      m_c.hint(QObject::tr(
          "Break: click a curve to split it where the curves around the click cross it or points lie on it."));
      return;
    case ClickMode::Split:
      m_c.hint(QObject::tr("Split at Point: click a curve where it is to be split, or where curves meet to "
                           "separate them."));
      return;
    case ClickMode::Trim:
      break;
    }
    m_c.hint(QObject::tr("Trim: click the part of a curve to remove, or drag across the parts to remove."));
  }

  void move(const Snap& snap) override {
    m_at = snap.at;
    m_curve = curveAt(snap);
    if (m_mode == ClickMode::Extend || m_mode == ClickMode::Split) {
      m_c.setHover(m_curve);
    }
    m_split = splitAt(snap, m_curve);
    // Trim's press moved further than a click's tolerance is a sweep
    // (mitcad#2524): from its start, every piece it crosses or passes over.
    if (m_pressed && !m_sweeping &&
        std::hypot(snap.screen.x() - m_pressSnap.screen.x(), snap.screen.y() - m_pressSnap.screen.y()) >
            kClickPixels) {
      m_sweeping = true;
      qDebug().noquote() << QStringLiteral("Trim drag started at %1").arg(text(m_pressSnap.at));
      if (const CurveData* c = m_c.model().curve(m_pressCurve)) {
        addSwept(*c, c->curve.nearest(m_pressSnap.at));
      }
    }
    if (m_sweeping) {
      sweepTo(snap);
    }
  }

  void press(const Snap& snap) override {
    if (m_mode == ClickMode::Trim) {
      // Trim waits for the release (mitcad#2524): a click trims the piece
      // under the press, a drag the pieces it sweeps over.
      clearGesture();
      m_pressed = true;
      m_pressSnap = snap;
      m_pressCurve = curveAt(snap);
      m_sweep.push_back(snap.at);
      return;
    }
    act(snap, curveAt(snap));
  }

  void release(const Snap& snap) override {
    if (m_mode != ClickMode::Trim || !m_pressed) {
      return;
    }
    if (!m_sweeping) {
      const Snap pressed = m_pressSnap;
      const QString curve = m_pressCurve;
      clearGesture();
      act(pressed, curve);
      return;
    }
    sweepTo(snap); // the last stretch
    std::vector<SweptPiece> pieces = std::move(m_swept);
    clearGesture();
    trimSwept(pieces);
  }

  // Esc while Trim's button is held drops the click or the sweep
  // (mitcad#2524): its release then trims nothing; otherwise it ends the
  // tool.
  bool cancel() override {
    if (!m_pressed) {
      return false;
    }
    qDebug().noquote() << (m_sweeping ? QStringLiteral("Trim drag cancelled: %1 pieces not trimmed")
                                            .arg(static_cast<int>(m_swept.size()))
                                      : QStringLiteral("Trim click cancelled"));
    clearGesture();
    return true;
  }

private:
  // A piece Trim's sweep crossed (mitcad#2524): its curve, its range, the
  // middle where it is trimmed, and its points for the preview.
  struct SweptPiece {
    QString curve;
    PieceRange range;
    V2 at;
    std::vector<V2> points;
  };

  void clearGesture() {
    m_pressed = false;
    m_sweeping = false;
    m_pressCurve.clear();
    m_sweep.clear();
    m_swept.clear();
  }

  // The piece of `c` at `at` added to the sweep's, once however often the
  // sweep passes over it.
  void addSwept(const CurveData& c, const V2& at) {
    const PieceRange range = pieceRange(m_c.model(), c, at);
    for (const SweptPiece& piece : m_swept) {
      if (piece.curve == c.id && samePiece(c, piece.range, range)) {
        return;
      }
    }
    SweptPiece piece;
    piece.curve = c.id;
    piece.range = range;
    piece.at = c.curve.at(range.wrapped(c.curve, (range.lo + range.hi) / 2.0));
    piece.points = piecePoints(c, range, 2.0 * m_c.pixel());
    m_swept.push_back(std::move(piece));
    qDebug().noquote()
        << QStringLiteral("Trim drag crosses %1: %2 pieces").arg(c.id).arg(static_cast<int>(m_swept.size()));
  }

  // The sweep continued to `snap`: the curves its new stretch crosses, in
  // their order along it, and the curve the pointer is on there, as a
  // click there picks it.
  void sweepTo(const Snap& snap) {
    const V2 from = m_sweep.empty() ? snap.at : m_sweep.back();
    if (dist(from, snap.at) > 0.0) {
      const Curve2 stretch = Curve2::line(from, snap.at);
      std::vector<std::pair<double, std::pair<QString, V2>>> hits;
      for (const CurveData& c : m_c.model().curves) {
        if (!c.axis.isEmpty()) {
          continue; // an axis's line is not trimmed, as entityAt does not pick it
        }
        for (const V2& hit : intersections(stretch, c.curve)) {
          hits.push_back({dist(from, hit), {c.id, hit}});
        }
      }
      std::stable_sort(hits.begin(), hits.end(),
                       [](const auto& a, const auto& b) { return a.first < b.first; });
      for (const auto& hit : hits) {
        if (const CurveData* c = m_c.model().curve(hit.second.first)) {
          addSwept(*c, hit.second.second);
        }
      }
      m_sweep.push_back(snap.at);
    }
    if (const CurveData* c = m_c.model().curve(m_c.entityAt(snap.screen, PickCurves))) {
      addSwept(*c, c->curve.nearest(snap.at));
    }
  }

  // The curve that now has the swept piece's middle on it: its own curve
  // when that is still there (a trim before may have left it in pieces of
  // its own), else the nearest one.
  QString curveOfPiece(const SketchModel& model, const SweptPiece& piece) const {
    const double tolerance = 2.0 * m_c.pixel();
    const CurveData* own = model.curve(piece.curve);
    if (own != nullptr && own->curve.distanceTo(piece.at) <= tolerance) {
      return own->id;
    }
    QString best;
    double bestDistance = tolerance;
    for (const CurveData& c : model.curves) {
      if (!c.axis.isEmpty()) {
        continue;
      }
      const double d = c.curve.distanceTo(piece.at);
      if (d <= bestDistance) {
        best = c.id;
        bestDistance = d;
      }
    }
    return best;
  }

  // The swept pieces trimmed in the order the sweep crossed them, as one
  // undo step (mitcad#2524). A piece the model refuses is left, and the
  // refusals are shown after the others are trimmed; with none trimmed,
  // nothing changes.
  void trimSwept(const std::vector<SweptPiece>& pieces) {
    if (pieces.empty()) {
      qDebug().noquote() << QStringLiteral("Trim drag crossed nothing");
      return;
    }
    SketchOp op(m_c);
    int trimmed = 0;
    QStringList refused;
    QStringList notes;
    for (const SweptPiece& piece : pieces) {
      const QString curve = curveOfPiece(op.model(), piece);
      if (curve.isEmpty()) {
        qDebug().noquote() << QStringLiteral("Trim drag: the piece of %1 at %2 is no longer there")
                                  .arg(piece.curve, text(piece.at));
        continue;
      }
      QJsonObject cmd = op.command(QStringLiteral("sketch.trim"));
      cmd.insert(QStringLiteral("curve"), curve);
      cmd.insert(QStringLiteral("at"), xy(piece.at));
      QJsonObject result;
      if (!op.run(cmd, &result)) {
        if (!refused.contains(op.error())) {
          refused << op.error();
        }
        continue;
      }
      ++trimmed;
      const QString joined = result.value(QStringLiteral("joined")).toString();
      qDebug().noquote() << QStringLiteral("Trimmed %1 at %2%3")
                                .arg(curve, text(piece.at),
                                     joined.isEmpty() ? QString() : QStringLiteral(" (joined %1)").arg(joined));
      for (const QString& note :
           mitcad::modelMessages(shownTexts(result, QStringLiteral("notes"), QStringLiteral("note_messages")))) {
        if (!notes.contains(note)) {
          notes << note;
        }
      }
    }
    if (trimmed == 0) {
      op.rollback();
      qDebug().noquote() << QStringLiteral("Trim drag trimmed none of %1 pieces").arg(static_cast<int>(pieces.size()));
      if (!refused.isEmpty()) {
        m_c.error(QObject::tr("%1: %2").arg(name(), refused.join(QStringLiteral("; "))));
      }
      return;
    }
    op.commit();
    m_curve.clear();
    qDebug().noquote() << QStringLiteral("Trim drag trimmed %1 of %2 pieces as one step")
                              .arg(trimmed)
                              .arg(static_cast<int>(pieces.size()));
    if (!refused.isEmpty()) {
      m_c.error(QObject::tr("%1: %2 of %3 pieces were not trimmed: %4")
                    .arg(name())
                    .arg(static_cast<int>(pieces.size()) - trimmed)
                    .arg(static_cast<int>(pieces.size()))
                    .arg(refused.join(QStringLiteral("; "))));
    }
    if (!notes.isEmpty()) {
      m_c.notice(QObject::tr("%1: %2").arg(name(), notes.join(QStringLiteral("; "))), NoticeLevel::Information);
    }
  }

  // A click's action on `curve` at `snap`: one trim, extension, break or
  // split, one undo step.
  void act(const Snap& snap, const QString& curve) {
    const CurveData* c = m_c.model().curve(curve);
    if (c == nullptr) {
      return;
    }
    const V2 on = m_mode == ClickMode::Split ? splitAt(snap, curve).first : c->curve.nearest(snap.at);
    const QString atPoint = m_mode == ClickMode::Split ? splitAt(snap, curve).second : QString();
    SketchOp op(m_c);
    const bool splits = m_mode == ClickMode::Break || m_mode == ClickMode::Split;
    QJsonObject cmd = op.command(m_mode == ClickMode::Extend ? QStringLiteral("sketch.extend")
                                 : splits                    ? QStringLiteral("sketch.break")
                                                             : QStringLiteral("sketch.trim"));
    cmd.insert(QStringLiteral("curve"), curve);
    if (atPoint.isEmpty()) {
      cmd.insert(QStringLiteral("at"), xy(on));
    } else {
      cmd.insert(QStringLiteral("at"), atPoint); // an existing point becomes the shared end
    }
    if (splits) {
      cmd.insert(QStringLiteral("mode"),
                 m_mode == ClickMode::Split ? QStringLiteral("point") : QStringLiteral("crossings"));
    }
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      const QString reason = op.error();
      op.rollback();
      m_c.error(QObject::tr("%1: %2").arg(name(), reason));
      return;
    }
    op.commit();
    m_curve.clear();
    m_split.reset();
    m_c.setHover(QString());
    if (const QJsonObject separated = result.value(QStringLiteral("separated")).toObject(); !separated.isEmpty()) {
      // Split at Point at a joint separated it (mitcad#5551): "Split at
      // Point separated joint p3 at (10, 0): c4 at p7", for UI tests.
      QStringList freed;
      for (const QJsonValue& v : separated.value(QStringLiteral("freed")).toArray()) {
        const QJsonObject f = v.toObject();
        freed << QStringLiteral("%1 at %2").arg(f.value(QStringLiteral("curve")).toString(),
                                                 f.value(QStringLiteral("point")).toString());
      }
      for (const QJsonValue& v : separated.value(QStringLiteral("released")).toArray()) {
        freed << QStringLiteral("%1 removed").arg(v.toString());
      }
      qDebug().noquote() << QStringLiteral("Split at Point separated joint %1 at %2: %3")
                                .arg(separated.value(QStringLiteral("point")).toString(), text(on),
                                     freed.join(QStringLiteral(", ")));
    } else if (splits) {
      // The pieces and what holds them, for the log (mitcad#2108).
      QStringList pieces;
      for (const auto& piece : result.value(QStringLiteral("made")).toArray()) {
        pieces << piece.toString();
      }
      qDebug().noquote() << QStringLiteral("%1 %2 at %3 into %4")
                                .arg(m_mode == ClickMode::Split ? QStringLiteral("Split") : QStringLiteral("Broke"),
                                     curve, text(on), pieces.join(QStringLiteral(", ")));
      qDebug().noquote() << QStringLiteral("Pieces of %1 hold: %2").arg(curve, piecesHeld(m_c.model(), pieces));
    } else {
      // An end that reached an existing point joined it (mitcad#259).
      const QString joined = result.value(QStringLiteral("joined")).toString();
      qDebug().noquote() << QStringLiteral("%1 %2 at %3%4")
                                .arg(m_mode == ClickMode::Extend ? QStringLiteral("Extended")
                                                                 : QStringLiteral("Trimmed"),
                                     curve, text(on),
                                     joined.isEmpty() ? QString() : QStringLiteral(" (joined %1)").arg(joined));
    }
    // What the model says besides, in words: an offset's curve freed from
    // its source first (mitcad#1755), what a split dropped (mitcad#2108).
    const QStringList notes =
        mitcad::modelMessages(shownTexts(result, QStringLiteral("notes"), QStringLiteral("note_messages")));
    if (!notes.isEmpty()) {
      m_c.notice(QObject::tr("%1: %2").arg(name(), notes.join(QStringLiteral("; "))), NoticeLevel::Information);
    }
  }

public:
  void paint(ToolPreview& preview) const override {
    if (m_sweeping) {
      // Trim's sweep (mitcad#2524): its path and the pieces it trims.
      preview.add(m_sweep, Style::Guide);
      for (const SweptPiece& piece : m_swept) {
        preview.add(piece.points, Style::Remove);
      }
      return;
    }
    const CurveData* c = m_c.model().curve(m_curve);
    if (c == nullptr || m_mode == ClickMode::Extend) {
      return;
    }
    if (m_mode == ClickMode::Split) {
      if (m_split) {
        preview.points.push_back(m_split->first); // the split mark
      }
      return;
    }
    std::vector<V2> piece = trimPiece(m_c.model(), *c, m_at, 2.0 * m_c.pixel());
    if (m_mode == ClickMode::Break && !piece.empty()) {
      // The split marks where the piece ends at a crossing, not at an end
      // of the curve.
      const bool closed = c->curve.isClosed() || dist(c->curve.startPoint(), c->curve.endPoint()) <= 1e-9;
      for (const V2& end : {piece.front(), piece.back()}) {
        const double tol = 1e-6 * std::max(1.0, norm(end));
        if (closed || (dist(end, c->curve.startPoint()) > tol && dist(end, c->curve.endPoint()) > tol)) {
          preview.points.push_back(end);
        }
      }
    }
    preview.add(std::move(piece), m_mode == ClickMode::Break ? Style::Highlight : Style::Remove);
  }

private:
  // The curve under the cursor; Split at Point's snap onto a middle or a
  // crossing also names it.
  QString curveAt(const Snap& snap) const {
    QString curve = m_c.entityAt(snap.screen, PickCurves);
    if (curve.isEmpty() && m_mode == ClickMode::Split && m_c.model().curve(snap.curve) != nullptr) {
      curve = snap.curve;
    }
    return curve;
  }

  // Where Split at Point splits `curve`: the snapped place when it is on
  // the curve, else the curve point nearest the cursor; and the existing
  // point snapped to, which becomes the shared end.
  std::pair<V2, QString> splitAt(const Snap& snap, const QString& curve) const {
    const CurveData* c = m_c.model().curve(curve);
    if (c == nullptr) {
      return {snap.at, QString()};
    }
    const double tol = 1e-6 * std::max(1.0, norm(snap.at));
    if (snap.onGeometry() && c->curve.distanceTo(snap.at) <= tol) {
      const bool ownEnd = snap.point == c->start || snap.point == c->end;
      const bool point = snap.kind == Snap::Kind::Point && !snap.point.isEmpty() && !ownEnd;
      return {snap.at, point ? snap.point : QString()};
    }
    return {c->curve.nearest(snap.at), QString()};
  }

  ClickMode m_mode;
  QString m_curve;
  V2 m_at;
  std::optional<std::pair<V2, QString>> m_split;
  // Trim's gesture (mitcad#2524): the button held since `m_pressSnap` (on
  // `m_pressCurve`, if any), moved beyond a click into a sweep along
  // `m_sweep` over the pieces `m_swept`.
  bool m_pressed = false;
  bool m_sweeping = false;
  Snap m_pressSnap;
  QString m_pressCurve;
  std::vector<V2> m_sweep;
  std::vector<SweptPiece> m_swept;
};

// ---------------------------------------------------------------------------
// Sketch dimension

// The id (BodyGeometry::itemId) of the body item a selected body edge or
// vertex is, of the visible bodies before the sketch: in the sketch plane,
// and with `outOfPlane` also out of it (mitcad#866). Read now, not off the
// UI thread (mitcad#1656): a tool takes its selection as it starts. Empty
// when it is none of them (a hidden body, a body after the sketch, an edge
// without a name, one out of the plane without `outOfPlane`).
QString bodySelectionPick(SketchController& c, const SelectionItem& item, bool outOfPlane) {
  const auto& bodies = c.bodyGeometry(outOfPlane, true).items();
  const QString ownOccurrence = c.host().sketchOccurrence(c.uid());
  const auto body = std::find_if(bodies.begin(), bodies.end(), [&item, &ownOccurrence](const BodyItem& candidate) {
    // Own-component geometry has no occurrence link in this query;
    // geometry from another component retains the exact source path.
    return candidate.body == item.owner && candidate.source == item.name &&
           candidate.isVertex() == (item.kind == SelectKind::Vertex) &&
           item.occurrence == (candidate.linked ? candidate.occurrence : ownOccurrence);
  });
  return body == bodies.end() ? QString() : BodyGeometry::itemId(static_cast<std::size_t>(body - bodies.begin()));
}

// Replace pressed on a dimension added driven for a conflict (mitcad#2090):
// the one item that blocked it and that driven dimension removed, and the
// dimension added again driving with the value typed (`driving`), as one
// undo step labelled as the dimension. Refused, all is undone and the
// refusal shown.
void replaceByDimension(SketchController& c, const QJsonObject& driving, const QString& driven,
                        const QString& blocker) {
  SketchOp op(c);
  QJsonObject remove = op.command(QStringLiteral("sketch.remove"));
  remove.insert(QStringLiteral("items"), QJsonArray{blocker, driven});
  QJsonObject result;
  if (!op.run(remove) || !op.run(driving, &result)) {
    const QString reason = op.error();
    op.rollback();
    qDebug().noquote() << QStringLiteral("Sketch conflict replace refused: %1").arg(logname::text(reason));
    c.error(QObject::tr("Dimension not added: %1").arg(reason));
    return;
  }
  op.setLabel(c.undoLabel());
  op.commit();
  const QJsonArray made = result.value(QStringLiteral("dimensions")).toArray();
  const QString id = made.isEmpty() ? QString() : made.first().toString();
  qDebug().noquote() << QStringLiteral("Sketch conflict replaced: %1 by %2").arg(blocker, id);
  if (const DimensionData* d = c.model().dimension(id)) {
    qDebug().noquote() << QStringLiteral("Added dimension %1 %2 = %3 (driving, in place of %4)")
                              .arg(id, d->parameter, driving.value(QStringLiteral("value")).toString(), driven);
  }
}

// For UI tests: the point of the sketch that `tool` (its name) takes where it
// lies on a point a derived offset computes (mitcad#6428, mitcad#6435).
void logOwnPoint(const QString& tool, const QString& own, const QString& computed) {
  qDebug().noquote() << QStringLiteral("%1 takes %2, not the offset's %3 at the same place").arg(tool, own, computed);
}

// What a click at `screen` takes where SketchController::entityAt() with
// `filter` found `computed`, a point a derived offset computes: what lies at
// the same place (a line's end held on the end of an ellipse's offset) and
// is a point of `view`, the sketch as the tool picks it; `computed` itself
// where nothing else lies there.
QString ownPickAt(const SketchController& c, const SketchModel& view, const PointData& computed, const QPointF& screen,
                  unsigned filter) {
  const QString own = c.entityAt(screen, filter | PickNoOffsetPoints);
  const std::optional<V2> at = view.pointAt(own); // none for a curve
  if (!at || QLineF(c.toScreen(*at), c.toScreen(computed.at)).length() > kSamePlacePixels) {
    return computed.id;
  }
  return own;
}

// The selected points of the sketch `sketch` that withOwnPoints() takes as
// the sketch's own, logged for UI tests as a click's are (mitcad#6424,
// mitcad#6435).
void logHeldPoints(const QString& tool, const SketchModel& model, const QString& sketch, const Selection& selection) {
  for (const SelectionItem& item : selection) {
    if (item.kind != SelectKind::SketchPoint || item.owner != sketch) {
      continue;
    }
    if (const QString own = ownPointAt(model, item.name); !own.isEmpty()) {
      logOwnPoint(tool, own, item.name);
    }
  }
}

class DimensionTool : public SketchTool {
public:
  explicit DimensionTool(SketchController& c) : SketchTool(c), m_selection(c.host().selection()) {}

  QString name() const override { return QObject::tr("Sketch Dimension"); }
  bool snaps() const override { return false; }
  // A Fit Point Spline's tangent handle (mitcad#3619): its length, or its
  // angle with a line, a sketch axis or another handle; its tip's distance
  // from a point, and as the menu chooses from a line or another handle's
  // tip (mitcad#6707).
  bool picksHandles() const override { return true; }
  // A Control Point Spline's control polygon segment (mitcad#4706): its
  // length, or its angle with a line, a sketch axis or another segment.
  bool picksSegments() const override { return true; }

  void start() override {
    reset();
    if (m_c.cursorInView()) {
      m_cursor = m_c.sketchAt(m_c.cursor()).value_or(V2{});
    }
    // Capture before startTool retires the previous tool and clears its
    // picks. Selection order is the same order as interactive picking.
    // A point an offset computes takes no dimension: the sketch's own point
    // held there (mitcad#6424).
    const Selection chosen = std::exchange(m_selection, {});
    const Selection selected = withOwnPoints(m_c.model(), m_c.uid(), chosen);
    if (selected.isEmpty()) {
      return;
    }
    logHeldPoints(name(), m_c.model(), m_c.uid(), chosen);
    m_c.host().setSelection({});
    bool supported = selected.size() <= 2;
    // A body edge or vertex the sketch cannot project (mitcad#866): why.
    QString refused;
    for (const SelectionItem& item : selected) {
      if (item.owner == m_c.uid() &&
          (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint)) {
        // An axis or the origin selected (mitcad#899) as the entity the
        // sketch has for it, else as its pick, which view() adds and add()
        // makes.
        m_picks << m_c.model().axisEntity(item.name);
      } else if (item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex) {
        // In the sketch plane or out of it (mitcad#866): what it projects
        // to, projected when the dimension is added.
        const QString body = bodySelectionPick(m_c, item, true);
        if (body.isEmpty()) {
          supported = false;
          refused = QObject::tr("Sketch Dimension: %1 cannot be projected onto this sketch: it is not on a visible "
                                "body before the sketch, where the sketch is edited.")
                        .arg(item.kind == SelectKind::Vertex ? QObject::tr("the body vertex")
                                                             : QObject::tr("the body edge"));
        } else {
          m_picks << body;
        }
      } else {
        supported = false;
      }
    }
    if (supported) {
      takeOwnPoints();
    }
    if (!supported || !decide()) {
      reset();
      m_c.hint(refused.isEmpty() ? QObject::tr("Sketch Dimension: these cannot be dimensioned together.") : refused);
      if (!refused.isEmpty()) {
        qDebug().noquote() << logname::text(refused);
      }
      return;
    }
    m_state = State::Place;
    m_c.setPicked(m_picks);
    for (const QString& pick : m_picks) {
      logBodyPick(pick);
    }
    prompt();
  }

  void move(const Snap& snap) override {
    m_cursor = snap.at;
    if (m_state == State::Edit) {
      return;
    }
    QString hover = entityAt(snap.screen);
    if (m_picks.contains(hover) || (m_state == State::Place && !secondPick(hover))) {
      hover.clear();
    }
    m_c.setHover(hover);
    logValuePlace();
  }

  void press(const Snap& snap) override {
    // The next pick: the last dimension's blocking item is no longer
    // painted, and its Replace goes (mitcad#1761, mitcad#2090).
    m_c.setConflict(QStringLiteral("action"), {});
    m_cursor = snap.at;
    const QString entity = entityAt(snap.screen);
    if (canPick(entity) && isPosition(view(), entity)) {
      const PointData* there = m_c.model().point(m_c.entityAt(snap.screen, PickPoints));
      if (there != nullptr && there->derived && there->id != entity) {
        logOwnPoint(name(), entity, there->id);
      }
    }
    takePick(entity);
  }

  // The right-click menu (mitcad#1540): for the circle or arc under the
  // pointer (picked, or one a left click would pick there, which choosing
  // picks) or else the last one picked, Center, Tangent Near or Tangent Far:
  // whether the dimension goes to its centre or to its near or far tangent
  // side (mitcad#2451); and Driving or
  // Driven for the dimension being made; Cancel steps back as Esc does.
  // None before anything is picked unless a circle or arc is under the
  // pointer: the right-click is then the tool's Esc, as in other tools.
  std::vector<ToolMenuEntry> menu(const Snap& snap) override {
    if (m_state == State::Edit) {
      return {};
    }
    m_cursor = snap.at;
    const SketchModel& model = view();
    const auto isRound = [&model](const QString& id) {
      const CurveData* c = model.curve(id);
      return c != nullptr && c->isCircular();
    };
    // At an arc's middle, where a click may take its midpoint
    // (mitcad#4587), the menu is still the arc's.
    const QString picked = entityAt(snap.screen);
    const QString under = model.isMidpoint(picked) ? model.midpointCurve(picked) : picked;
    // Midpoint (mitcad#4587): at a line's or an arc's middle where a click
    // picks the curve, its midpoint instead.
    const QString midpoint = midpointAt(snap.screen);
    const bool offersMidpoint = !midpoint.isEmpty() && picked != midpoint && takesMidpoint(midpoint);
    QString target;
    bool picks = false;
    if (isRound(under) && m_picks.contains(under)) {
      target = under;
    } else if (isRound(under) && canPick(under)) {
      target = under;
      picks = true;
    } else {
      for (auto it = m_picks.crbegin(); it != m_picks.crend(); ++it) {
        if (isRound(*it)) {
          target = *it;
          break;
        }
      }
    }
    if (target.isEmpty() && !offersMidpoint && m_state == State::Pick) {
      return {};
    }
    std::vector<ToolMenuEntry> entries;
    if (offersMidpoint) {
      ToolMenuEntry entry;
      entry.text = QObject::tr("Midpoint");
      entry.run = [this, midpoint] {
        qDebug().noquote() << QStringLiteral("Sketch Dimension: %1 by its midpoint")
                                  .arg(view().midpointCurve(midpoint));
        takePick(midpoint);
        logPreview();
      };
      entries.push_back(entry);
    }
    if (!target.isEmpty()) {
      const Side current = m_tangent.value(target, Side::Center);
      // From a handle's tip a circle or an arc counts by its center alone
      // (mitcad#6707).
      const bool byTip = std::any_of(m_picks.cbegin(), m_picks.cend(),
                                     [&model](const QString& pick) { return model.isHandle(pick); });
      for (const Side side : {Side::Center, Side::Near, Side::Far}) {
        if (byTip && side != Side::Center) {
          continue;
        }
        ToolMenuEntry entry;
        entry.text = side == Side::Near  ? QObject::tr("Tangent Near")
                     : side == Side::Far ? QObject::tr("Tangent Far")
                                         : QObject::tr("Center");
        entry.checked = !picks && side == current;
        entry.separatorBefore = side == Side::Center && offersMidpoint;
        entry.run = [this, target, side, picks] { choose(target, side, picks); };
        entries.push_back(entry);
      }
    }
    // One circle or arc picked by itself: Radius or Diameter for this
    // placement only, driving or driven (mitcad#3213); an arc also its Arc
    // Length or its Arc Angle, the sweep (mitcad#4709).
    if (const auto chosen = measureOfPick()) {
      for (const ArcMeasure kind : {ArcMeasure::Radius, ArcMeasure::Diameter, ArcMeasure::Length, ArcMeasure::Angle}) {
        const bool alongArc = kind == ArcMeasure::Length || kind == ArcMeasure::Angle;
        if (alongArc && !pickIsArc()) {
          continue;
        }
        ToolMenuEntry entry;
        entry.text = kind == ArcMeasure::Diameter ? QObject::tr("Diameter")
                     : kind == ArcMeasure::Length ? QObject::tr("Arc Length")
                     : kind == ArcMeasure::Angle  ? QObject::tr("Arc Angle")
                                                  : QObject::tr("Radius");
        entry.checked = kind == *chosen;
        entry.separatorBefore = kind == ArcMeasure::Radius && !entries.empty();
        entry.run = [this, kind] { setMeasure(kind); };
        entries.push_back(entry);
      }
    }
    // A spline handle with a line or another handle: the angle between them,
    // or the distance of its tip (mitcad#6707), for this placement only.
    if (const auto chosen = tipDistanceOfPicks()) {
      for (const bool distance : {false, true}) {
        ToolMenuEntry entry;
        entry.text = distance ? QObject::tr("Distance") : QObject::tr("Angle");
        entry.checked = distance == *chosen;
        entry.separatorBefore = !distance && !entries.empty();
        entry.run = [this, distance] { setTipDistance(distance); };
        entries.push_back(entry);
      }
    }
    for (const bool driven : {false, true}) {
      ToolMenuEntry entry;
      entry.text = driven ? QObject::tr("Driven") : QObject::tr("Driving");
      entry.checked = driven == m_driven;
      entry.separatorBefore = !driven && !entries.empty();
      entry.run = [this, driven] { setDriven(driven); };
      entries.push_back(entry);
    }
    ToolMenuEntry back;
    back.text = QObject::tr("Cancel");
    back.separatorBefore = true;
    SketchController* controller = &m_c;
    // The controller's Esc, which may end this tool: nothing of the tool is
    // touched after it.
    back.run = [controller] { controller->cancel(); };
    entries.push_back(back);
    qDebug().noquote() << QStringLiteral("Sketch Dimension menu for %1")
                              .arg(target.isEmpty() ? QStringLiteral("the dimension")
                                                    : QStringLiteral("%1 (%2)").arg(
                                                          target, picks ? QStringLiteral("to pick")
                                                                        : QStringLiteral("picked")));
    return entries;
  }

  bool cancel() override {
    if (m_state == State::Pick) {
      return false;
    }
    reset();
    return true;
  }

  void paint(ToolPreview& preview) const override {
    if (m_state == State::Place || m_state == State::Edit) {
      if (auto d = decide()) {
        if (m_state == State::Edit) {
          d->text = m_placed;
        } else {
          // Off a second pick under its box (mitcad#4689), joined to the
          // pointer by a leader.
          const ValuePlace value = valuePlace();
          d->text = value.at;
          if (value.moved) {
            preview.dimensionLeaderTo = m_cursor;
          }
        }
        preview.dimension = *d;
        preview.model = &view();
      }
    }
  }

private:
  enum class State { Pick, Pick2, Place, Edit };
  // Where a dimension meets a circle or arc: its centre, or its tangent
  // side nearest the other pick or farthest from it (mitcad#2451).
  enum class Side { Center, Near, Far };

  // The selection's points that a derived offset computes, which no
  // dimension takes, replaced by the sketch's own points at their places
  // (mitcad#6435), as a click there takes them (pickedAt()).
  void takeOwnPoints() {
    for (QString& pick : m_picks) {
      const PointData* p = m_c.model().point(pick);
      if (p == nullptr || !p->derived) {
        continue;
      }
      if (const QString own = ownPointAt(m_c.model(), pick, m_picks); !own.isEmpty()) {
        logOwnPoint(name(), own, pick);
        pick = own;
      }
    }
  }

  // A pick, by a left click or a choice of the right-click menu.
  void takePick(const QString& entity) {
    switch (m_state) {
    case State::Pick:
      if (entity.isEmpty()) {
        return;
      }
      m_picks = {entity};
      // A line's or an arc's midpoint is a point to measure from
      // (mitcad#4587).
      m_state = isPosition(view(), entity) ? State::Pick2 : State::Place;
      if (m_state == State::Place && !decide()) {
        // A spline: nothing to measure alone.
        m_state = State::Pick2;
      }
      break;
    case State::Pick2:
      if (entity.isEmpty() || m_picks.contains(entity)) {
        return;
      }
      m_picks << entity;
      if (!decide()) {
        m_c.hint(QObject::tr("Sketch Dimension: these cannot be dimensioned together."));
        reset();
        return;
      }
      m_state = State::Place;
      break;
    case State::Place:
      if (secondPick(entity)) {
        m_picks << entity;
        if (const auto both = decide()) {
          // For UI tests (mitcad#4792): the entity under the pointer taken
          // as the second pick, and what the two make.
          qDebug().noquote() << QStringLiteral("Sketch Dimension second pick %1: %2").arg(entity, kindOf(both->json));
        } else {
          m_picks.removeLast();
        }
        break;
      }
      place();
      return;
    case State::Edit:
      return;
    }
    logBodyPick(entity);
    m_c.setPicked(m_picks);
    m_c.setHover(QString());
    prompt();
  }

  // Whether a click on `entity` would pick it now.
  bool canPick(const QString& entity) const {
    if (entity.isEmpty() || m_picks.contains(entity)) {
      return false;
    }
    if (m_state == State::Place) {
      return secondPick(entity);
    }
    return m_state == State::Pick || m_state == State::Pick2;
  }

  // A circle or arc to its centre or its near or far tangent side
  // (mitcad#1540, mitcad#2451), picked now when `picks`.
  void choose(const QString& entity, Side side, bool picks) {
    m_tangent.insert(entity, side);
    qDebug().noquote() << QStringLiteral("Sketch Dimension: %1 by its %2")
                              .arg(entity, side == Side::Near  ? QStringLiteral("tangent side")
                                           : side == Side::Far ? QStringLiteral("far tangent side")
                                                               : QStringLiteral("center"));
    if (picks) {
      takePick(entity);
    }
    logPreview();
  }

  void setDriven(bool driven) {
    m_driven = driven;
    qDebug().noquote() << QStringLiteral("Sketch Dimension: %1")
                              .arg(driven ? QStringLiteral("driven") : QStringLiteral("driving"));
    logPreview();
  }

  // Whether the dimension being placed of a spline handle and a line or
  // another handle is the distance of the handle's tip rather than the
  // angle (mitcad#6707); nothing while the picks make another kind.
  std::optional<bool> tipDistanceOfPicks() const {
    if (m_state != State::Place || m_picks.size() != 2) {
      return std::nullopt;
    }
    const SketchModel& model = view();
    const bool first = model.isHandle(m_picks[0]);
    if (!first && !model.isHandle(m_picks[1])) {
      return std::nullopt;
    }
    const QString& other = first ? m_picks[1] : m_picks[0];
    if (!model.isHandle(other) && !model.lineDirection(other)) {
      return std::nullopt;
    }
    return m_tipDistance;
  }

  void setTipDistance(bool distance) {
    m_tipDistance = distance;
    qDebug().noquote() << QStringLiteral("Sketch Dimension: %1")
                              .arg(distance ? QStringLiteral("handle tip distance") : QStringLiteral("handle angle"));
    logPreview();
  }

  // Whether the dimension being placed of one circle or arc picked by itself
  // is a diameter; nothing while the picks make another kind (mitcad#3213).
  std::optional<bool> sizeOfPick() const {
    if (m_state != State::Place && m_state != State::Edit) {
      return std::nullopt;
    }
    if (m_picks.size() != 1) {
      return std::nullopt;
    }
    const auto d = decide();
    if (!d || (d->type != QStringLiteral("radius") && d->type != QStringLiteral("diameter"))) {
      return std::nullopt;
    }
    return d->type == QStringLiteral("diameter");
  }

  // Radius or Diameter for this placement only (the menu, the value
  // editor's R/Ø switch); the next one starts from the preference again.
  void setDiameter(bool diameter) {
    m_diameter = diameter;
    m_alongArc.reset();
    qDebug().noquote() << QStringLiteral("Sketch Dimension: %1")
                              .arg(diameter ? QStringLiteral("diameter") : QStringLiteral("radius"));
    logPreview();
  }

  // What one circle or arc picked by itself measures, chosen in the menu
  // for this placement only (mitcad#3213, mitcad#4709).
  enum class ArcMeasure { Radius, Diameter, Length, Angle };

  // The measure of the dimension being placed of one circle or arc picked
  // by itself; nothing while the picks make another kind.
  std::optional<ArcMeasure> measureOfPick() const {
    if (m_state != State::Place && m_state != State::Edit) {
      return std::nullopt;
    }
    if (m_picks.size() != 1) {
      return std::nullopt;
    }
    const auto d = decide();
    if (!d) {
      return std::nullopt;
    }
    if (d->type == QStringLiteral("radius")) {
      return ArcMeasure::Radius;
    }
    if (d->type == QStringLiteral("diameter")) {
      return ArcMeasure::Diameter;
    }
    if (d->type == QStringLiteral("arc_length")) {
      return ArcMeasure::Length;
    }
    if (d->type == QStringLiteral("arc_angle")) {
      return ArcMeasure::Angle;
    }
    return std::nullopt;
  }

  // Whether the one pick is an arc (not a full circle): it has a length
  // along its curve and a sweep (mitcad#4709).
  bool pickIsArc() const {
    const CurveData* c = m_picks.size() == 1 ? view().curve(m_picks.first()) : nullptr;
    return c != nullptr && c->isArc();
  }

  // The menu's choice of what one circle or arc measures: its radius or
  // diameter, or an arc's length along the curve or its sweep
  // (mitcad#4709), for this placement only.
  void setMeasure(ArcMeasure kind) {
    if (kind == ArcMeasure::Radius || kind == ArcMeasure::Diameter) {
      setDiameter(kind == ArcMeasure::Diameter);
      return;
    }
    m_alongArc = kind;
    qDebug().noquote() << QStringLiteral("Sketch Dimension: %1")
                              .arg(kind == ArcMeasure::Length ? QStringLiteral("arc length")
                                                              : QStringLiteral("arc angle"));
    logPreview();
  }

  // For UI tests: what the preview shows after a menu choice, a driven
  // one's value in parentheses as the view shows it.
  void logPreview() const {
    if (m_state != State::Place) {
      return;
    }
    const auto d = decide();
    if (!d) {
      return;
    }
    const QString value = d->type == QStringLiteral("angle") || d->type == QStringLiteral("arc_angle") ||
                                  d->type == QStringLiteral("handle_angle") || d->type == QStringLiteral("segment_angle")
                              ? QString::number(d->measured * 180.0 / kPi, 'f', 2)
                              : QString::number(d->measured / m_c.lengthScale(), 'f', 2);
    qDebug().noquote() << QStringLiteral("Sketch Dimension preview: %1 %2")
                              .arg(kindOf(d->json), d->driven ? QStringLiteral("(%1)").arg(value) : value);
  }

  // A dimension's type for the log, with its side: "tangent_circle_distance
  // inside" (mitcad#1540), "tangent_distance far", "tangent_circle_distance
  // near_far" (mitcad#2451).
  static QString kindOf(const QJsonObject& dimension) {
    QString kind = dimension.value(QStringLiteral("type")).toString();
    const QString side = dimension.value(QStringLiteral("side")).toString();
    if (!side.isEmpty() && side != QStringLiteral("outside")) {
      kind += QStringLiteral(" ") + side;
    }
    // A handle's angle to a line's other direction (mitcad#3619).
    if (dimension.value(QStringLiteral("reverse")).toBool()) {
      kind += QStringLiteral(" reverse");
    }
    return kind;
  }

  // The point or curve under the cursor: the sketch's, a body edge or vertex
  // in the sketch plane (mitcad#256) or out of it where the view shows it
  // and in sight (mitcad#866), read again after the document changed, or
  // the sketch's origin or an axis (mitcad#500).
  QString entityAt(const QPointF& screen) {
    // A spline's handle tip first (mitcad#3619): it lies off the curve,
    // where nothing else of the spline is picked. What lies under a tip
    // that no pick takes now (a point it is held on, its handle picked
    // already) where that is one (mitcad#6707).
    if (const QString handle = m_c.handleAt(screen); !handle.isEmpty()) {
      if (canPick(handle)) {
        return handle;
      }
      const QString under = entityUnderHandles(screen);
      return canPick(under) ? under : handle;
    }
    return entityUnderHandles(screen);
  }

  // entityAt() without the spline handles.
  QString entityUnderHandles(const QPointF& screen) {
    m_c.bodyGeometry(true);
    // At the middle of a line or an arc its midpoint (mitcad#4587) where a
    // click takes it (midpointFirst()), a point there winning; else what
    // was picked there before.
    const QString picked = midpointAt(screen);
    if (!picked.isEmpty() && midpointFirst(picked)) {
      return picked;
    }
    // A control polygon segment where it is nearer than the curve under
    // the pointer, or lies on its own spline, which nothing here measures
    // (mitcad#4706); a point stays the pick.
    return m_c.segmentOr(screen, pickedAt(screen, kPicks), false);
  }

  // What entityAt() of the sketch finds, but where that is a point a
  // derived offset computes, which no dimension takes, and a point of the
  // sketch lies at the same place: that point (mitcad#6435), as the
  // constraint tools take it (mitcad#6428). Alone, the offset's point stays
  // the pick, and the model says why it is not dimensioned.
  QString pickedAt(const QPointF& screen, unsigned filter) const {
    const QString picked = m_c.entityAt(screen, filter);
    const PointData* computed = m_c.model().point(picked);
    return computed != nullptr && computed->derived ? ownPickAt(m_c, view(), *computed, screen, filter) : picked;
  }

  // What Sketch Dimension picks besides the midpoints; no computed point
  // where the sketch has its own (mitcad#6424).
  static constexpr unsigned kPicks = PickAll | PickBody | PickAxes | PickOwnPoints;

  // The midpoint of a line or an arc under the pointer (mitcad#4587), as
  // close as the snaps take a midpoint; empty where a point there wins or
  // no curve's middle is near.
  QString midpointAt(const QPointF& screen) const {
    const QString picked = pickedAt(screen, kPicks | PickMidpoints);
    return view().isMidpoint(picked) ? picked : QString();
  }

  // Whether a click at a line's or an arc's middle picks its midpoint
  // `midpoint` rather than the curve (mitcad#4587): on a construction curve
  // (a slot's dashed centre line or centre arc), or after a midpoint was
  // picked first (a slot's length from one rounded end's tip to the
  // other's), where the midpoint makes a dimension with what is picked. A
  // solid curve's middle picks the curve itself (its length, radius or
  // diameter, as before); the right-click menu's Midpoint picks its
  // midpoint there.
  bool midpointFirst(const QString& midpoint) const {
    const SketchModel& model = view();
    const CurveData* c = model.curve(model.midpointCurve(midpoint));
    if (c == nullptr) {
      return false;
    }
    const bool afterMidpoint = !m_picks.isEmpty() && model.isMidpoint(m_picks.first());
    return (c->construction || afterMidpoint) && takesMidpoint(midpoint);
  }

  // Whether a click on the midpoint `midpoint` would pick it now: first, or
  // making a dimension with the first pick (not its own curve's).
  bool takesMidpoint(const QString& midpoint) const {
    if (m_picks.contains(midpoint) || m_picks.contains(view().midpointCurve(midpoint))) {
      return false;
    }
    switch (m_state) {
    case State::Pick:
      return true;
    case State::Pick2:
      return m_picks.size() == 1 && decide({m_picks.first(), midpoint}).has_value();
    case State::Place:
      return secondPick(midpoint);
    case State::Edit:
      return false;
    }
    return false;
  }

  // The sketch with the body edges and vertices as the fixed entities they
  // project to, and the axes and origin as the ones the model makes for
  // them, so that a body or an axis pick makes the dimensions a sketch line,
  // circle, arc or point would.
  const SketchModel& view() const {
    const std::pair<int, int> key{m_c.modelRevision(), m_c.bodyGeometryShown().revision()};
    if (key != m_viewKey) {
      m_view = m_c.model();
      m_c.bodyGeometryShown().addTo(m_view);
      // The sketch's axes and origin as the fixed line and point the model
      // makes for them (mitcad#500).
      m_view.addAxisPicks();
      m_viewKey = key;
    }
    return m_view;
  }

  // For UI tests: a body edge or vertex taken as a pick.
  void logBodyPick(const QString& entity) const {
    const BodyItem* item = m_c.bodyGeometryShown().item(entity);
    if (item != nullptr && m_picks.contains(entity)) {
      qDebug().noquote() << QStringLiteral("Sketch Dimension picked %1 of %2 (%3)%4")
                                .arg(item->describe(), item->body, entity,
                                     item->inPlane ? QString()
                                                   : QStringLiteral(", out of the plane: projected as a %1")
                                                         .arg(item->isPoint() ? QStringLiteral("point") : item->type));
    }
  }

  // Projects the body edges and vertices a dimension names into the sketch
  // (linked), or takes an existing projection of the same source, and names
  // the projected entities instead: a line, circle or arc, its end or centre,
  // a vertex's point (mitcad#256); one out of the plane the same way, an
  // edge seen end on as its point (mitcad#866). False when a projection is
  // refused.
  bool projectPicks(SketchOp& op, QJsonObject& dimension) const {
    // The items as they are now: projecting reads the sketch again.
    std::vector<std::tuple<QString, BodyItem, QString>> refs; // field, item, part
    for (auto it = dimension.constBegin(); it != dimension.constEnd(); ++it) {
      QString part;
      if (const BodyItem* item = m_c.bodyGeometryShown().item(it.value().toString(), &part)) {
        refs.emplace_back(it.key(), *item, part);
      }
    }
    for (const auto& [field, item, part] : refs) {
      const QString entity = op.bodyInput(item, part);
      if (entity.isEmpty()) {
        return false;
      }
      dimension.insert(field, entity);
    }
    return true;
  }

  void reset() {
    m_state = State::Pick;
    m_picks.clear();
    // The menu's choices go with the dimension being made (mitcad#1540), and
    // so does a radius or diameter chosen for it (mitcad#3213).
    m_tangent.clear();
    m_driven = false;
    m_diameter.reset();
    m_alongArc.reset();
    m_tipDistance = false;
    m_circleDefault = circleDimension();
    m_movedFor.clear();
    m_c.setPicked({});
    m_c.setHover(QString());
    prompt();
  }

  void prompt() const {
    QString text;
    switch (m_state) {
    case State::Pick:
      // The right-click menu's Driven named (mitcad#2055): it comes after a
      // pick, before the placing click.
      text = QObject::tr("Sketch Dimension: pick a line, circle, arc or point, of the sketch or a body edge or "
                         "vertex (projected onto the sketch plane), a sketch axis or the origin, a Fit Point "
                         "Spline's handle or a control polygon segment, then right-click for Driven.");
      break;
    case State::Pick2:
      text = QObject::tr("Sketch Dimension: pick another point or curve. Right-click: Driven.");
      break;
    case State::Place:
      // A spline handle with a line or another handle (mitcad#6707).
      text = tipDistanceOfPicks()
                 ? QObject::tr("Sketch Dimension: click where the value goes. Right-click: Angle, Distance of the "
                               "handle's tip or Driven.")
                 : QObject::tr("Sketch Dimension: click where the value goes (or pick a second entity). Right-click: "
                               "Driven.");
      break;
    case State::Edit:
      text = QObject::tr("Sketch Dimension: type the value or an expression and press Enter.");
      break;
    }
    // Hints are not logged by the status bar; the prompt is, for UI tests,
    // without the tool's name it starts with ("Sketch Dimension: ").
    qDebug().noquote() << QStringLiteral("Sketch Dimension prompt: %1").arg(text.section(QStringLiteral(": "), 1));
    m_c.hint(text);
  }

  // A second entity that makes another kind of dimension with the first.
  bool secondPick(const QString& entity) const {
    if (entity.isEmpty() || m_picks.size() != 1 || m_picks.contains(entity)) {
      return false;
    }
    const SketchModel& model = view();
    const CurveData* first = model.curve(m_picks.first());
    const CurveData* second = model.curve(entity);
    const bool kind = first == nullptr ||
                      (first->isLine() && (second == nullptr || second->isLine() || second->isCircular())) ||
                      (first->isCircular() && (second == nullptr || second->isCircular() || second->isLine()));
    // Only one that makes a dimension with it (mitcad#445).
    return kind && decide({m_picks.first(), entity}).has_value();
  }

  // Where the value of the dimension being placed goes (mitcad#4689,
  // GitHub mitcad/Mitcad#1552): on the pointer, or, while a second pick a
  // click could make lies under its box there, the box moved off it and
  // off the pointer, outward along the dimension's offset (valueClearOfPicks,
  // as the drawing tools' fields keep off their preview, mitcad#4283).
  // `candidate`: the one under the pointer, else one under the box;
  // `offset`: how far the box moved, in view pixels.
  struct ValuePlace {
    V2 at;
    bool moved = false;
    QString candidate;
    double offset = 0.0;
  };

  ValuePlace valuePlace() const {
    ValuePlace result{m_cursor, false, QString(), 0.0};
    if (m_state != State::Place || m_picks.size() != 1 || !m_c.cursorInView()) {
      return result;
    }
    auto d = decide();
    if (!d) {
      return result;
    }
    d->text = m_cursor;
    const SketchModel& model = view();
    const Projection projection{[this](const V2& p) { return m_c.toScreen(p); }, m_c.pixel(), m_c.faceBend()};
    const DimensionShape shape = dimensionShape(*d, model, projection, m_c.overlay().dimensionText(*d));
    const std::optional<V2> offsetDirection = offsetOf(*d, model);
    if (!shape.valid || !offsetDirection) {
      return result;
    }
    const QPointF pointer = shape.textAt;
    const QRectF box = SketchOverlay::dimensionTextRect(QFontMetricsF(m_c.overlay().font()), pointer, shape.text);
    // Far enough for the view's whole pixels to give its direction.
    QPointF outward = m_c.toScreen(m_cursor + *offsetDirection * (100.0 * m_c.pixel())) - pointer;
    const double length = std::hypot(outward.x(), outward.y());
    if (length < 1e-9) {
      return result;
    }
    outward /= length;
    const double limit = kFieldInkMoveLimit * box.height();
    // What the box can come to lie over on its way out: the candidates
    // within it.
    const double room = kFieldInkPadding + 1.0;
    const QRectF reach = box.united(box.translated(outward * limit)).adjusted(-room, -room, room, room);
    const std::optional<V2> reachMiddle = m_c.sketchAtF(reach.center());
    if (!reachMiddle) {
      return result;
    }
    const double reachRadius = std::hypot(reach.width(), reach.height()) / 2.0 * m_c.pixel();
    const QString& hover = m_c.hover();
    PreviewInk candidates;
    QString under;
    const auto take = [&](const QString& id, const PreviewInk& ink) {
      if (!crossesInk(reach, ink) || !secondPick(id)) {
        return;
      }
      candidates.segments.insert(candidates.segments.end(), ink.segments.begin(), ink.segments.end());
      candidates.points.insert(candidates.points.end(), ink.points.begin(), ink.points.end());
      if (under.isEmpty() && crossesInk(box.adjusted(-kFieldInkPadding, -kFieldInkPadding, kFieldInkPadding,
                                                     kFieldInkPadding),
                                         ink)) {
        under = id;
      }
    };
    // A point as the small square it is drawn as.
    const auto square = [this](const V2& at) {
      const QPointF s = m_c.toScreen(at);
      return QRectF(s.x() - 4.0, s.y() - 4.0, 8.0, 8.0);
    };
    // The second pick under the pointer first (move() sets it as the
    // hover), whatever it is: an axis or the origin as the place it is
    // picked at.
    if (!hover.isEmpty()) {
      PreviewInk ink;
      if (const CurveData* c = model.curve(hover); c != nullptr && c->axis.isEmpty() && !model.isAxisOrOrigin(hover)) {
        const QPolygonF drawn = m_c.screenPath(c->curve.sample(3.0 * m_c.pixel()), c->curve.isClosed());
        for (int i = 1; i < drawn.size(); ++i) {
          ink.segments.emplace_back(drawn.at(i - 1), drawn.at(i));
        }
      } else if (const auto h = model.handle(hover)) {
        ink.segments.emplace_back(m_c.toScreen(h->at), m_c.toScreen(h->tip));
        ink.points.push_back(square(h->tip));
      } else if (const auto s = model.segment(hover)) {
        ink.segments.emplace_back(m_c.toScreen(s->from), m_c.toScreen(s->to));
      } else if (const auto at = model.pointAt(hover); at && !model.isAxisOrOrigin(hover)) {
        ink.points.push_back(square(*at));
      } else {
        ink.points.push_back(square(m_cursor));
      }
      take(hover, ink);
    }
    // The sketch's points and curves, the body edges and vertices the view
    // adds (mitcad#256, mitcad#866); the axes and the origin run across the
    // view, and count only under the pointer (below). Gone through at each
    // move of the pointer and each frame, so the cheap tests come first
    // (mitcad#7744): a threaded body alone adds thousands of points and
    // curves, and the origin and the axes are looked for among all of them.
    for (const PointData& p : model.points) {
      if (p.id != hover && p.axis.isEmpty() && dist(p.at, *reachMiddle) <= reachRadius && !model.isAxisOrOrigin(p.id)) {
        PreviewInk ink;
        ink.points.push_back(square(p.at));
        take(p.id, ink);
      }
    }
    for (const CurveData& c : model.curves) {
      // Only a line, a circle or an arc makes a dimension with another pick
      // (decide()). A spline or an ellipse is not measured (mitcad#7744):
      // its nearest point takes hundreds of evaluations, which over a
      // threaded body held the window for a second at each move and frame.
      if (!c.isLine() && !c.isCircular()) {
        continue;
      }
      if (c.id == hover || !c.axis.isEmpty() || c.curve.distanceTo(*reachMiddle) > reachRadius ||
          model.isAxisOrOrigin(c.id)) {
        continue;
      }
      PreviewInk ink;
      const QPolygonF drawn = m_c.screenPath(c.curve.sample(3.0 * m_c.pixel()), c.curve.isClosed());
      for (int i = 1; i < drawn.size(); ++i) {
        ink.segments.emplace_back(drawn.at(i - 1), drawn.at(i));
      }
      take(c.id, ink);
    }
    // A Control Point Spline's control polygon segments (mitcad#4706), of
    // the splines whose segments a click picks (SketchController::segmentAt).
    for (const CurveData& c : model.curves) {
      for (const SketchModel::SegmentPick& s : model.editableSegments(c)) {
        const QString id = SketchModel::segmentId(s.curve, s.a, s.b);
        if (id != hover && Curve2::line(s.from, s.to).distanceTo(*reachMiddle) <= reachRadius) {
          PreviewInk ink;
          ink.segments.emplace_back(m_c.toScreen(s.from), m_c.toScreen(s.to));
          take(id, ink);
        }
      }
    }
    // A Fit Point Spline's tangent handles (mitcad#3619): the line to the
    // tip, and the tip a click picks.
    for (const SketchController::HandleTip& tip : m_c.toolHandleTips()) {
      const QString id = SketchModel::handleId(tip.curve, tip.point, tip.after);
      if (id != hover) {
        PreviewInk ink;
        ink.segments.emplace_back(m_c.toScreen(tip.at), m_c.toScreen(tip.tip));
        ink.points.push_back(square(tip.tip));
        take(id, ink);
      }
    }
    const std::optional<QRectF> moved = valueClearOfPicks(box, pointer, outward, candidates, kFieldInkPadding, limit);
    if (!moved || under.isEmpty()) {
      return result;
    }
    const std::optional<V2> movedAt = m_c.sketchAtF(moved->center());
    if (!movedAt) {
      return result;
    }
    result.at = *movedAt;
    result.moved = true;
    result.candidate = under;
    result.offset = QLineF(box.center(), moved->center()).length();
    return result;
  }

  // The direction, in the sketch, in which the value of a dimension of one
  // pick moves away from what it measures: square to a line or a handle
  // on the pointer's side, up or down for a horizontal distance, left or
  // right for a vertical one, out from a circle's, an arc's or an
  // ellipse's centre through the pointer. None for any other.
  std::optional<V2> offsetOf(const DimensionData& d, const SketchModel& model) const {
    const V2 c = m_cursor;
    const auto side = [&c](const V2& from, const V2& along) {
      const V2 n = perp(unit(along));
      return dot(c - from, n) < 0.0 ? -n : n;
    };
    const auto field = [&d](const char* key) { return d.json.value(QLatin1String(key)).toString(); };
    if (d.type == QStringLiteral("length")) {
      const CurveData* line = model.curve(field("line"));
      if (line != nullptr && line->isLine() && dist(line->curve.a, line->curve.b) > 1e-9) {
        return side(line->curve.a, line->curve.b - line->curve.a);
      }
    } else if (d.type == QStringLiteral("horizontal_distance") || d.type == QStringLiteral("vertical_distance")) {
      const auto a = model.pointAt(field("a"));
      const auto b = model.pointAt(field("b"));
      if (a && b) {
        const V2 middle = (*a + *b) / 2.0;
        if (d.type == QStringLiteral("horizontal_distance")) {
          return V2{0.0, c.y < middle.y ? -1.0 : 1.0};
        }
        return V2{c.x < middle.x ? -1.0 : 1.0, 0.0};
      }
    } else if (d.type == QStringLiteral("handle_length")) {
      const auto h = model.handle(field("handle"));
      if (h && dist(h->at, h->tip) > 1e-9) {
        return side(h->at, h->tip - h->at);
      }
    } else if (d.type == QStringLiteral("segment_length")) {
      // A control polygon segment (mitcad#4706), as a line.
      const auto s = model.segment(field("segment"));
      if (s && dist(s->from, s->to) > 1e-9) {
        return side(s->from, s->to - s->from);
      }
    } else {
      // A circle's or an arc's radius or diameter, an arc's length or sweep
      // (mitcad#4709), an ellipse's axis.
      const CurveData* curve = model.curve(field("curve"));
      if (curve == nullptr) {
        curve = model.curve(field("arc"));
      }
      if (curve == nullptr) {
        curve = model.curve(field("ellipse"));
      }
      if (curve != nullptr && dist(c, curve->curve.center) > 1e-9) {
        return unit(c - curve->curve.center);
      }
    }
    return std::nullopt;
  }

  // For UI tests: the value moved off the pointer for a second pick under
  // its box (mitcad#4689), and back on it, each once.
  void logValuePlace() {
    const ValuePlace value = valuePlace();
    const QString movedFor = value.moved ? value.candidate : QString();
    if (movedFor == m_movedFor) {
      return;
    }
    if (!movedFor.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Sketch Dimension preview moved off the pointer: %1 (%2 px)")
                                .arg(movedFor)
                                .arg(qRound(value.offset));
    } else {
      qDebug().noquote() << QStringLiteral("Sketch Dimension preview back on the pointer");
    }
    m_movedFor = movedFor;
  }

  // The dimension the picks and the cursor make (without its value); while
  // the value is typed, the place it was put at.
  std::optional<DimensionData> decide() const { return decide(m_picks); }

  std::optional<DimensionData> decide(const QStringList& picks) const {
    const SketchModel& model = view();
    // While the value is typed, the pointer's place when it was placed:
    // the value itself may lie off it (mitcad#4689).
    const V2 cursor = m_state == State::Edit ? m_decidedAt : m_cursor;
    DimensionData d;
    const auto set = [&d](const QString& type, std::initializer_list<std::pair<const char*, QString>> fields) {
      d.type = type;
      d.json = QJsonObject{{QStringLiteral("type"), type}};
      for (const auto& [key, value] : fields) {
        d.json.insert(QLatin1String(key), value);
        d.refs << value;
      }
    };
    // Distances between two points: aligned, or along an axis when the
    // value is placed above, below or beside them.
    const auto pointDistance = [&](const QString& a, const QString& b) {
      const V2 pa = *model.pointAt(a);
      const V2 pb = *model.pointAt(b);
      const V2 c = cursor;
      const bool insideX = c.x > std::min(pa.x, pb.x) && c.x < std::max(pa.x, pb.x);
      const bool insideY = c.y > std::min(pa.y, pb.y) && c.y < std::max(pa.y, pb.y);
      const bool alongX = std::abs(pa.y - pb.y) < 1e-9;
      const bool alongY = std::abs(pa.x - pb.x) < 1e-9;
      if (insideX && !insideY && !alongX && !alongY) {
        set(QStringLiteral("horizontal_distance"), {{"a", a}, {"b", b}});
      } else if (insideY && !insideX && !alongX && !alongY) {
        set(QStringLiteral("vertical_distance"), {{"a", a}, {"b", b}});
      } else {
        set(QStringLiteral("distance"), {{"a", a}, {"b", b}});
      }
    };
    // A Fit Point Spline's tangent handle (mitcad#3619): its length alone;
    // with a line or a sketch axis, the angle on the line's side the value
    // is placed on; with another spline's or fit point's handle, the angle
    // between them. The tip as a point (mitcad#6707): its distance from a
    // point, a midpoint or a circle's or an arc's center, and, as the menu
    // chooses, from the line or the other handle's tip.
    const bool handles =
        std::any_of(picks.begin(), picks.end(), [&model](const QString& pick) { return model.isHandle(pick); });
    if (handles && picks.size() == 1) {
      set(QStringLiteral("handle_length"), {{"handle", picks.first()}});
    } else if (handles && picks.size() == 2) {
      const bool first = model.isHandle(picks[0]);
      const QString handle = first ? picks[0] : picks[1];
      const QString to = first ? picks[1] : picks[0];
      const auto h = model.handle(handle);
      if (const auto other = model.handle(to)) {
        // The two sides of a fit point share its tangent.
        if (other->curve == h->curve && other->point == h->point) {
          return std::nullopt;
        }
        if (m_tipDistance) {
          pointDistance(picks[0], picks[1]);
        } else {
          set(QStringLiteral("handle_angle"), {{"handle", handle}, {"to", to}});
        }
      } else if (const auto direction = model.lineDirection(to)) {
        if (m_tipDistance) {
          set(QStringLiteral("point_line_distance"), {{"point", handle}, {"line", to}});
        } else {
          set(QStringLiteral("handle_angle"), {{"handle", handle}, {"to", to}});
          d.json.insert(QStringLiteral("reverse"), dot(cursor - h->at, *direction) < 0.0);
        }
      } else {
        // A circle or an arc by its center, not by a tangent side.
        const CurveData* circle = model.curve(to);
        if (circle != nullptr && (!circle->isCircular() || m_tangent.value(to, Side::Center) != Side::Center)) {
          return std::nullopt;
        }
        const QString point = circle != nullptr ? circle->center : to;
        if (!model.pointAt(point)) {
          return std::nullopt;
        }
        pointDistance(first ? handle : point, first ? point : handle);
      }
    } else if (handles) {
      return std::nullopt;
    } else if (std::any_of(picks.begin(), picks.end(),
                           [&model](const QString& pick) { return model.isSegment(pick); })) {
      // A Control Point Spline's control polygon segment (mitcad#4706): its
      // length alone; with a line or a sketch axis, the angle on the line's
      // side the value is placed on; with another segment, the angle
      // between their directions.
      if (picks.size() == 1) {
        set(QStringLiteral("segment_length"), {{"segment", picks.first()}});
      } else if (picks.size() == 2) {
        const bool first = model.isSegment(picks[0]);
        const QString segment = first ? picks[0] : picks[1];
        const QString to = first ? picks[1] : picks[0];
        const auto s = model.segment(segment);
        std::optional<V2> direction;
        if (const auto other = model.segment(to)) {
          direction = other->to - other->from;
        } else {
          direction = model.lineDirection(to);
        }
        if (!direction || to == segment) {
          return std::nullopt;
        }
        set(QStringLiteral("segment_angle"), {{"segment", segment}, {"to", to}});
        d.json.insert(QStringLiteral("reverse"), dot(cursor - (s->from + s->to) / 2.0, *direction) < 0.0);
      } else {
        return std::nullopt;
      }
    } else if (picks.size() == 1) {
      const CurveData* c = model.curve(picks.first());
      if (c == nullptr) {
        return std::nullopt;
      }
      if (!c->axis.isEmpty()) {
        return std::nullopt; // an axis alone has nothing to measure (mitcad#500)
      }
      if (c->isLine()) {
        const V2 a = c->curve.a;
        const V2 b = c->curve.b;
        const V2 cur = cursor;
        const bool insideX = cur.x > std::min(a.x, b.x) && cur.x < std::max(a.x, b.x);
        const bool insideY = cur.y > std::min(a.y, b.y) && cur.y < std::max(a.y, b.y);
        const bool slanted = std::abs(a.x - b.x) > 1e-9 && std::abs(a.y - b.y) > 1e-9;
        if (slanted && insideX && !insideY) {
          set(QStringLiteral("horizontal_distance"), {{"a", c->start}, {"b", c->end}});
        } else if (slanted && insideY && !insideX) {
          set(QStringLiteral("vertical_distance"), {{"a", c->start}, {"b", c->end}});
        } else {
          set(QStringLiteral("length"), {{"line", c->id}});
        }
      } else if (c->isArc() && m_alongArc) {
        // An arc's length along its curve or its sweep, as the menu chose
        // (mitcad#4709): the whole stored sweep, also at 180 degrees and
        // more.
        set(*m_alongArc == ArcMeasure::Length ? QStringLiteral("arc_length") : QStringLiteral("arc_angle"),
            {{"arc", c->id}});
      } else if (c->isCircle() || c->isArc()) {
        // As Preferences › Sketch says (Auto: a circle's diameter, a slot's
        // end arc's diameter, the slot's width (mitcad#5479), any other
        // arc's radius), unless the menu or the value editor's R/Ø switch
        // chose for this placement (mitcad#3213).
        const bool slotEnd = !m_diameter && m_circleDefault == CircleDimension::Auto && c->isArc() &&
                             isSlotEnd(*c, model.curves, model.constraints);
        const bool diameter = m_diameter.value_or(circleDimensionIsDiameter(m_circleDefault, c->isArc(), slotEnd));
        set(diameter ? QStringLiteral("diameter") : QStringLiteral("radius"), {{"curve", c->id}});
      } else if (c->isEllipse()) {
        const V2 major = polar(c->curve.rotation);
        const bool minor = std::abs(dot(unit(cursor - c->curve.center), major)) < std::sqrt(0.5);
        set(minor ? QStringLiteral("minor_radius") : QStringLiteral("major_radius"), {{"ellipse", c->id}});
      } else {
        return std::nullopt;
      }
    } else if (picks.size() == 2) {
      // The origin and the axes are fixed: nothing between them to dimension
      // (mitcad#500).
      if (model.isAxisOrOrigin(picks[0]) && model.isAxisOrOrigin(picks[1])) {
        return std::nullopt;
      }
      QString a = picks[0];
      QString b = picks[1];
      const CurveData* ca = model.curve(a);
      const CurveData* cb = model.curve(b);
      // Two concentric circles or arcs make the gap between them
      // (mitcad#445); other circles count by their centres.
      const bool concentric = ca != nullptr && cb != nullptr && ca->isCircular() && cb->isCircular() &&
                              dist(ca->curve.center, cb->curve.center) < 1e-9;
      // A circle or arc the right-click menu set to its near or far tangent
      // side (mitcad#1540, mitcad#2451) is measured from there.
      const Side sideA = concentric || ca == nullptr || !ca->isCircular() ? Side::Center
                                                                          : m_tangent.value(a, Side::Center);
      const Side sideB = concentric || cb == nullptr || !cb->isCircular() ? Side::Center
                                                                          : m_tangent.value(b, Side::Center);
      const bool tangentA = sideA != Side::Center;
      const bool tangentB = sideB != Side::Center;
      const auto markFar = [&d] { d.json.insert(QStringLiteral("side"), QStringLiteral("far")); };
      if (!concentric && !tangentA && ca != nullptr && ca->isCircular()) {
        a = ca->center;
        ca = nullptr;
      }
      if (!concentric && !tangentB && cb != nullptr && cb->isCircular()) {
        b = cb->center;
        cb = nullptr;
      }
      if (tangentA && tangentB) {
        if (sideA == Side::Far && sideB == Side::Far) {
          // Between the far sides, the outer tangents (mitcad#2451).
          set(QStringLiteral("tangent_circle_distance"), {{"a", a}, {"b", b}});
          markFar();
        } else if (sideA != sideB) {
          // From the near side of one to the far side of the other: the
          // near one first (mitcad#2451).
          const bool farA = sideA == Side::Far;
          set(QStringLiteral("tangent_circle_distance"), {{"a", farA ? b : a}, {"b", farA ? a : b}});
          d.json.insert(QStringLiteral("side"), QStringLiteral("near_far"));
        } else {
          // The gap between the nearest sides: inside when one circle holds
          // the other's centre.
          set(QStringLiteral("tangent_circle_distance"), {{"a", a}, {"b", b}});
          if (dist(ca->curve.center, cb->curve.center) < std::max(ca->curve.radius, cb->curve.radius)) {
            d.json.insert(QStringLiteral("side"), QStringLiteral("inside"));
          }
        }
      } else if (tangentA || tangentB) {
        const CurveData* circle = tangentA ? ca : cb;
        const QString other = tangentA ? b : a;
        const CurveData* otherCurve = tangentA ? cb : ca;
        const bool farSide = (tangentA ? sideA : sideB) == Side::Far;
        if (otherCurve != nullptr) {
          if (!otherCurve->isLine()) {
            return std::nullopt;
          }
          set(QStringLiteral("tangent_distance"), {{"circle", circle->id}, {"line", otherCurve->id}});
          const V2 along = unit(otherCurve->curve.b - otherCurve->curve.a);
          const double toCentre = std::abs(cross(along, circle->curve.center - otherCurve->curve.a));
          if (farSide) {
            markFar();
          } else if (toCentre < circle->curve.radius) {
            // A line that cuts the circle (an arc's whole circle): the
            // depth the circle reaches across it (mitcad#3901), as a chord's
            // arc is dimensioned from its chord.
            d.json.insert(QStringLiteral("side"), QStringLiteral("inside"));
          }
        } else {
          // A point, or another circle's centre; not a midpoint, which
          // the model takes only in the distances between points and from
          // a line (mitcad#4587).
          const auto at = model.pointAt(other);
          if (!at || other == circle->center || model.isMidpoint(other)) {
            return std::nullopt;
          }
          set(QStringLiteral("tangent_point_distance"), {{"circle", circle->id}, {"point", other}});
          if (farSide) {
            markFar();
          } else if (dist(*at, circle->curve.center) < circle->curve.radius) {
            d.json.insert(QStringLiteral("side"), QStringLiteral("inside"));
          }
        }
      } else if (concentric) {
        if (std::abs(ca->curve.radius - cb->curve.radius) < 1e-9) {
          return std::nullopt;
        }
        set(QStringLiteral("concentric_distance"), {{"a", a}, {"b", b}});
      } else if (ca == nullptr && cb == nullptr) {
        if (!model.pointAt(a) || !model.pointAt(b) || a == b) {
          return std::nullopt;
        }
        pointDistance(a, b);
      } else if (ca != nullptr && cb != nullptr) {
        if (!ca->isLine() || !cb->isLine()) {
          return std::nullopt;
        }
        const V2 da = unit(ca->curve.b - ca->curve.a);
        const V2 db = unit(cb->curve.b - cb->curve.a);
        if (std::abs(cross(da, db)) < 1e-9) {
          if ((ca->centerline || cb->centerline) && ca->axis.isEmpty() && cb->axis.isEmpty()) {
            const CurveData* axis = ca->centerline ? ca : cb;
            const CurveData* other = ca->centerline ? cb : ca;
            set(QStringLiteral("linear_diameter"), {{"axis", axis->id}, {"entity", other->id}});
          } else {
            set(QStringLiteral("line_distance"), {{"a", ca->id}, {"b", cb->id}});
          }
        } else {
          // The sector of the four the lines' extensions make that the
          // cursor is in, by the rays that bound it (mitcad#296): cursor -
          // corner = s da + t db, a ray reversed where its factor is
          // negative.
          set(QStringLiteral("angle"), {{"a", ca->id}, {"b", cb->id}});
          const double c = cross(da, db);
          const V2 corner = ca->curve.a + da * (cross(cb->curve.a - ca->curve.a, db) / c);
          const V2 v = cursor - corner;
          d.json.insert(QStringLiteral("reverse_a"), cross(v, db) / c < 0.0);
          d.json.insert(QStringLiteral("reverse_b"), cross(da, v) / c < 0.0);
        }
      } else {
        const CurveData* line = ca != nullptr ? ca : cb;
        const QString point = ca != nullptr ? b : a;
        if (!line->isLine() || !model.pointAt(point)) {
          return std::nullopt;
        }
        // A line's own midpoint lies on it: nothing to measure; a midpoint
        // is measured from a centre line as from any line (mitcad#4587).
        if (model.midpointCurve(point) == line->id) {
          return std::nullopt;
        }
        if (line->centerline && !model.isMidpoint(point)) {
          set(QStringLiteral("linear_diameter"), {{"axis", line->id}, {"entity", point}});
        } else {
          set(QStringLiteral("point_line_distance"), {{"point", point}, {"line", line->id}});
        }
      }
    } else {
      return std::nullopt;
    }
    if (const auto value = measure(d, model)) {
      d.measured = *value;
    } else {
      return std::nullopt;
    }
    // Driven as chosen in the menu (mitcad#1540): the preview shows the
    // value in parentheses.
    d.driven = m_driven;
    return d;
  }

  void place() {
    const auto d = decide();
    if (!d) {
      reset();
      return;
    }
    // Where the preview showed the value, for the log of where it lands
    // (mitcad#4792).
    m_shownValue = m_c.overlay().previewValuePainted();
    // Where its box was drawn (mitcad#4689): off the pointer while a second
    // pick lay under it; the pointer still decided the dimension.
    const ValuePlace drawnAt = valuePlace();
    m_movedFor.clear();
    if (drawnAt.moved) {
      qDebug().noquote() << QStringLiteral("Sketch Dimension value placed off the pointer, where its box was drawn "
                                           "(%1 px from the pointer)")
                                .arg(qRound(drawnAt.offset));
    }
    if (m_driven) {
      // A driven one has no value to type: added where it is placed.
      add(d->json, drawnAt.at, QString());
      return;
    }
    m_state = State::Edit;
    m_placed = drawnAt.at;
    m_decidedAt = m_cursor;
    m_c.setHover(QString());
    prompt();
    const bool angle = d->type == QStringLiteral("angle") || d->type == QStringLiteral("arc_angle") ||
                       d->type == QStringLiteral("handle_angle") || d->type == QStringLiteral("segment_angle");
    // As the readouts show it (mitcad#3401); taken unchanged, the value
    // measured with every digit.
    const QString value = angle ? angleNumberText(d->measured, m_c.angleStyle()) : m_c.formatLength(d->measured);
    const QString exact =
        angle ? exactText(d->measured * 180.0 / kPi) : exactText(d->measured / m_c.lengthScale());
    const QJsonObject definition = d->json;
    const V2 at = m_placed;
    m_c.openValueEditor(m_c.toScreen(at), value, angle ? FieldSpec::Kind::Angle : FieldSpec::Kind::Length,
                        [this, definition, at](const QString& expression) {
                          // As the R/Ø switch left it (mitcad#3213).
                          QJsonObject made = definition;
                          if (const auto size = sizeOfPick()) {
                            made.insert(QStringLiteral("type"),
                                        *size ? QStringLiteral("diameter") : QStringLiteral("radius"));
                          }
                          add(made, at, expression);
                        });
    m_c.setEditorExact(value, exact);
    // A circle's or arc's dimension: the R/Ø switch, Ctrl+D, changes what
    // it measures; the value shown follows while it is not edited, and
    // stands for the switched measure with every digit.
    if (const auto size = sizeOfPick()) {
      m_c.addEditorSizeSwitch(*size, [this](bool diameter) {
        setDiameter(diameter);
        const auto now = decide();
        if (!now) {
          return QString();
        }
        const QString shown = m_c.formatLength(now->measured);
        m_c.setEditorExact(shown, exactText(now->measured / m_c.lengthScale()));
        return shown;
      });
    }
  }

  // For UI tests (mitcad#4792): where the added dimension `id` (of `kind`)
  // shows its value, in window pixels (a click there reaches it), and
  // whether that is where the preview showed it before the placing click.
  void logPlacedValue(const QString& id, const QString& kind) {
    const QRectF box = m_c.overlay().dimensionTextRect(id);
    if (box.isEmpty()) {
      return;
    }
    const QPoint window = m_c.viewer().viewWidget().mapTo(m_c.viewer().viewWidget().window(), QPoint(0, 0));
    const QPointF placed = box.center();
    const auto windowText = [&window](const QPointF& at) {
      return QStringLiteral("%1,%2").arg(qRound(at.x() + window.x())).arg(qRound(at.y() + window.y()));
    };
    if (m_shownValue && std::hypot(m_shownValue->x() - placed.x(), m_shownValue->y() - placed.y()) <= 1.5) {
      qDebug().noquote() << QStringLiteral("Sketch Dimension placed %1 (%2): its value where the preview showed it, at %3")
                                .arg(id, kind, windowText(placed));
    } else {
      qDebug().noquote() << QStringLiteral("Sketch Dimension placed %1 (%2): the preview showed its value %3, placed at %4")
                                .arg(id, kind,
                                     m_shownValue ? QStringLiteral("at %1").arg(windowText(*m_shownValue))
                                                  : QStringLiteral("nowhere"),
                                     windowText(placed));
    }
  }

  void add(const QJsonObject& definition, const V2& at, const QString& expression) {
    SketchOp op(m_c);
    // Body picks are projected now, in the same undo step (mitcad#256).
    QJsonObject dimension = definition;
    // So are the axes and the origin a pick stands for (mitcad#500).
    for (const QString& key : dimension.keys()) {
      const QString pick = dimension.value(key).toString();
      if (!isAxisPick(pick)) {
        continue;
      }
      const QString made = op.axisInput(pick);
      if (made.isEmpty()) {
        const QString reason = op.error();
        op.rollback();
        m_c.error(QObject::tr("Dimension not added: %1").arg(reason));
        reset();
        return;
      }
      dimension.insert(key, made);
    }
    if (!projectPicks(op, dimension)) {
      const QString reason =
          op.error().isEmpty() ? QObject::tr("the body geometry could not be projected") : op.error();
      op.rollback();
      m_c.error(QObject::tr("Dimension not added: %1").arg(reason));
      reset();
      return;
    }
    // Driven chosen in the menu (mitcad#1540): it only measures.
    const bool chosenDriven = m_driven;
    QJsonObject cmd = op.command(QStringLiteral("sketch.add_dimension"));
    cmd.insert(QStringLiteral("dimension"), dimension);
    if (chosenDriven) {
      cmd.insert(QStringLiteral("driven"), true);
    } else {
      cmd.insert(QStringLiteral("value"), expression);
    }
    cmd.insert(QStringLiteral("text"), xy(at));
    QJsonObject result;
    bool driven = chosenDriven;
    // A negative number typed for a horizontal or vertical distance puts
    // the point on the other side of the first: the model keeps the size
    // and turns the dimension's direction (mitcad#5804).
    bool ok = op.run(cmd, &result);
    const QString type = definition.value(QStringLiteral("type")).toString();
    // What blocked the value (mitcad#2090): the one item a Replace swaps
    // out, or Shift+Enter swapped out at once, and its kind (mitcad#3303).
    QString blocker;
    BlockerKind blocking = BlockerKind::Unknown;
    bool replacedAtOnce = false;
    // The command that adds the dimension with its value, for Replace.
    const QJsonObject driving = cmd;
    if (!ok) {
      // Implied by the others, or in conflict with them (mitcad#1566).
      if (chosenDriven || !(op.conflicted() || op.error().contains(QStringLiteral("over-constrain")))) {
        const QString reason = op.error();
        op.rollback();
        m_c.error(QObject::tr("Dimension not added: %1").arg(reason));
        reset();
        return;
      }
      const ConflictText refused = op.conflict();
      if (shiftReplaces(refused, RefusedBy::DimensionValue, false, m_c.editorAcceptedWithShift())) {
        // Shift+Enter: the one dimension or constraint that blocks it goes
        // in the same undo step, and the dimension is added driving.
        blocker = replaceable(refused);
        blocking = blockerKind(m_c.model(), blocker);
        QJsonObject remove = op.command(QStringLiteral("sketch.remove"));
        remove.insert(QStringLiteral("items"), QJsonArray{blocker});
        if (!op.run(remove) || !op.run(cmd, &result)) {
          const QString reason = op.error();
          op.rollback();
          qDebug().noquote() << QStringLiteral("Sketch conflict replace refused: %1").arg(logname::text(reason));
          m_c.error(QObject::tr("Dimension not added: %1").arg(reason));
          reset();
          return;
        }
        op.setLabel(m_c.undoLabel());
        replacedAtOnce = true;
      } else {
        if (offersReplace(refused, RefusedBy::DimensionValue, false)) {
          // Its blocking item stays painted, and Replace offers to swap it
          // out (mitcad#2090).
          blocker = replaceable(refused);
          blocking = blockerKind(m_c.model(), blocker);
        } else {
          // A driven dimension instead of over-constraining: nothing
          // refused to paint then.
          m_c.setConflict(QStringLiteral("action"), {});
        }
        cmd.remove(QStringLiteral("value"));
        cmd.insert(QStringLiteral("driven"), true);
        driven = true;
        if (!op.run(cmd, &result)) {
          const QString reason = op.error();
          op.rollback();
          m_c.error(QObject::tr("Dimension not added: %1").arg(reason));
          reset();
          return;
        }
      }
    }
    op.commit();
    const QString id = result.value(QStringLiteral("dimensions")).toArray().first().toString();
    const DimensionData* d = m_c.model().dimension(id);
    // "horizontal_distance reversed" for one that measures toward the
    // left or down (mitcad#5804), "tangent_circle_distance inside" for a
    // gap inside a circle (mitcad#1540).
    QString kind = kindOf(dimension);
    if (d != nullptr && d->isAxisDistance() && d->json.value(QStringLiteral("reversed")).toBool()) {
      kind = type + QStringLiteral(" reversed");
    }
    if (chosenDriven) {
      // As asked in the menu: what it measures, as the view shows it; an
      // angle and an arc's sweep (mitcad#4709) in degrees.
      const bool angular = type == QStringLiteral("angle") || type == QStringLiteral("arc_angle") ||
                           type == QStringLiteral("handle_angle");
      const double shown = d == nullptr ? 0.0 : angular ? d->measured * 180.0 / kPi : d->measured / m_c.lengthScale();
      qDebug().noquote() << QStringLiteral("Added driven dimension %1 %2 = %3")
                                .arg(id, kind, d != nullptr ? QString::number(shown, 'f', 2) : QString());
    } else if (driven && !blocker.isEmpty()) {
      // Not what was asked, and one item blocks it (mitcad#2090): the
      // warning says its kind (one whole message for each, mitcad#3303),
      // it stays painted, and Replace swaps it out and makes this one
      // driving with the value typed.
      const QString message = drivenNotice(blocking);
      qDebug().noquote() << QStringLiteral("Added driven dimension %1 %2").arg(id, kind);
      m_c.setConflict(QStringLiteral("action"), {blocker});
      QPointer<SketchController> self(&m_c);
      m_c.offerReplace(message, NoticeLevel::Warning, blocker, [self, driving, id, blocker] {
        if (self) {
          replaceByDimension(*self, driving, id, blocker);
        }
      });
    } else if (driven) {
      // Not what was asked: a warning (mitcad#1051), kept in front of the
      // next prompt, which reset() shows below.
      m_c.notice(QObject::tr("The dimension would over-constrain the sketch: added as a driven dimension."),
                 NoticeLevel::Warning);
      qDebug().noquote() << QStringLiteral("Added driven dimension %1 %2").arg(id, kind);
    } else {
      if (replacedAtOnce) {
        // Shift+Enter (mitcad#2090): what happened, in words.
        qDebug().noquote() << QStringLiteral("Sketch conflict replaced (Shift): %1 by %2").arg(blocker, id);
        m_c.notice(replacedNotice(blocking), NoticeLevel::Information);
      }
      qDebug().noquote() << QStringLiteral("Added dimension %1 %2 %3 = %4")
                                .arg(id, kind, d != nullptr ? d->parameter : QString(), expression);
    }
    // What a horizontal or vertical distance shows: its size (mitcad#5804).
    if (d != nullptr && d->isAxisDistance()) {
      qDebug().noquote() << QStringLiteral("Dimension %1 shows %2").arg(id, m_c.overlay().dimensionText(*d));
    }
    logPlacedValue(id, kind);
    // For UI tests: the sector an angle measures, as drawn (mitcad#296).
    if (d != nullptr && d->type == QStringLiteral("angle")) {
      if (const auto rays = angleRays(*d, m_c.model())) {
        const auto degrees = [](const V2& v) {
          return QString::number(std::fmod(angleOf(v) * 180.0 / kPi + 360.0, 360.0), 'f', 1);
        };
        // Rounded first, so that no "-0.00".
        const auto twoPlaces = [](double x) { return QString::number(std::round(x * 100.0) / 100.0 + 0.0, 'f', 2); };
        qDebug().noquote() << QStringLiteral("Angle dimension %1: %2 deg, the arc from %3 to %4 deg about %5,%6")
                                  .arg(id, QString::number(d->measured * 180.0 / kPi, 'f', 2), degrees(rays->da),
                                       degrees(rays->db), twoPlaces(rays->corner.x), twoPlaces(rays->corner.y));
      }
    }
    reset();
  }

  State m_state = State::Pick;
  Selection m_selection;
  QStringList m_picks;
  // The circles and arcs picked by their near or far tangent side, not
  // their centre (mitcad#1540, mitcad#2451), and whether the dimension is to
  // be driven.
  QHash<QString, Side> m_tangent;
  bool m_driven = false;
  // A circle's or arc's radius (false) or diameter (true) chosen for this
  // placement, in the menu or the value editor (mitcad#3213); none: as
  // Preferences › Sketch says.
  std::optional<bool> m_diameter;
  // An arc's length or sweep chosen in the menu for this placement
  // (mitcad#4709), in place of its radius or diameter; none: radial.
  std::optional<ArcMeasure> m_alongArc;
  // The distance of a spline handle's tip from a line or another handle's
  // tip chosen in the menu for this placement (mitcad#6707), in place of the
  // angle.
  bool m_tipDistance = false;
  // The preference, read as each placement starts.
  CircleDimension m_circleDefault = CircleDimension::Auto;
  V2 m_cursor;
  V2 m_placed;
  // The pointer's place when the value was placed, which decides the
  // dimension while its value is typed; m_placed may lie off it
  // (mitcad#4689).
  V2 m_decidedAt;
  // The second pick the preview's value was last logged moved off for;
  // empty while it is on the pointer.
  QString m_movedFor;
  // Where the preview showed the value at the placing click (view pixels),
  // for the log of where it landed (mitcad#4792).
  std::optional<QPointF> m_shownValue;
  // view(): the sketch with the body geometry, and when it was made.
  mutable SketchModel m_view;
  mutable std::pair<int, int> m_viewKey{-1, -1};
};

// ---------------------------------------------------------------------------
// Constraints

int needed(const QString& type, const QStringList& picks, const SketchModel& model) {
  if (type == QStringLiteral("fix")) {
    return 1;
  }
  if (type == QStringLiteral("horizontal_vertical")) {
    // A line, a spline's tangent handle (mitcad#3619) or a control polygon
    // segment (mitcad#4706) alone.
    return !picks.isEmpty() && (isLine(model, picks.first()) || model.isHandle(picks.first()) ||
                                model.isSegment(picks.first()))
               ? 1
               : 2;
  }
  if (type == QStringLiteral("symmetric")) {
    return 3;
  }
  if (type == QStringLiteral("midpoint") && picks.size() >= 2 && isPoint(model, picks[0]) &&
      isPoint(model, picks[1])) {
    // Two points, then a third held at their middle (mitcad#5711, GitHub
    // mitcad/Mitcad#1775).
    return 3;
  }
  return 2;
}

// The ends of an open curve (none for a closed one), each once.
QStringList curveEnds(const CurveData& c) {
  QStringList ends;
  for (const QString& p : {c.start, c.end}) {
    if (!p.isEmpty() && !ends.contains(p)) {
      ends << p;
    }
  }
  return ends;
}

// An open spline whose two ends are one point (mitcad#783): Tangent or
// Curvature takes it twice, to make it smooth there.
bool endsMeet(const SketchModel& model, const QString& id) {
  const CurveData* c = model.curve(id);
  return c != nullptr && c->isSpline() && !c->closed && !c->start.isEmpty() && c->start == c->end;
}

// The one of `ends` (points) nearest to the positions `to` (the least sum of
// distances).
QString nearestEnd(const SketchModel& model, const QStringList& ends, const std::vector<V2>& to) {
  QString best;
  double bestDistance = std::numeric_limits<double>::infinity();
  for (const QString& p : ends) {
    const auto at = model.pointAt(p);
    if (!at) {
      continue;
    }
    double d = 0.0;
    for (const V2& q : to) {
      d += dist(*at, q);
    }
    if (d < bestDistance) {
      bestDistance = d;
      best = p;
    }
  }
  return best;
}

// Declared here for endsInsideSpline, defined with Tangent's end point picks.
bool heldOn(const SketchModel& model, const QString& point, const QString& entity);

// The ends of a line or arc that a Coincident holds on the spline `spline`,
// or that are fit points of it, and the spline's ends a Coincident holds on
// `other` (mitcad#8057): where a tangent of the two holds. None unless one
// is inside the spline: its own ends are chosen by the click as before.
QStringList endsInsideSpline(const SketchModel& model, const CurveData& spline, const CurveData& other) {
  QStringList ends;
  for (const QString& p : curveEnds(other)) {
    if (heldOn(model, p, spline.id) ||
        (spline.type == QStringLiteral("fitted_spline") && spline.points.contains(p))) {
      ends << p;
    }
  }
  if (!ends.isEmpty()) {
    for (const QString& p : curveEnds(spline)) {
      if (heldOn(model, p, other.id)) {
        ends << p;
      }
    }
  }
  return ends;
}

// Where a tangent or curvature constraint applies (mitcad#783): the end the
// two curves share nearest the clicks on them, else the end of a line or arc
// held inside the spline nearest them (mitcad#8057), else a spline's end
// nearest its click; empty when neither says (older designs' meaning: where
// the curves meet). Without clicks only a spline joined to itself has one.
QString tangentPoint(const SketchModel& model, const QStringList& picks, const std::vector<V2>& clicks) {
  const CurveData* a = model.curve(picks[0]);
  const CurveData* b = model.curve(picks[1]);
  if (a == nullptr || b == nullptr) {
    return {};
  }
  if (picks[0] == picks[1]) {
    return endsMeet(model, picks[0]) ? a->start : QString();
  }
  if (clicks.size() < 2) {
    return {};
  }
  const auto nearest = [&model](const QStringList& ends, const std::vector<V2>& to) {
    return nearestEnd(model, ends, to);
  };
  QStringList shared;
  for (const QString& p : curveEnds(*a)) {
    if (curveEnds(*b).contains(p)) {
      shared << p;
    }
  }
  if (!shared.isEmpty()) {
    return nearest(shared, clicks);
  }
  // An end the other curve has inside the spline already (mitcad#8057).
  if (a->isSpline() != b->isSpline()) {
    const QStringList inside = a->isSpline() ? endsInsideSpline(model, *a, *b) : endsInsideSpline(model, *b, *a);
    if (!inside.isEmpty()) {
      return nearest(inside, clicks);
    }
  }
  if ((a->isSpline() || a->isConic()) && !curveEnds(*a).isEmpty()) {
    return nearest(curveEnds(*a), {clicks[0]});
  }
  if ((b->isSpline() || b->isConic()) && !curveEnds(*b).isEmpty()) {
    return nearest(curveEnds(*b), {clicks[1]});
  }
  return {};
}

// The curves that end at the point `id` (mitcad#5277): one for a free end,
// two or more for a joined corner, none for a standalone point or any other
// pick. The sketch's origin and body vertices end none of the sketch's own.
QStringList curvesEndingAt(const SketchModel& model, const QString& id) {
  QStringList ids;
  if (model.point(id) == nullptr || model.isAxisOrOrigin(id) || BodyGeometry::isBodyId(id)) {
    return ids;
  }
  for (const CurveData& c : model.curves) {
    if (curveEnds(c).contains(id)) {
      ids << c.id;
    }
  }
  return ids;
}

// Tangent's pick of a curve's end point (mitcad#5277, GitHub
// mitcad/Mitcad#1714): the one curve that ends at `id`; empty for another
// constraint, for a point that ends no curve or several, and for a curve.
QString endPointCurve(const QString& type, const SketchModel& model, const QString& id) {
  if (type != QStringLiteral("tangent")) {
    return {};
  }
  const QStringList curves = curvesEndingAt(model, id);
  return curves.size() == 1 ? curves.first() : QString();
}

// Tangent on a curve's end point and a curve, in either order
// (mitcad#5277): the index of the end point among the two picks, else -1
// (two curves, Tangent as before).
int endPointPick(const QString& type, const QStringList& picks, const SketchModel& model) {
  if (type != QStringLiteral("tangent") || picks.size() != 2) {
    return -1;
  }
  for (int i = 0; i < 2; ++i) {
    if (!endPointCurve(type, model, picks[i]).isEmpty() && model.curve(picks[1 - i]) != nullptr) {
      return i;
    }
  }
  return -1;
}

// Whether a Coincident holds the point `point` on `entity` already
// (mitcad#5277): Tangent from an end point then adds only the tangent.
bool heldOn(const SketchModel& model, const QString& point, const QString& entity) {
  return std::any_of(model.constraints.begin(), model.constraints.end(), [&](const ConstraintData& k) {
    return k.type == QStringLiteral("coincident") && k.json.value(QStringLiteral("point")).toString() == point &&
           k.json.value(QStringLiteral("entity")).toString() == entity;
  });
}

// The constraints that take the tangent handles of Fit Point Splines
// (mitcad#3619): Horizontal/Vertical on one, Parallel and Perpendicular with
// a line, a sketch axis or another handle, Equal with a line or another
// handle, and (mitcad#6707, GitHub mitcad/Mitcad#1931) Collinear with a line
// or an axis, Tangent to a circle or an arc, and Coincident by the tip.
bool takesHandles(const QString& type) {
  return type == QStringLiteral("horizontal_vertical") || type == QStringLiteral("parallel") ||
         type == QStringLiteral("perpendicular") || type == QStringLiteral("equal") ||
         type == QStringLiteral("coincident") || type == QStringLiteral("collinear") ||
         type == QStringLiteral("tangent");
}

// Whether the constraint takes a handle as the next pick after `picks` by
// its tip, a point (mitcad#6707): Coincident always, Horizontal/Vertical to
// align it with the point or midpoint picked first. The others, and
// Horizontal/Vertical on a handle picked first, take it as a line.
bool takesTip(const QString& type, const QStringList& picks) {
  return type == QStringLiteral("coincident") || (type == QStringLiteral("horizontal_vertical") && !picks.isEmpty());
}

// Why `entity` cannot be the next pick where a handle is picked or to be
// picked (mitcad#3619); empty when it can.
QString handleRefusal(const QString& type, const QStringList& picks, const QString& entity,
                      const SketchModel& model) {
  const auto handle = model.handle(entity);
  if (!takesHandles(type)) {
    return QObject::tr("it does not take a spline handle");
  }
  std::optional<SketchModel::HandlePick> first;
  if (!picks.isEmpty()) {
    first = model.handle(picks.first());
  }
  // The two sides of a fit point share one tangent.
  if (handle && first && handle->curve == first->curve && handle->point == first->point) {
    return QObject::tr("the two handles of a fit point share one tangent: pick another fit point's handle");
  }
  if (picks.isEmpty()) {
    return {};
  }
  if (type == QStringLiteral("horizontal_vertical")) {
    // The tip level or plumb with the point picked first (mitcad#6707).
    return isPosition(model, picks.first()) ? QString() : QObject::tr("pick a second point");
  }
  // What goes with the one handle picked or to be picked.
  const QString& other = handle ? picks.first() : entity;
  if (type == QStringLiteral("coincident")) {
    // The tip on a point, a midpoint, a curve or another handle's tip.
    if (handle && first) {
      return {};
    }
    const SketchModel::HandlePick& tip = handle ? *handle : *first;
    if (other == tip.point) {
      return QObject::tr("a handle's tip cannot be at the handle's own fit point: pick another point");
    }
    return other == tip.curve ? QObject::tr("a handle's tip cannot be held on its own spline: pick another curve")
                              : QString();
  }
  if (type == QStringLiteral("tangent")) {
    const CurveData* c = handle && first ? nullptr : model.curve(other);
    return c != nullptr && c->isCircular() ? QString()
                                           : QObject::tr("pick a circle or an arc to go with the spline handle");
  }
  if (type == QStringLiteral("equal")) {
    if (handle && first) {
      return {};
    }
    if (model.isAxisOrOrigin(other)) {
      return QObject::tr("it does not take the sketch's axes");
    }
    if (const CurveData* c = model.curve(other); handle && c != nullptr && c->isCircular()) {
      return QObject::tr("pick a second circle or arc");
    }
    return isLine(model, other) ? QString() : QObject::tr("pick a line or a second spline handle");
  }
  // Parallel, Perpendicular or Collinear: a handle with a line, an axis or
  // a handle.
  if (handle) {
    return first || model.lineDirection(picks.first()) ? QString() : QObject::tr("pick a line");
  }
  return model.lineDirection(entity) ? QString() : QObject::tr("pick a line or a spline handle");
}

// The constraints that take the control polygon segments of Control Point
// Splines: Horizontal/Vertical, Parallel, Perpendicular and Equal
// (mitcad#4706), and Coincident, Midpoint and Collinear (mitcad#6573, GitHub
// mitcad/Mitcad#1920).
bool takesSegments(const QString& type) {
  return type != QStringLiteral("tangent") && (takesHandles(type) || type == QStringLiteral("midpoint"));
}

// Why `entity` cannot be the next pick where a control polygon segment is
// picked or to be picked (mitcad#4706); empty when it can:
// Horizontal/Vertical on one, Parallel, Perpendicular and Collinear with a
// line, a sketch axis or another segment, Equal with a line or another
// segment, Coincident with a point or a midpoint and Midpoint with a point,
// in either order (mitcad#6573).
QString segmentRefusal(const QString& type, const QStringList& picks, const QString& entity,
                       const SketchModel& model) {
  if (!takesSegments(type)) {
    return QObject::tr("it does not take a control polygon segment");
  }
  if (type == QStringLiteral("horizontal_vertical")) {
    return picks.isEmpty() ? QString() : QObject::tr("pick a second point");
  }
  if (picks.isEmpty()) {
    return {};
  }
  const bool segment = model.isSegment(entity);
  const bool first = model.isSegment(picks.first());
  if (type == QStringLiteral("coincident") || type == QStringLiteral("midpoint")) {
    if (picks.size() > 1) {
      // Midpoint's two points wait for a third.
      return QObject::tr("pick a third point to hold at the middle of the two");
    }
    const QString& other = segment ? picks.first() : entity;
    const bool fits = type == QStringLiteral("coincident") ? isPosition(model, other) : isPoint(model, other);
    if ((segment && first) || !fits) {
      return QObject::tr("pick a point to go with the control polygon segment");
    }
    const auto s = model.segment(segment ? entity : picks.first());
    return s && (s->a == other || s->b == other) ? QObject::tr("the point is an end of that segment: pick another point")
                                                 : QString();
  }
  if (type == QStringLiteral("equal") && model.isAxisOrOrigin(entity)) {
    return QObject::tr("it does not take the sketch's axes");
  }
  if (segment) {
    return first || model.lineDirection(picks.first()) ? QString() : QObject::tr("pick a line");
  }
  return model.lineDirection(entity) ? QString() : QObject::tr("pick a line or a control polygon segment");
}

// Everything the constraint `type` takes, for a selection it does not take
// as a whole (mitcad#6369): more than it takes, or lines with points for
// Horizontal/Vertical.
QString takesWhole(const QString& type) {
  if (type == QStringLiteral("midpoint")) {
    return QObject::tr("it takes a point and one line or arc, two lines or arcs, or three points");
  }
  if (type == QStringLiteral("symmetric")) {
    return QObject::tr("it takes two entities and one line or center point");
  }
  if (type == QStringLiteral("horizontal_vertical")) {
    return QObject::tr("it takes lines and spline handles, or points, but not both together");
  }
  if (type == QStringLiteral("smooth")) {
    return QObject::tr("it takes two curves");
  }
  if (type == QStringLiteral("fix")) {
    return QObject::tr("it takes points and curves of the sketch");
  }
  return QObject::tr("it takes only two entities at a time");
}

// Why `entity` cannot be the next pick; empty when it can (mitcad#865: a
// refused pick says why on the status line).
QString refusal(const QString& type, const QStringList& picks, const QString& entity, const SketchModel& model) {
  if (entity.isEmpty()) {
    return QObject::tr("there is no sketch geometry there");
  }
  const bool twice = (type == QStringLiteral("tangent") || type == QStringLiteral("smooth")) &&
                     picks.size() == 1 && endsMeet(model, entity);
  if (picks.contains(entity) && !twice) {
    return QObject::tr("it is picked already");
  }
  // The picks complete the constraint: nothing goes with them (mitcad#6369,
  // GitHub mitcad/Mitcad#1896). Fix/Unfix takes any number.
  if (type != QStringLiteral("fix") && !picks.isEmpty() &&
      static_cast<int>(picks.size()) >= needed(type, picks, model)) {
    return takesWhole(type);
  }
  // A spline's tangent handle, or a pick with one (mitcad#3619).
  if (model.isHandle(entity) ||
      std::any_of(picks.begin(), picks.end(), [&model](const QString& p) { return model.isHandle(p); })) {
    return handleRefusal(type, picks, entity, model);
  }
  // A control polygon segment, or a pick with one (mitcad#4706).
  if (model.isSegment(entity) ||
      std::any_of(picks.begin(), picks.end(), [&model](const QString& p) { return model.isSegment(p); })) {
    return segmentRefusal(type, picks, entity, model);
  }
  const bool point = isPoint(model, entity);
  const CurveData* curve = model.curve(entity);
  const int index = static_cast<int>(picks.size());
  const auto pickedPoints = [&] {
    return std::count_if(picks.begin(), picks.end(), [&](const QString& p) { return isPoint(model, p); });
  };
  // The midpoint of a line or an arc (mitcad#3356): a point where the
  // constraint takes one, but not with its own curve, on which it lies.
  const QString midpointOf = model.midpointCurve(entity);
  if (!midpointOf.isEmpty()) {
    if (!takesMidpoints(type)) {
      return QObject::tr("it does not take a midpoint: pick a point or a curve");
    }
    if (picks.contains(midpointOf)) {
      return QObject::tr("the midpoint of a curve picked already is on it");
    }
  }
  if (curve != nullptr && picks.contains(SketchModel::midpointId(entity))) {
    return QObject::tr("the midpoint picked already is on this curve");
  }
  const bool position = point || !midpointOf.isEmpty();
  const auto pickedPositions = [&] {
    return std::count_if(picks.begin(), picks.end(), [&](const QString& p) { return isPosition(model, p); });
  };
  // The sketch's origin and axes (mitcad#500): fixed, so at most one in a
  // constraint. An axis is a line to put a point on, to be parallel,
  // perpendicular, collinear or tangent to, or to mirror about; the origin a
  // point like any other.
  if (type != QStringLiteral("fix") && model.isAxisOrOrigin(entity)) {
    if (std::any_of(picks.begin(), picks.end(), [&](const QString& p) { return model.isAxisOrOrigin(p); })) {
      return QObject::tr("a constraint takes only one of the sketch's origin and axes");
    }
    if (!model.axisOf(entity).isEmpty() && type == QStringLiteral("symmetric") && index < 2) {
      return QObject::tr("the line to mirror about is picked last: first pick the two points or curves "
                         "to mirror");
    }
    if (!model.axisOf(entity).isEmpty() && type != QStringLiteral("coincident") &&
        type != QStringLiteral("parallel") && type != QStringLiteral("perpendicular") &&
        type != QStringLiteral("collinear") && type != QStringLiteral("tangent") &&
        type != QStringLiteral("symmetric")) {
      return QObject::tr("it does not take the sketch's axes");
    }
  }
  if (type == QStringLiteral("fix")) {
    return {};
  }
  // Body edges and vertices in the sketch plane (mitcad#1782) stay where
  // the body has them once projected, as the origin and axes stay: a
  // constraint of only those has nothing of the sketch to move.
  const auto stays = [&model](const QString& id) { return BodyGeometry::isBodyId(id) || model.isAxisOrOrigin(id); };
  if (stays(entity) && std::all_of(picks.begin(), picks.end(), stays) &&
      index + 1 >= needed(type, QStringList(picks) << entity, model)) {
    return QObject::tr("pick a point or curve of the sketch too: body edges and vertices stay where the body has "
                       "them");
  }
  if (type == QStringLiteral("coincident")) {
    // A point and a point or curve, in either order; a point may be a
    // midpoint (mitcad#3356).
    return (index == 0 || position || pickedPositions() > 0) ? QString()
                                                              : QObject::tr("pick a point to go with the curve");
  }
  if (type == QStringLiteral("horizontal_vertical")) {
    if (index == 0) {
      return (position || (curve != nullptr && curve->isLine())) ? QString() : QObject::tr("pick a line or a point");
    }
    return position ? QString() : QObject::tr("pick a second point");
  }
  if (type == QStringLiteral("parallel") || type == QStringLiteral("collinear")) {
    return curve != nullptr && curve->isLine() ? QString() : QObject::tr("pick a line");
  }
  if (type == QStringLiteral("perpendicular")) {
    // Two lines, a line and a circle or arc, or two circles or arcs
    // (mitcad#2114); a line and a spline, at right angles where they meet
    // (mitcad#3902).
    if (curve == nullptr || !(curve->isLine() || curve->isCircular() || curve->isSpline())) {
      return QObject::tr("pick a line, a circle, an arc or a spline");
    }
    const CurveData* first = index == 0 ? nullptr : model.curve(picks.first());
    if (first != nullptr && (first->isSpline() || curve->isSpline()) && !first->isLine() && !curve->isLine()) {
      return QObject::tr("a spline is perpendicular only to a line: pick a line");
    }
    return {};
  }
  if (type == QStringLiteral("tangent") || type == QStringLiteral("smooth")) {
    // Tangent takes a curve's end point and a curve too, in either order
    // (mitcad#5277, GitHub mitcad/Mitcad#1714): the end is held on the
    // curve and its own curve made tangent there. Curvature as before.
    const QString firstEndOf = index == 1 ? endPointCurve(type, model, picks.first()) : QString();
    if (curve != nullptr) {
      return firstEndOf == entity ? QObject::tr("the point picked is an end of this curve: pick another curve")
                                  : QString();
    }
    // An end point goes with a curve, not with another point.
    const bool takesEnd = type == QStringLiteral("tangent") && midpointOf.isEmpty() &&
                          (index == 0 || model.curve(picks.first()) != nullptr);
    const QStringList ends = takesEnd ? curvesEndingAt(model, entity) : QStringList();
    // A joined corner does not say which of its curves is meant.
    if (ends.size() > 1) {
      return QObject::tr("pick the curve near that end");
    }
    if (ends.size() == 1) {
      return index == 1 && picks.first() == ends.first()
                 ? QObject::tr("the point is an end of the curve picked: pick an end of another curve")
                 : QString();
    }
    return QObject::tr("pick a curve");
  }
  if (type == QStringLiteral("equal")) {
    if (curve == nullptr || !(curve->isLine() || curve->isCircular())) {
      return QObject::tr("pick a line, a circle or an arc");
    }
    const CurveData* first = index == 0 ? nullptr : model.curve(picks.first());
    if (first == nullptr || first->isLine() == curve->isLine()) {
      return {};
    }
    return first->isLine() ? QObject::tr("pick a second line") : QObject::tr("pick a second circle or arc");
  }
  if (type == QStringLiteral("concentric")) {
    return curve != nullptr && (curve->isCircular() || curve->isEllipse()) ? QString()
                                                                           : QObject::tr("pick a circle or an arc");
  }
  if (type == QStringLiteral("midpoint")) {
    const bool lineOrArc = curve != nullptr && (curve->isLine() || curve->isArc());
    if (index == 0) {
      return (point || lineOrArc) ? QString() : QObject::tr("pick a point, a line or an arc");
    }
    // Three points (mitcad#5711, GitHub mitcad/Mitcad#1775): after a point
    // a second point too, then a third, held at the middle of the two.
    if (index == 2 && pickedPoints() == 2) {
      return point ? QString() : QObject::tr("pick a third point to hold at the middle of the two");
    }
    if (index == 1 && pickedPoints() == 1) {
      return (point || lineOrArc) ? QString() : QObject::tr("pick a line, an arc or a second point");
    }
    if (pickedPoints() > 0) {
      return lineOrArc ? QString() : QObject::tr("pick a line or an arc");
    }
    // A line or arc first: a point at its middle, or a second line or arc
    // whose midpoint joins its midpoint (mitcad#4629, GitHub
    // mitcad/Mitcad#1605).
    return (point || lineOrArc) ? QString() : QObject::tr("pick a point, a line or an arc");
  }
  if (type == QStringLiteral("symmetric")) {
    // A line to mirror about, or a point (the origin, a standalone point, a
    // curve's end or midpoint) as the center the two turn half a turn about
    // (mitcad#3394).
    if (index == 2) {
      return (curve != nullptr && curve->isLine()) || position
                 ? QString()
                 : QObject::tr("pick a line to mirror about or a point as the center");
    }
    if (index == 1) {
      const CurveData* first = model.curve(picks.first());
      if (first == nullptr) {
        return position ? QString() : QObject::tr("pick a second point");
      }
      return curve != nullptr && curve->type == first->type ? QString()
                                                             : QObject::tr("pick a curve of the first one's kind");
    }
    return {};
  }
  return QObject::tr("it does not fit");
}

// Whether `entity` can be the next pick.
bool acceptable(const QString& type, const QStringList& picks, const QString& entity,
                const SketchModel& model) {
  return refusal(type, picks, entity, model).isEmpty();
}

// Whether Midpoint's two picks are two lines or arcs (mitcad#4629, GitHub
// mitcad/Mitcad#1605), whose midpoints it joins: added as the Coincident of
// the two midpoints (build).
bool joinsMidpoints(const QString& type, const QStringList& picks, const SketchModel& model) {
  if (type != QStringLiteral("midpoint") || picks.size() != 2) {
    return false;
  }
  return std::all_of(picks.begin(), picks.end(), [&model](const QString& id) {
    const CurveData* c = model.curve(id);
    return c != nullptr && (c->isLine() || c->isArc());
  });
}

// Whether Midpoint's picks are three points (mitcad#5711, GitHub
// mitcad/Mitcad#1775): the last one held at the middle of the other two,
// added as a Symmetry of the two about it (build).
bool middleOfPoints(const QString& type, const QStringList& picks, const SketchModel& model) {
  return type == QStringLiteral("midpoint") && picks.size() == 3 &&
         std::all_of(picks.begin(), picks.end(), [&model](const QString& id) { return isPoint(model, id); });
}

// Three selected points for Midpoint (mitcad#5711), in the order the
// constraint takes them: the point nearest the middle of the other two
// last, as the one held there; on a tie the later selected. Other picks
// as they are.
QStringList middlePointLast(const QString& type, const QStringList& picks, const SketchModel& model) {
  if (!middleOfPoints(type, picks, model)) {
    return picks;
  }
  std::optional<V2> at[3];
  for (int i = 0; i < 3; ++i) {
    at[i] = model.pointAt(picks[i]);
    if (!at[i]) {
      return picks;
    }
  }
  int middle = 2;
  double best = std::numeric_limits<double>::infinity();
  for (int i = 2; i >= 0; --i) {
    const V2& a = *at[(i + 1) % 3];
    const V2& b = *at[(i + 2) % 3];
    const double off = std::hypot(at[i]->x - (a.x + b.x) / 2.0, at[i]->y - (a.y + b.y) / 2.0);
    if (off < best) {
      best = off;
      middle = i;
    }
  }
  QStringList ordered;
  for (int i = 0; i < 3; ++i) {
    if (i != middle) {
      ordered << picks[i];
    }
  }
  return ordered << picks[middle];
}

// What Midpoint on three points added (mitcad#5711), for the status line.
QString middleOfPointsAdded() {
  return QObject::tr("Midpoint added: the middle point is held halfway between the other two, kept as a Symmetry "
                     "about it.");
}

// Where the spline of a Perpendicular with a line was clicked (mitcad#3946),
// for `sketch.add_constraint`'s `near`: the right angle is kept at the
// crossing nearest it. Null for other constraints and for picks taken from
// the selection.
QJsonValue pickedPlace(const QString& type, const QStringList& picks, const SketchModel& model,
                       const std::vector<V2>& clicks) {
  if (type != QStringLiteral("perpendicular") || picks.size() != 2 || clicks.size() < 2) {
    return {};
  }
  for (int i = 0; i < 2; ++i) {
    const CurveData* c = model.curve(picks[i]);
    if (c != nullptr && c->isSpline()) {
      return xy(clicks[static_cast<std::size_t>(i)]);
    }
  }
  return {};
}

// The constraint of complete picks, clicked at `clicks` (none for a
// selection).
QJsonObject build(const QString& type, const QStringList& picks, const SketchModel& model,
                  const std::vector<V2>& clicks) {
  const auto obj = [](const QString& t, std::initializer_list<std::pair<const char*, QString>> fields) {
    QJsonObject k{{QStringLiteral("type"), t}};
    for (const auto& [key, value] : fields) {
      k.insert(QLatin1String(key), value);
    }
    return k;
  };
  if (joinsMidpoints(type, picks, model)) {
    // Midpoint on two lines or arcs (mitcad#4629, GitHub
    // mitcad/Mitcad#1605): their midpoints coincident, as Coincident
    // joins two midpoints; no point is made.
    const QString first = SketchModel::midpointId(picks[0]);
    const QString second = SketchModel::midpointId(picks[1]);
    return obj(QStringLiteral("coincident"), {{"point", first}, {"entity", second}});
  }
  if (middleOfPoints(type, picks, model)) {
    // Midpoint on three points (mitcad#5711, GitHub mitcad/Mitcad#1775):
    // the first two a half turn apart about the third, which so stays at
    // their middle (a Symmetry about a center point, mitcad#3394).
    return obj(QStringLiteral("symmetric"), {{"a", picks[0]}, {"b", picks[1]}, {"axis", picks[2]}});
  }
  if (type == QStringLiteral("coincident") || type == QStringLiteral("midpoint")) {
    // On a control polygon segment or at its middle (mitcad#6573).
    for (int i = 0; i < 2; ++i) {
      if (model.isSegment(picks[i])) {
        return obj(QStringLiteral("segment_") + type, {{"point", picks[1 - i]}, {"segment", picks[i]}});
      }
    }
    // A point of the sketch first, else a midpoint (mitcad#3356) or a
    // handle's tip (mitcad#6707).
    const bool firstPoint =
        isPoint(model, picks[0]) || (isPositionOrTip(model, picks[0]) && !isPoint(model, picks[1]));
    const QString point = firstPoint ? picks[0] : picks[1];
    const QString other = firstPoint ? picks[1] : picks[0];
    return type == QStringLiteral("coincident") ? obj(type, {{"point", point}, {"entity", other}})
                                                : obj(type, {{"point", point}, {"curve", other}});
  }
  // Tangent on a handle and a circle or an arc, Equal on a handle and a
  // line, in either order (mitcad#6707).
  if (picks.size() == 2 && (type == QStringLiteral("tangent") || type == QStringLiteral("equal")) &&
      (model.isHandle(picks[0]) || model.isHandle(picks[1]))) {
    const bool first = model.isHandle(picks[0]);
    const QString& handle = first ? picks[0] : picks[1];
    const QString& other = first ? picks[1] : picks[0];
    return type == QStringLiteral("tangent")
               ? obj(QStringLiteral("handle_tangent"), {{"handle", handle}, {"curve", other}})
               : obj(QStringLiteral("handle_equal"), {{"a", handle}, {"b", other}});
  }
  // On a spline's tangent handle (mitcad#3619).
  if (const auto h = model.handle(picks[0])) {
    if (type == QStringLiteral("horizontal_vertical")) {
      const V2 d = h->tip - h->at;
      return obj(std::abs(d.x) >= std::abs(d.y) ? QStringLiteral("handle_horizontal")
                                                : QStringLiteral("handle_vertical"),
                 {{"handle", picks[0]}});
    }
    return obj(QStringLiteral("handle_") + type, {{"handle", picks[0]}, {"to", picks[1]}});
  }
  if (picks.size() == 2 && model.isHandle(picks[1]) && type != QStringLiteral("horizontal_vertical")) {
    // A line first, then the handle.
    return obj(QStringLiteral("handle_") + type, {{"handle", picks[1]}, {"to", picks[0]}});
  }
  // On a control polygon segment (mitcad#4706).
  if (const auto s = model.segment(picks[0])) {
    if (type == QStringLiteral("horizontal_vertical")) {
      const V2 d = s->to - s->from;
      return obj(std::abs(d.x) >= std::abs(d.y) ? QStringLiteral("segment_horizontal")
                                                : QStringLiteral("segment_vertical"),
                 {{"segment", picks[0]}});
    }
    return obj(QStringLiteral("segment_") + type, {{"segment", picks[0]}, {"to", picks[1]}});
  }
  if (picks.size() == 2 && model.isSegment(picks[1])) {
    // A line first, then the segment.
    return obj(QStringLiteral("segment_") + type, {{"segment", picks[1]}, {"to", picks[0]}});
  }
  if (type == QStringLiteral("horizontal_vertical")) {
    if (picks.size() == 1) {
      const CurveData* c = model.curve(picks[0]);
      const V2 d = c->curve.b - c->curve.a;
      return obj(std::abs(d.x) >= std::abs(d.y) ? QStringLiteral("horizontal") : QStringLiteral("vertical"),
                 {{"line", picks[0]}});
    }
    // The rule the auto constraints align centres by (mitcad#189).
    return obj(alignsHorizontally(*model.pointAt(picks[0]), *model.pointAt(picks[1]))
                   ? QStringLiteral("horizontal_points")
                   : QStringLiteral("vertical_points"),
               {{"a", picks[0]}, {"b", picks[1]}});
  }
  if (type == QStringLiteral("symmetric")) {
    return obj(type, {{"a", picks[0]}, {"b", picks[1]}, {"axis", picks[2]}});
  }
  if (const int end = endPointPick(type, picks, model); end >= 0) {
    // A curve's end point and a curve (mitcad#5277): the end's own curve
    // tangent to the other there; applyEach holds the end on it first.
    const QString point = picks[end];
    return obj(type, {{"a", endPointCurve(type, model, point)}, {"b", picks[1 - end]}, {"at", point}});
  }
  if (type == QStringLiteral("tangent") || type == QStringLiteral("smooth")) {
    // At the end where it was picked (mitcad#783).
    const QString at = tangentPoint(model, picks, clicks);
    if (!at.isEmpty()) {
      return obj(type, {{"a", picks[0]}, {"b", picks[1]}, {"at", at}});
    }
  }
  return obj(type, {{"a", picks[0]}, {"b", picks[1]}});
}

// Whether the sketch would add `constraint` as it is now, asked without
// changing anything (`sketch.add_constraint` with `check`, mitcad#2184).
// A refusal, or a model that cannot answer now (busy, a read-only
// window), is no.
bool sketchTakes(SketchController& c, const QJsonObject& constraint) {
  try {
    c.runModel({{QStringLiteral("cmd"), QStringLiteral("sketch.add_constraint")},
                {QStringLiteral("sketch"), c.uid()},
                {QStringLiteral("constraint"), constraint},
                {QStringLiteral("check"), true}});
    return true;
  } catch (const std::exception&) {
    return false;
  }
}

// Horizontal/Vertical's constraint as build made it, in its nearer
// direction, turned to the other direction when the sketch takes only that
// (mitcad#2184, horizontalVerticalDirection): the nearer one already
// implied or in conflict. Its picks must be the sketch's own entities.
QJsonObject inDirectionAdded(SketchController& c, QJsonObject constraint) {
  const QString nearer = constraint.value(QStringLiteral("type")).toString();
  const QString chosen = horizontalVerticalDirection(nearer, [&c, &constraint](const QString& type) {
    QJsonObject asked = constraint;
    asked.insert(QStringLiteral("type"), type);
    return sketchTakes(c, asked);
  });
  constraint.insert(QStringLiteral("type"), chosen);
  return constraint;
}

// Tangent on a curve's end point and a curve (mitcad#5277, GitHub
// mitcad/Mitcad#1714): the end held on the curve by a Coincident in `op`,
// before the tangent build() makes, unless a Coincident holds it there
// already (logged). `made` tells whether one was added. False, with the
// model's reason in `op`, when it was refused; true for any other picks,
// which need none. The picks are the sketch's own entities by now (the
// axes made, the body items projected).
bool holdEndOnCurve(SketchOp& op, const QString& type, const QStringList& picks, bool& made) {
  made = false;
  const int end = endPointPick(type, picks, op.model());
  if (end < 0) {
    return true;
  }
  const QString point = picks[end];
  const QString other = picks[1 - end];
  if (heldOn(op.model(), point, other)) {
    qDebug().noquote() << QStringLiteral("Tangent: %1 is held on %2 already").arg(point, other);
    return true;
  }
  QJsonObject on = op.command(QStringLiteral("sketch.add_constraint"));
  on.insert(QStringLiteral("constraint"), QJsonObject{{QStringLiteral("type"), QStringLiteral("coincident")},
                                                      {QStringLiteral("point"), point},
                                                      {QStringLiteral("entity"), other}});
  QJsonObject result;
  if (!op.run(on, &result)) {
    qDebug().noquote() << QStringLiteral("Constraint coincident refused: %1").arg(logname::text(op.error()));
    return false;
  }
  made = true;
  const QJsonArray ids = result.value(QStringLiteral("constraints")).toArray();
  qDebug().noquote() << QStringLiteral("Added constraint coincident %1 on %2, %3")
                            .arg(ids.isEmpty() ? QString() : ids.first().toString(), point, other);
  return true;
}

void replaceConstraint(SketchController& c, const QString& type, QStringList picks, const std::vector<V2>& clicks,
                       const QString& blocker, RefusedBy by);

// A constraint refused (mitcad#1566): its reason as the tool's error; for
// a conflict whose one blocking item Replace may swap out (mitcad#2090,
// offersReplace), with that button.
void showRefusal(SketchController& c, const QString& type, const QStringList& picks, const std::vector<V2>& clicks,
                 RefusedBy by, bool severalSets, const ConflictText& conflict, const QString& reason) {
  const QString message = QObject::tr("%1 not added: %2").arg(constraintName(type), reason);
  if (!offersReplace(conflict, by, severalSets)) {
    c.error(message);
    return;
  }
  const QString blocker = replaceable(conflict);
  QPointer<SketchController> self(&c);
  c.offerReplace(message, NoticeLevel::Error, blocker, [self, type, picks, clicks, blocker, by] {
    if (self) {
      replaceConstraint(*self, type, picks, clicks, blocker, by);
    }
  });
}

// Replace pressed (mitcad#2090): the one constraint or dimension that
// blocked the constraint removed, and the constraint added again on the
// same picks (its axes and body items made or projected again), as one
// undo step labelled as the constraint. Refused, all is undone and the new
// refusal shown as any refusal, with its own Replace when it has one.
void replaceConstraint(SketchController& c, const QString& type, QStringList picks, const std::vector<V2>& clicks,
                       const QString& blocker, RefusedBy by) {
  SketchOp op(c);
  QJsonObject remove = op.command(QStringLiteral("sketch.remove"));
  remove.insert(QStringLiteral("items"), QJsonArray{blocker});
  bool ok = op.run(remove);
  ok = ok && op.axisInputs(picks) && op.bodyInputs(picks);
  if (ok && type == QStringLiteral("coincident")) {
    picks = coincidentPicks(op.model(), picks); // mitcad#6424
  }
  // A curve's end point and a curve (mitcad#5277): the end held on the
  // curve again too.
  bool onCurve = false;
  ok = ok && holdEndOnCurve(op, type, picks, onCurve);
  QJsonObject result;
  QJsonObject constraint;
  if (ok) {
    constraint = build(type, picks, op.model(), clicks);
    QJsonObject cmd = op.command(QStringLiteral("sketch.add_constraint"));
    cmd.insert(QStringLiteral("constraint"), constraint);
    if (const QJsonValue nearPlace = pickedPlace(type, picks, op.model(), clicks); !nearPlace.isNull()) {
      cmd.insert(QStringLiteral("near"), nearPlace);
    }
    ok = op.run(cmd, &result);
  }
  if (!ok) {
    const QString reason =
        op.error().isEmpty() ? QObject::tr("the body geometry could not be projected") : op.error();
    const ConflictText conflict = op.conflict();
    op.rollback();
    qDebug().noquote() << QStringLiteral("Sketch conflict replace refused: %1").arg(logname::text(reason));
    showRefusal(c, type, picks, clicks, by, false, conflict, reason);
    return;
  }
  op.setLabel(c.undoLabel());
  op.commit();
  const QJsonArray made = result.value(QStringLiteral("constraints")).toArray();
  const QString id = made.isEmpty() ? QString() : made.first().toString();
  qDebug().noquote() << QStringLiteral("Sketch conflict replaced: %1 by %2").arg(blocker, id);
  qDebug().noquote() << QStringLiteral("Added constraint %1 %2 on %3")
                            .arg(constraint.value(QStringLiteral("type")).toString(), id,
                                 picks.join(QStringLiteral(", ")));
}

// Adds a constraint for each set of complete picks, as one undo step. A
// refused one is left out, so entities already constrained do not stop
// the others; when all are refused nothing changes. `by`: where the
// constraint comes from, and `shift` whether Shift was held at it: a
// conflict with one blocking item then offers Replace, or Shift held at a
// tool's click swaps it out at once (mitcad#2090, SketchConflict.hpp).
// `retained`, when given: the selection a constraint tool took as its
// picks and gives back afterwards (mitcad#3232), whose merged points
// follow the kept ones as the editor's selection does.
bool applyEach(SketchController& c, const QString& type, const QVector<QStringList>& sets,
               const std::vector<V2>& clicks = {}, RefusedBy by = RefusedBy::Selection, bool shift = false,
               Selection* retained = nullptr) {
  SketchOp op(c);
  int added = 0;
  QString reason;
  // The last refusal as read (mitcad#2090), and the item Shift swapped out
  // with its kind (mitcad#3303).
  ConflictText refused;
  QString replaced;
  BlockerKind replacedKind = BlockerKind::Unknown;
  const bool severalSets = sets.size() > 1;
  // Points a coincident merged away (mitcad#260): removed -> kept, for the
  // later picks and the selection.
  QHash<QString, QString> merged;
  const auto current = [&merged](QString id) {
    for (int guard = 0; guard < 64 && merged.contains(id); ++guard) {
      id = merged.value(id);
    }
    return id;
  };
  for (QStringList picks : sets) {
    for (QString& pick : picks) {
      pick = current(pick);
    }
    // The axes and the origin a pick stands for, made now (mitcad#500).
    if (!op.axisInputs(picks)) {
      reason = op.error();
      refused = ConflictText();
      continue;
    }
    // The body edges and vertices it names, projected now (linked) or an
    // existing projection of them reused, in the constraint's undo step
    // (mitcad#1782): the constraint is on the projected entities.
    if (!op.bodyInputs(picks)) {
      reason = op.error().isEmpty() ? QObject::tr("the body geometry could not be projected") : op.error();
      refused = ConflictText();
      continue;
    }
    if (type == QStringLiteral("coincident")) {
      picks = coincidentPicks(op.model(), picks); // mitcad#6424
    }
    QJsonObject constraint = build(type, picks, op.model(), clicks);
    if (type == QStringLiteral("horizontal_vertical")) {
      // The other direction when the nearer one cannot be added and it
      // can (mitcad#2184); the picks' axes and body items are made by now.
      const QString nearer = constraint.value(QStringLiteral("type")).toString();
      constraint = inDirectionAdded(c, constraint);
      const QString chosen = constraint.value(QStringLiteral("type")).toString();
      if (chosen != nearer) {
        qDebug().noquote() << QStringLiteral("Horizontal/Vertical: %1 on %2 cannot be added; %3 instead")
                                  .arg(nearer, picks.join(QStringLiteral(", ")), chosen);
      }
    }
    QJsonObject cmd = op.command(QStringLiteral("sketch.add_constraint"));
    cmd.insert(QStringLiteral("constraint"), constraint);
    // The spline's click (mitcad#3946).
    if (const QJsonValue nearPlace = pickedPlace(type, picks, op.model(), clicks); !nearPlace.isNull()) {
      cmd.insert(QStringLiteral("near"), nearPlace);
    }
    // Tangent on a curve's end point and a curve (mitcad#5277, GitHub
    // mitcad/Mitcad#1714): the end held on the curve by a Coincident first,
    // unless one holds it there already, in the same undo step; refused,
    // the set is refused as the tangent would be. `beforeOnCurve` is the
    // action before it, to take it back with a refused tangent.
    const int beforeOnCurve = endPointPick(type, picks, op.model()) >= 0 ? op.mark() : -1;
    bool onCurve = false;
    if (!holdEndOnCurve(op, type, picks, onCurve)) {
      reason = op.error();
      refused = op.conflict();
      continue;
    }
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      reason = op.error();
      refused = op.conflict();
      qDebug().noquote() << QStringLiteral("Constraint %1 refused: %2")
                                .arg(constraint.value(QStringLiteral("type")).toString(), logname::text(reason));
      if (!shiftReplaces(refused, by, severalSets, shift)) {
        if (onCurve) {
          // Both or neither (mitcad#5277): the end goes back off the curve.
          op.rollbackTo(beforeOnCurve);
          qDebug().noquote() << QStringLiteral("Tangent: the coincident on %1 taken back")
                                    .arg(picks.join(QStringLiteral(", ")));
        }
        continue;
      }
      // Shift held at the click (mitcad#2090): the one item that blocks it
      // goes in the same undo step, before anything else can change.
      const QString blocker = replaceable(refused);
      // Its kind while the sketch still has it.
      const BlockerKind kind = blockerKind(c.model(), blocker);
      QJsonObject remove = op.command(QStringLiteral("sketch.remove"));
      remove.insert(QStringLiteral("items"), QJsonArray{blocker});
      if (!op.run(remove) || !op.run(cmd, &result)) {
        reason = op.error();
        op.rollback();
        qDebug().noquote() << QStringLiteral("Sketch conflict replace refused: %1").arg(logname::text(reason));
        c.error(QObject::tr("%1 not added: %2").arg(constraintName(type), reason));
        return false;
      }
      op.setLabel(c.undoLabel());
      replaced = blocker;
      replacedKind = kind;
    }
    if (onCurve) {
      // The step is named for the tangent, not for the coincident that ran
      // first (mitcad#5277).
      op.setLabel(c.undoLabel());
    }
    ++added;
    if (!replaced.isEmpty()) {
      const QJsonArray made = result.value(QStringLiteral("constraints")).toArray();
      qDebug().noquote() << QStringLiteral("Sketch conflict replaced (Shift): %1 by %2")
                                .arg(replaced, made.isEmpty() ? QString() : made.first().toString());
    }
    const QJsonObject merge = result.value(QStringLiteral("merged")).toObject();
    if (!merge.isEmpty()) {
      // Two curve ends became one point.
      const QString kept = merge.value(QStringLiteral("kept")).toString();
      const QString removed = merge.value(QStringLiteral("removed")).toString();
      merged.insert(removed, kept);
      qDebug().noquote() << QStringLiteral("Merged points %1 into %2 (coincident on %3)")
                                .arg(removed, kept, picks.join(QStringLiteral(", ")));
      continue;
    }
    const QJsonArray made = result.value(QStringLiteral("constraints")).toArray();
    // A tangent's point (mitcad#783).
    const QString at = constraint.value(QStringLiteral("at")).toString();
    qDebug().noquote() << QStringLiteral("Added constraint %1 %2 on %3%4")
                              .arg(constraint.value(QStringLiteral("type")).toString(),
                                   made.isEmpty() ? QString() : made.first().toString(),
                                   picks.join(QStringLiteral(", ")),
                                   at.isEmpty() ? QString() : QStringLiteral(" at ") + at);
  }
  if (added == 0) {
    op.rollback();
    // With Replace when one item blocks it (mitcad#2090): the sketch as it
    // is after the rollback is the one Replace checks against.
    showRefusal(c, type, sets.isEmpty() ? QStringList() : sets.first(), clicks, by, severalSets, refused, reason);
    return false;
  }
  if (!merged.isEmpty()) {
    // The selection holds the kept point instead of a removed one, once.
    const auto follow = [&c, &merged, &current](const Selection& from) {
      Selection selection;
      for (SelectionItem item : from) {
        if (item.owner == c.uid() && item.kind == SelectKind::SketchPoint && merged.contains(item.name)) {
          item.name = current(item.name);
          if (selection.contains(item)) {
            continue;
          }
        }
        selection.append(item);
      }
      return selection;
    };
    if (retained != nullptr) {
      *retained = follow(*retained);
    }
    const Selection selection = follow(c.host().selection());
    if (selection != c.host().selection()) {
      c.host().setSelection(selection);
    }
  }
  op.commit();
  if (!replaced.isEmpty()) {
    // What Shift did, in words (mitcad#2090): an information notice, one
    // whole message for the kind of item replaced (mitcad#3303).
    c.notice(replacedNotice(constraintName(type), replacedKind), NoticeLevel::Information);
  }
  if (added < static_cast<int>(sets.size())) {
    // Some left out: a warning (mitcad#1051).
    c.notice(QObject::tr("%1: %2 of %3 added; the others were refused: %4")
                 .arg(constraintName(type))
                 .arg(added)
                 .arg(static_cast<int>(sets.size()))
                 .arg(reason),
             NoticeLevel::Warning);
  }
  return true;
}

bool apply(SketchController& c, const QString& type, const QStringList& picks,
           const std::vector<V2>& clicks = {}, RefusedBy by = RefusedBy::Selection, bool shift = false,
           Selection* retained = nullptr) {
  if (type == QStringLiteral("fix")) {
    SketchOp op(c);
    bool fixed = true;
    for (const QString& id : picks) {
      const PointData* p = c.model().point(id);
      const CurveData* curve = c.model().curve(id);
      fixed = fixed && ((p != nullptr && p->fixed) || (curve != nullptr && curve->fixed));
    }
    QJsonObject cmd = op.command(QStringLiteral("sketch.set_fixed"));
    cmd.insert(QStringLiteral("entities"), QJsonArray::fromStringList(picks));
    cmd.insert(QStringLiteral("fixed"), !fixed);
    if (!op.run(cmd)) {
      const QString reason = op.error();
      op.rollback();
      c.error(QObject::tr("Fix/Unfix: %1").arg(reason));
      return false;
    }
    op.commit();
    qDebug().noquote() << QStringLiteral("%1 %2").arg(fixed ? QStringLiteral("Unfixed") : QStringLiteral("Fixed"),
                                                      picks.join(QStringLiteral(", ")));
    return true;
  }
  return applyEach(c, type, {picks}, clicks, by, shift, retained);
}

// The selection a constraint leaves selected (mitcad#3232, GitHub
// mitcad/Mitcad#844), for the next constraint or Construction: `selection`
// without the sketch's points and curves the sketch no longer has. The
// axes and the origin stay: they stand for the entities made for them.
Selection existingSelection(const SketchController& c, const Selection& selection) {
  Selection kept;
  for (const SelectionItem& item : selection) {
    if (item.owner == c.uid() && (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint) &&
        !isAxisSelection(item) && c.model().curve(item.name) == nullptr && c.model().point(item.name) == nullptr) {
      continue;
    }
    kept.append(item);
  }
  return kept;
}

// Constraints that a selection of more than they take applies to the
// first entity with each of the others (a line's horizontal/vertical: to
// each line).
bool pairwise(const QString& type) {
  return type == QStringLiteral("equal") || type == QStringLiteral("parallel") ||
         type == QStringLiteral("perpendicular") || type == QStringLiteral("collinear") ||
         type == QStringLiteral("concentric") || type == QStringLiteral("tangent") ||
         type == QStringLiteral("coincident") || type == QStringLiteral("horizontal_vertical");
}

// The picks of each constraint a preselection makes: the selection itself
// when it is what the constraint takes; for a pairwise constraint, the
// first entity with each of the others, in the order they were selected.
// Empty when the selection does not fit.
QVector<QStringList> selectionSets(const QString& type, const QStringList& picks, const SketchModel& model) {
  QStringList ordered;
  for (const QString& pick : picks) {
    if (!acceptable(type, ordered, pick, model)) {
      break;
    }
    ordered << pick;
  }
  if (ordered.size() == picks.size() &&
      (type == QStringLiteral("fix") || static_cast<int>(ordered.size()) == needed(type, ordered, model))) {
    // Midpoint's three points: the one nearest the others' middle is held
    // there (mitcad#5711).
    return {middlePointLast(type, ordered, model)};
  }
  if (!pairwise(type) || picks.size() < 2) {
    return {};
  }
  const QString& first = picks.first();
  QVector<QStringList> sets;
  if (needed(type, {first}, model) == 1) {
    for (const QString& pick : picks) {
      if (!acceptable(type, {}, pick, model) || needed(type, {pick}, model) != 1) {
        return {};
      }
      sets << QStringList{pick};
    }
    return sets;
  }
  for (const QString& pick : picks.mid(1)) {
    if (!acceptable(type, {first}, pick, model)) {
      return {};
    }
    sets << QStringList{first, pick};
  }
  return sets;
}

// Whether a constraint takes body edges out of the sketch plane too, as
// what they project to along its normal (mitcad#3237): Collinear, whose
// line may be a visible straight edge below or above the sketch, as Sketch
// Dimension takes them (mitcad#866). The others take the body items in the
// plane only (mitcad#1782).
bool takesOutOfPlane(const QString& type) { return type == QStringLiteral("collinear"); }

// Why a body item is no line to a constraint that takes edges out of the
// plane (mitcad#3237): a straight edge along the sketch's normal, seen end
// on, projects to a point. Empty for any other pick (refusal() decides).
QString endOnRefusal(const SketchController& c, const QString& type, const QString& entity) {
  if (!takesOutOfPlane(type)) {
    return {};
  }
  QString part;
  const BodyItem* item = c.bodyGeometryShown().item(entity, &part);
  if (item == nullptr || !part.isEmpty() || item->isVertex() || !item->isPoint()) {
    return {};
  }
  return QObject::tr("the body edge is perpendicular to the sketch plane: it projects to a point, not a line");
}

// The picks a selection gives a constraint, in its order: the sketch's
// points and curves; its axes and origin as the entities the sketch has for
// them, else as their picks, made when the constraint is added (mitcad#899;
// Fix/Unfix leaves them out); and body edges and vertices in the sketch
// plane by their body ids, projected when the constraint is added
// (mitcad#1782; not for Fix/Unfix), for Collinear also those out of the
// plane (mitcad#3237, takesOutOfPlane). A point an offset computes gives
// the sketch's own point held there (mitcad#6424), but for Coincident, which
// may hold the other pick on it (coincidentPicks), and Tangent
// (takesOffsetPoint). `outside` is set when a
// body edge or vertex is selected that is none of those (out of the plane
// where the constraint does not take it, a hidden body, a body after the
// sketch).
QStringList constraintSelectionPicks(SketchController& c, const Selection& selected, const QString& type,
                                     bool& outside) {
  const bool fix = type == QStringLiteral("fix");
  outside = false;
  QStringList picks;
  const Selection items = takesOffsetPoint(type, false) ? selected : withOwnPoints(c.model(), c.uid(), selected);
  for (const SelectionItem& item : items) {
    if (item.owner == c.uid() && (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint)) {
      picks << c.model().selectionPicks({item.name}, !fix);
    } else if (!fix && (item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex)) {
      const QString body = bodySelectionPick(c, item, takesOutOfPlane(type));
      if (body.isEmpty()) {
        outside = true;
      } else {
        picks << body;
      }
    }
  }
  // A selected point a derived offset computes, where the constraint cannot
  // hold it and a point of the sketch lies on it (mitcad#6428): that point,
  // as a click there takes it (ConstraintTool::pickedAt).
  for (int i = 0; i < picks.size(); ++i) {
    const PointData* p = c.model().point(picks[i]);
    if (p == nullptr || !p->derived ||
        takesOffsetPoint(type, i > 0 && madeByDerivedOffset(c.model(), picks.first()))) {
      continue;
    }
    if (const QString own = ownPointAt(c.model(), picks[i], picks); !own.isEmpty()) {
      logOwnPoint(constraintName(type), own, picks[i]);
      picks[i] = own;
    }
  }
  return picks;
}

// The sketch with the body edges and vertices in its plane as the fixed
// entities they project to (mitcad#1782; for Collinear those out of it
// too, mitcad#3237), and its axes and origin as the
// fixed line and point the model makes for them: what a constraint tool
// decides with.
SketchModel constraintView(const SketchController& c) {
  SketchModel view = c.model();
  c.bodyGeometryShown().addTo(view);
  view.addAxisPicks();
  return view;
}

class ConstraintTool : public SketchTool {
public:
  // The selection is read when the tool is made, as the Sketch Dimension
  // tool does, before starting it can change anything.
  ConstraintTool(SketchController& c, const QString& type)
      : SketchTool(c), m_type(type), m_selection(c.host().selection()) {}

  QString name() const override { return constraintName(m_type); }
  bool snaps() const override { return false; }
  // Fit Point Spline handles (mitcad#3619), for the constraints that take
  // them.
  bool picksHandles() const override { return takesHandles(m_type); }
  // And control polygon segments of Control Point Splines (mitcad#4706).
  bool picksSegments() const override { return takesSegments(m_type); }

  void start() override {
    takeSelection();
    prompt();
  }

  void move(const Snap& snap) override {
    const QString entity = entityAt(snap.screen);
    const bool fits = acceptable(m_type, m_picks, entity, view());
    m_c.setHover(fits ? entity : QString());
    showEnd(fits ? entity : QString(), snap.at);
    showDirection(fits ? entity : QString());
  }

  void press(const Snap& snap) override {
    if (m_finished) {
      return; // the tool ends at the release (giveBackSelection)
    }
    const QString entity = entityAt(snap.screen);
    if (entity.isEmpty()) {
      return;
    }
    // The spline or the control polygon segment lying on it, whichever was
    // not picked (mitcad#4706).
    if (swapOverlap(snap.screen, entity)) {
      return;
    }
    // A pick the constraint does not take says why (mitcad#865).
    const QString why = pickRefusal(m_picks, entity);
    if (!why.isEmpty()) {
      qDebug().noquote() << QStringLiteral("%1 pick %2 refused: %3").arg(name(), entity, logname::text(why));
      // An error, as for a selection (selectionNotTaken): with the picks so
      // far it is an incompatible set of picks (docs/ui/feedback.md).
      showRefused(QObject::tr("%1 does not take that: %2").arg(name(), why));
      prompt();
      return;
    }
    // A new constraint begins: the last refusal's blocking items, which its
    // prompt replaces on the status line, are no longer painted
    // (mitcad#1761).
    m_c.setConflict(QStringLiteral("action"), {});
    clearRefused();
    // For UI tests: the point of the sketch taken where an offset's
    // computed point lies too (mitcad#6428).
    if (view().point(entity) != nullptr || view().isMidpoint(entity)) {
      const QString there = m_c.entityAt(snap.screen, PickPoints);
      if (const PointData* p = m_c.model().point(there); there != entity && p != nullptr && p->derived) {
        logOwnPoint(name(), entity, there);
      }
    }
    // For UI tests: a body edge or vertex picked, projected only when the
    // constraint is added (mitcad#1782), one out of the plane as what it
    // projects to (mitcad#3237).
    if (const BodyItem* item = m_c.bodyGeometryShown().item(entity)) {
      qDebug().noquote() << QStringLiteral("%1 picked %2 of %3 (%4)%5")
                                .arg(name(), item->describe(), item->body, entity,
                                     item->inPlane ? QString()
                                                   : QStringLiteral(", out of the plane: projected as a %1")
                                                         .arg(item->isPoint() ? QStringLiteral("point") : item->type));
    }
    m_picks << entity;
    m_clicks.push_back(snap.at);
    bool refused = false;
    QString added;
    if (static_cast<int>(m_picks.size()) >= needed(m_type, m_picks, view())) {
      // Midpoint on two lines or arcs (mitcad#4629): the hint says that
      // their midpoints were joined, not a point put at a middle.
      const bool joined = joinsMidpoints(m_type, m_picks, view());
      // Midpoint on three points (mitcad#5711): the hint says that the
      // last is held at the middle, kept as a Symmetry.
      const bool middle = middleOfPoints(m_type, m_picks, view());
      // Where each pick was clicked, when all were (not when the first came
      // from the selection).
      const std::vector<V2> clicks = m_clicks.size() == static_cast<std::size_t>(m_picks.size())
                                         ? m_clicks
                                         : std::vector<V2>();
      // The selection the first picks came from (mitcad#3232): given back
      // when the constraint is added, its merged points as the kept ones.
      Selection retained = std::exchange(m_retained, {});
      // Shift held at this click replaces the one item that blocks it
      // (mitcad#2090).
      refused = !apply(m_c, m_type, m_picks, clicks, RefusedBy::ToolPick, snap.modifiers.testFlag(Qt::ShiftModifier),
                       retained.isEmpty() ? nullptr : &retained);
      m_picks.clear();
      m_clicks.clear();
      if (!refused && middle) {
        added = middleOfPointsAdded();
        qDebug().noquote() << QStringLiteral("Midpoint held a point at the middle of two points");
      }
      if (!refused && !retained.isEmpty()) {
        giveBackSelection(retained, added);
        return;
      }
      if (!refused && joined) {
        added = QObject::tr("%1 added: the midpoints of the two curves coincide.").arg(name());
        qDebug().noquote() << QStringLiteral("Midpoint joined the midpoints of two curves");
      }
    }
    // The accepted picks in the selection's colour (mitcad#3648, GitHub
    // mitcad/Mitcad#1243): the geometry the constraint takes, apart from
    // the hover's colour of the next pick.
    m_c.setPicked(m_picks, SketchController::PickedLook::Selection);
    m_c.setHover(QString());
    showEnd(QString(), snap.at);
    showDirection(QString());
    // A refused constraint keeps its reason on the status line instead of
    // the prompt (mitcad#865).
    if (!refused) {
      prompt(added);
    }
  }

  // Tangent and Curvature: the constraint's glyph at the end it would use
  // (mitcad#783). Horizontal/Vertical: the glyph of the direction it would
  // add, by the cursor (mitcad#2184).
  void paint(ToolPreview& preview) const override {
    if (!m_direction.isEmpty()) {
      preview.glyph = m_direction;
      return;
    }
    if (m_end.isEmpty()) {
      return;
    }
    if (const auto at = view().pointAt(m_end)) {
      preview.glyph = m_type;
      preview.glyphAt = *at;
    }
  }

  // A constraint started from the selection ends the tool with the
  // release of its last pick (mitcad#3232): the release does not reach the
  // selection, and the sketch is back in selection mode with the selection
  // given back.
  void release(const Snap& /*snap*/) override {
    if (m_finished) {
      m_c.stopTool(); // this tool is deleted later
    }
  }

  bool cancel() override {
    if (m_picks.isEmpty() || m_finished) {
      return false;
    }
    // Cancelled as before: the selection the picks came from is not given
    // back (mitcad#3232 keeps it only for a constraint added).
    m_retained.clear();
    m_picks.clear();
    clearRefused();
    m_clicks.clear();
    m_end.clear();
    showDirection(QString());
    m_c.setPicked({});
    prompt();
    return true;
  }

private:
  // The end a tangent or curvature would use with `hover` (a fitting pick, or
  // none) as the next pick at `cursor` (mitcad#783): as the constraint is
  // built; with only a spline picked, its end nearest the click. Logged when
  // it changes, for the UI tests.
  void showEnd(const QString& hover, const V2& cursor) {
    QString end;
    // A curve's end point and a curve (mitcad#5277): the end point picked
    // or hovered, also after a first pick from the selection.
    if (m_picks.size() == 1) {
      if (!hover.isEmpty()) {
        const int at = endPointPick(m_type, {m_picks[0], hover}, view());
        end = at == 0 ? m_picks[0] : at == 1 ? hover : QString();
      } else if (!endPointCurve(m_type, view(), m_picks[0]).isEmpty()) {
        end = m_picks[0];
      }
    }
    // Not for a first pick from the selection: no click says its end.
    if (end.isEmpty() && (m_type == QStringLiteral("tangent") || m_type == QStringLiteral("smooth")) &&
        m_picks.size() == 1 && m_clicks.size() == 1) {
      if (!hover.isEmpty()) {
        end = tangentPoint(view(), {m_picks[0], hover}, {m_clicks[0], cursor});
      } else if (const CurveData* c = view().curve(m_picks[0]);
                 c != nullptr && (c->isSpline() || c->isConic())) {
        end = nearestEnd(view(), curveEnds(*c), {m_clicks[0]});
      }
    }
    if (end != m_end) {
      m_end = end;
      if (!end.isEmpty()) {
        qDebug().noquote() << QStringLiteral("%1 would apply at %2").arg(name(), end);
      }
    }
  }

  // Horizontal/Vertical: the direction it would add with `hover` (a
  // fitting pick, or none) as its last pick (mitcad#2184), whose glyph
  // paint() shows by the cursor: the nearer one, or the other one when the
  // sketch takes only that (inDirectionAdded, as the click decides), asked
  // once per picks and sketch revision. With a pick of an axis or a body
  // item not in the sketch yet (made or projected only when the constraint
  // is added) the sketch cannot be asked: the nearer one. Logged when it
  // changes, for the UI tests.
  void showDirection(const QString& hover) {
    QString direction;
    QStringList picks;
    if (m_type == QStringLiteral("horizontal_vertical") && !hover.isEmpty()) {
      picks = QStringList(m_picks) << hover;
      if (static_cast<int>(picks.size()) >= needed(m_type, picks, view())) {
        const QString key =
            QStringLiteral("%1 %2").arg(picks.join(QLatin1Char(','))).arg(m_c.modelRevision());
        if (key == m_directionKey) {
          direction = m_direction;
        } else {
          QJsonObject constraint = build(m_type, picks, view(), {});
          const SketchModel& own = m_c.model();
          if (std::all_of(picks.begin(), picks.end(), [&own](const QString& id) {
                return own.point(id) != nullptr || own.curve(id) != nullptr || own.isMidpoint(id) || own.isHandle(id);
              })) {
            constraint = inDirectionAdded(m_c, constraint);
          }
          direction = constraint.value(QStringLiteral("type")).toString();
          m_directionKey = key;
        }
      }
    }
    if (direction.isEmpty()) {
      m_directionKey.clear();
    }
    if (direction != m_direction) {
      m_direction = direction;
      if (!direction.isEmpty()) {
        qDebug().noquote() << QStringLiteral("%1 would add %2 on %3")
                                  .arg(name(), direction, picks.join(QStringLiteral(", ")));
      }
    }
  }

  // The sketch's points and curves selected when the tool started become
  // its first picks (mitcad#865), and body edges and vertices in the sketch
  // plane (mitcad#1782), when they fit in their order and are fewer than
  // the constraint takes (constrainSelection applies a selection that is
  // complete): the tool then waits for the rest. A selection that does not
  // fit is left as it is, and the notice says why, whatever is selected
  // (mitcad#6369, GitHub mitcad/Mitcad#1896).
  void takeSelection() {
    const Selection selected = std::exchange(m_selection, {});
    // The sketch's axes and origin selected (mitcad#899) as the entities
    // the sketch has for them, else as their picks, and body items: made
    // or projected when the constraint is added (applyEach).
    bool outside = false;
    const QStringList picks = constraintSelectionPicks(m_c, selected, m_type, outside);
    if (outside) {
      // Collinear takes edges out of the plane too (mitcad#3237).
      const QString why =
          takesOutOfPlane(m_type)
              ? QObject::tr("it takes body edges only of a visible body before the sketch")
              : QObject::tr("it takes body edges and vertices only in the sketch plane, of a visible body "
                            "before the sketch");
      selectionNotTaken(why);
      return;
    }
    if (picks.isEmpty()) {
      // Only items no constraint takes (a profile, a dimension, a body; an
      // axis for Fix/Unfix). The edited sketch itself, selected in the
      // timeline or the Browser to open it, is no choice of geometry.
      const bool chosen = std::any_of(selected.begin(), selected.end(), [this](const SelectionItem& item) {
        return item.owner != m_c.uid() || (item.kind != SelectKind::Sketch && item.kind != SelectKind::Feature);
      });
      if (chosen) {
        selectionNotTaken(QObject::tr("it takes points and curves of the sketch"));
      }
      return;
    }
    if (const QString why = selectionRefusal(picks); !why.isEmpty()) {
      selectionNotTaken(why);
      return;
    }
    m_picks = picks;
    m_c.setPicked(m_picks, SketchController::PickedLook::Selection);
    // Kept to be given back when the constraint is added (mitcad#3232);
    // meanwhile the picks show what the constraint takes.
    m_retained = selected;
    m_c.host().setSelection({});
    qDebug().noquote() << QStringLiteral("%1 takes the selection as its picks: %2")
                              .arg(name(), m_picks.join(QStringLiteral(", ")));
  }

  // The notice for a selection the tool does not take, logged: an
  // incompatible set of picks is an error (docs/ui/feedback.md "Decide by
  // outcome", mitcad#6428). The selection stays and the tool waits for its
  // picks.
  void selectionNotTaken(const QString& why) {
    qDebug().noquote() << QStringLiteral("%1 does not take the selection: %2").arg(name(), logname::text(why));
    showRefused(QObject::tr("%1 does not take the selection: %2").arg(name(), why));
  }

  // A refused selection or click, as an error in front of the next prompt;
  // it goes when the tool takes a pick, drops its picks or ends
  // (mitcad#6428).
  void showRefused(const QString& message) {
    m_c.notice(message, NoticeLevel::Error);
    m_refusedShown = true;
  }

  void clearRefused() {
    if (std::exchange(m_refusedShown, false)) {
      m_c.clearToolError();
    }
  }

  // Why the selection's `picks` cannot be the tool's first picks; empty when
  // they can, fewer than the constraint takes (mitcad#6369). Decided as
  // selectionSets() decides, so what that leaves is never left without a
  // reason: several picks of a pairwise constraint by the first with each of
  // the others, or each alone (Horizontal/Vertical on lines); the rest in
  // their order.
  QString selectionRefusal(const QStringList& picks) const {
    if (pairwise(m_type) && picks.size() >= 2) {
      const QStringList first{picks.first()};
      if (const QString why = pickRefusal(QStringList(), first.first()); !why.isEmpty()) {
        return why;
      }
      const bool alone = needed(m_type, first, view()) == 1;
      for (const QString& pick : picks.mid(1)) {
        if (const QString why = pickRefusal(alone ? QStringList() : first, pick); !why.isEmpty()) {
          return why;
        }
        if (alone && needed(m_type, QStringList{pick}, view()) != 1) {
          return takesWhole(m_type);
        }
      }
      return takesWhole(m_type);
    }
    QStringList taken;
    for (const QString& pick : picks) {
      if (const QString why = pickRefusal(taken, pick); !why.isEmpty()) {
        return why;
      }
      taken << pick;
    }
    return static_cast<int>(taken.size()) >= needed(m_type, taken, view()) ? takesWhole(m_type) : QString();
  }

  // The constraint started from the selection is added (mitcad#3232,
  // GitHub mitcad/Mitcad#844): the items of `retained` the sketch still
  // has are selected again, in their order (a merged point as the kept
  // one, applyEach), unless something else was selected meanwhile, so the
  // next constraint or Construction takes them without picking them again;
  // the tool ends at this pick's release. The tool's own clicked picks
  // stay its own. `added`, when given, says what was added instead
  // (Midpoint on three points, mitcad#5711).
  void giveBackSelection(const Selection& retained, const QString& added = QString()) {
    m_finished = true;
    m_c.setPicked({});
    m_c.setHover(QString());
    m_end.clear();
    showDirection(QString());
    // Keep Selection off (mitcad#4537, GitHub mitcad/Mitcad#1543): nothing
    // is given back, the selection stays empty.
    const bool keep = keepSelectionAfterConstraint();
    const Selection kept = keep ? existingSelection(m_c, retained) : Selection();
    if (m_c.host().selection().isEmpty() && !kept.isEmpty()) {
      m_c.host().setSelection(kept);
      m_c.keepConstraintSelection(m_type, kept);
    }
    QStringList names;
    for (const SelectionItem& item : m_c.host().selection()) {
      names << item.name;
    }
    qDebug().noquote() << QStringLiteral("%1 gives back the selection: %2")
                              .arg(name(), names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", ")));
    if (!added.isEmpty()) {
      m_c.hint(added);
    } else if (keep) {
      m_c.hint(QObject::tr("%1 added; the selection is kept for the next command.").arg(name()));
    } else {
      m_c.hint(QObject::tr("%1 added.").arg(name()));
    }
  }

  // The point or curve under the cursor: the sketch's, a body edge or
  // vertex in the sketch plane (mitcad#1782), for Collinear also one out
  // of it where the view shows it and in sight (mitcad#3237, as Sketch
  // Dimension picks them, mitcad#866), read again after the bodies
  // changed, or the sketch's origin or an axis (mitcad#500); Fix/Unfix
  // takes only the sketch's entities. Where it takes them, a control
  // polygon segment nearer than the curve, or lying on its own spline that
  // the constraint does not take (mitcad#4706); a point, a midpoint or a
  // handle stays the pick.
  QString entityAt(const QPointF& screen) const {
    const QString entity = entityWithoutSegments(screen);
    if (!takesSegments(m_type) || view().isHandle(entity)) {
      return entity;
    }
    const bool takesCurve = !entity.isEmpty() && pickRefusal(m_picks, entity).isEmpty();
    return m_c.segmentOr(screen, entity, takesCurve);
  }

  // A second click on a spline picked already, where one of its control
  // polygon segments lies on it (Degree 1, a straight stretch;
  // mitcad#4706): the segment takes its place among the picks, and a
  // second click on that segment there gives the spline back. Whether it
  // swapped.
  bool swapOverlap(const QPointF& screen, const QString& entity) {
    if (!takesSegments(m_type) || entity.isEmpty()) {
      return false;
    }
    // The spline and the segment lying on it under the pointer.
    QString segment;
    QString curve;
    if (const auto s = view().segment(entity)) {
      if (m_c.overlappingSegment(screen, s->curve) == entity) {
        segment = entity;
        curve = s->curve;
      }
    } else {
      segment = m_c.overlappingSegment(screen, entity);
      curve = entity;
    }
    if (segment.isEmpty() || curve.isEmpty()) {
      return false;
    }
    const bool curvePicked = m_picks.contains(curve);
    const QString was = curvePicked ? curve : segment;
    const QString other = curvePicked ? segment : curve;
    const int index = static_cast<int>(m_picks.indexOf(was));
    if (index < 0 || m_picks.contains(other) || !pickRefusal(m_picks.mid(0, index), other).isEmpty()) {
      return false;
    }
    clearRefused();
    m_picks[index] = other;
    qDebug().noquote() << QStringLiteral("%1 pick %2 swapped for %3 lying on it").arg(name(), was, other);
    m_c.setPicked(m_picks, SketchController::PickedLook::Selection);
    m_c.setHover(other);
    prompt();
    return true;
  }

  // What entityAt() of the sketch finds, but where that is a point a
  // derived offset computes which the constraint cannot hold, and a point
  // of the sketch lies at the same place (a line's end held on the end of
  // an ellipse's offset): that point (mitcad#6428, GitHub
  // mitcad/Mitcad#1896). The offset's point came first there, and Symmetry
  // and Midpoint on three points were refused. Alone, the offset's point
  // stays the pick, and the model says why it is not held. The first pick
  // found again stays it, and is refused as picked already (mitcad#6424).
  QString pickedAt(const QPointF& screen, unsigned filter) const {
    const QString picked = m_c.entityAt(screen, filter);
    const PointData* computed = m_c.model().point(picked);
    const bool offsetPicked =
        !m_picks.isEmpty() && m_picks.first() != picked && madeByDerivedOffset(view(), m_picks.first());
    if (computed == nullptr || !computed->derived || takesOffsetPoint(m_type, offsetPicked)) {
      return picked;
    }
    return ownPickAt(m_c, view(), *computed, screen, filter);
  }

  // What entityAt() finds but the control polygon segments. A spline's
  // handle tip first (mitcad#3619), but what lies under it where that is a
  // pick now and either the handle is none or the pointer is off the grip as
  // drawn (mitcad#6707): next to a spline's end the tip is a few pixels from
  // the curve, and a click on the curve takes the curve. Where the
  // constraint takes the tip as a point (takesTip), a point as near the
  // pointer: of a tip and a point at one place the first click takes the
  // point and the next one the tip.
  QString entityWithoutSegments(const QPointF& screen) const {
    const QString handle = takesHandles(m_type) ? m_c.handleAt(screen) : QString();
    const QString under = entityUnderHandles(screen);
    if (handle.isEmpty()) {
      return under;
    }
    const bool underFits = !under.isEmpty() && pickRefusal(m_picks, under).isEmpty();
    if (!pickRefusal(m_picks, handle).isEmpty()) {
      return underFits ? under : handle;
    }
    if (!underFits) {
      return handle;
    }
    const auto away = [this, &screen](const QString& id) {
      const QPointF at = m_c.toScreen(view().pointAt(id).value_or(V2{}));
      return std::hypot(at.x() - screen.x(), at.y() - screen.y());
    };
    if (takesTip(m_type, m_picks) && isPoint(view(), under)) {
      constexpr double kSameSpotPixels = 0.5;
      return away(under) <= away(handle) + kSameSpotPixels ? under : handle;
    }
    // The grip with its outline.
    constexpr double kOutlinePixels = 1.0;
    return away(handle) <= SketchController::kHandleGripPixels + kOutlinePixels ? handle : under;
  }

  QString entityUnderHandles(const QPointF& screen) const {
    // The sketch's own point where an offset computes one too (mitcad#6424);
    // not for Coincident, which decides when its picks are complete
    // (coincidentPicks), nor for Tangent (takesOffsetPoint, mitcad#6428).
    const unsigned own = takesOffsetPoint(m_type, false) ? 0u : unsigned{PickOwnPoints};
    if (m_type == QStringLiteral("fix")) {
      return pickedAt(screen, PickAll | own);
    }
    m_c.bodyGeometry(takesOutOfPlane(m_type));
    const unsigned filter = PickAll | PickBody | PickAxes | own;
    if (!takesMidpoints(m_type)) {
      return pickedAt(screen, filter);
    }
    // The midpoints of lines and arcs where it takes them (mitcad#3356).
    const QString picked = pickedAt(screen, filter | PickMidpoints);
    const QString curve = view().midpointCurve(picked);
    if (curve.isEmpty()) {
      return picked;
    }
    // The pointer at a curve's middle is on the curve too (mitcad#3403): the
    // curve is picked where the constraint takes it and not its midpoint
    // there, or where it alone completes the constraint (a line picked first
    // with Horizontal/Vertical constrains the line, as before mitcad#3356);
    // else its midpoint.
    if (m_c.entityAt(screen, filter) == curve && curveBeforeMidpoint(curve, picked)) {
      return curve;
    }
    return picked;
  }

  // Whether `curve` rather than its midpoint `midpoint`, both under the
  // pointer, is the next pick (mitcad#3403): the constraint takes the curve
  // and not the midpoint there, or the curve completes it on its own
  // (middlePicksCurve), but not in Coincident, whose pick at the middle is
  // the midpoint also after a point or a midpoint (mitcad#4629, GitHub
  // mitcad/Mitcad#1605).
  bool curveBeforeMidpoint(const QString& curve, const QString& midpoint) const {
    if (!pickRefusal(m_picks, curve).isEmpty()) {
      return false;
    }
    if (!pickRefusal(m_picks, midpoint).isEmpty()) {
      return true;
    }
    const QStringList withCurve = QStringList(m_picks) << curve;
    return middlePicksCurve(m_type, static_cast<int>(withCurve.size()) >= needed(m_type, withCurve, view()));
  }

  // Why `entity` cannot be the next pick after `picks` (refusal()), or a
  // body edge seen end on for Collinear (mitcad#3237); empty when it can.
  QString pickRefusal(const QStringList& picks, const QString& entity) const {
    const QString endOn = endOnRefusal(m_c, m_type, entity);
    return endOn.isEmpty() ? refusal(m_type, picks, entity, view()) : endOn;
  }

  // The sketch with the body items in its plane and its axes and origin as
  // the fixed entities they stand for (constraintView), as long as neither
  // changed.
  const SketchModel& view() const {
    const std::pair<int, int> key{m_c.modelRevision(), m_c.bodyGeometryShown().revision()};
    if (key != m_viewKey) {
      m_view = constraintView(m_c);
      m_viewKey = key;
    }
    return m_view;
  }

  void prompt(const QString& added = QString()) const {
    // A line's or arc's midpoint counts as a point (mitcad#3356), and so
    // does the tip of a spline handle (mitcad#6707).
    const QString what = m_type == QStringLiteral("coincident")
                             ? QObject::tr("a point, midpoint or spline handle's tip and another of these or a "
                                           "curve; two curve ends become one point")
                         // A Fit Point Spline's handle too (mitcad#3619).
                         : m_type == QStringLiteral("horizontal_vertical") && m_picks.size() == 1
                             ? QObject::tr("a second point or midpoint, or a spline handle's tip")
                         : m_type == QStringLiteral("horizontal_vertical")
                             ? QObject::tr("a line or a spline handle, or two points or midpoints")
                         // Two lines or arcs join their midpoints (mitcad#4629).
                         // Or three points, the last held at the middle
                         // (mitcad#5711).
                         : m_type == QStringLiteral("midpoint") && m_picks.size() == 2 &&
                                 needed(m_type, m_picks, view()) == 3
                             ? QObject::tr("the point to hold at the middle of the two")
                         : m_type == QStringLiteral("midpoint")
                             ? QObject::tr("a point and a line or arc, two lines or arcs, or three points")
                         // A line mirrors, a point is a center (mitcad#3394).
                         : m_type == QStringLiteral("symmetric")
                             ? (m_picks.size() >= 2 ? QObject::tr("a line to mirror about or a point as the center")
                                                    : QObject::tr("two entities, then a line or a center point"))
                         : m_type == QStringLiteral("fix")          ? QObject::tr("an entity")
                         : m_type == QStringLiteral("equal")
                             ? QObject::tr("two lines, two circles or arcs, or a spline handle and a line or "
                                           "another handle")
                         : m_type == QStringLiteral("concentric")   ? QObject::tr("two circles or arcs")
                         : m_type == QStringLiteral("perpendicular")
                             ? QObject::tr("two lines, a line and a circle, arc or spline, two circles or arcs, "
                                           "or a spline handle and a line or another handle")
                         : m_type == QStringLiteral("parallel")
                             ? QObject::tr("two lines, or a spline handle and a line or another handle")
                         // A curve's end point and a curve too (mitcad#5277).
                         : m_type == QStringLiteral("tangent")
                             ? QObject::tr("two curves, or a curve's end point and a curve; pick each near the end "
                                           "where it should be tangent; or a spline handle and a circle or arc")
                         : m_type == QStringLiteral("smooth")
                             ? QObject::tr("two curves; pick each near the end where it should be tangent")
                         // A straight body edge out of the plane too (mitcad#3237).
                         : m_type == QStringLiteral("collinear")
                             ? QObject::tr("two lines, a line and a straight body edge, or a spline handle and a "
                                           "line or another handle")
                             : QObject::tr("two lines");
    const QString pick = QObject::tr("%1: pick %2 (%3 picked).").arg(name(), what).arg(m_picks.size());
    // What the last click added, before the prompt for the next one
    // (mitcad#4629): Midpoint on two lines or arcs joined their midpoints.
    m_c.hint(added.isEmpty() ? pick : QStringLiteral("%1 %2").arg(added, pick));
  }

  QString m_type;
  // The selection when the tool was made, taken by start() (mitcad#865).
  Selection m_selection;
  // That selection while its items are the first picks, given back when
  // the constraint is added (mitcad#3232).
  Selection m_retained;
  // A constraint started from the selection was added: the tool ends at
  // the release (mitcad#3232).
  bool m_finished = false;
  // The error of a refused selection or click is shown (showRefused()).
  bool m_refusedShown = false;
  QStringList m_picks;
  // Where each pick was clicked: a tangent's end (mitcad#783). None for the
  // picks the selection gave.
  std::vector<V2> m_clicks;
  // The end the constraint would use, shown while picking (mitcad#783).
  QString m_end;
  // Horizontal/Vertical's direction with the hovered pick (mitcad#2184),
  // and the picks and sketch revision it was asked for.
  QString m_direction;
  QString m_directionKey;
  mutable SketchModel m_view;
  mutable std::pair<int, int> m_viewKey{-1, -1};
};

} // namespace

QString constraintName(const QString& type) {
  // On a spline's tangent handle or a control polygon segment, by the
  // constraint it is (mitcad#6573): the model's type is no name.
  for (const QString& on : {QStringLiteral("handle_"), QStringLiteral("segment_")}) {
    if (type.startsWith(on)) {
      return constraintName(type.mid(on.size()));
    }
  }
  if (type == QStringLiteral("coincident")) {
    return QObject::tr("Coincident");
  }
  if (type == QStringLiteral("horizontal_vertical")) {
    return QObject::tr("Horizontal/Vertical");
  }
  if (type == QStringLiteral("parallel")) {
    return QObject::tr("Parallel");
  }
  if (type == QStringLiteral("perpendicular")) {
    return QObject::tr("Perpendicular");
  }
  if (type == QStringLiteral("tangent")) {
    return QObject::tr("Tangent");
  }
  if (type == QStringLiteral("equal")) {
    return QObject::tr("Equal");
  }
  if (type == QStringLiteral("concentric")) {
    return QObject::tr("Concentric");
  }
  if (type == QStringLiteral("collinear")) {
    return QObject::tr("Collinear");
  }
  if (type == QStringLiteral("midpoint")) {
    return QObject::tr("Midpoint");
  }
  if (type == QStringLiteral("symmetric")) {
    return QObject::tr("Symmetry");
  }
  if (type == QStringLiteral("smooth")) {
    return QObject::tr("Curvature");
  }
  if (type == QStringLiteral("fix")) {
    return QObject::tr("Fix/Unfix");
  }
  // Types the model names (a constraint a new one replaced, mitcad#287).
  if (type == QStringLiteral("horizontal") || type == QStringLiteral("horizontal_points")) {
    return QObject::tr("Horizontal");
  }
  if (type == QStringLiteral("vertical") || type == QStringLiteral("vertical_points")) {
    return QObject::tr("Vertical");
  }
  if (type == QStringLiteral("equal_spacing")) {
    return QObject::tr("Equal Spacing");
  }
  return type;
}

bool constrainSelection(SketchController& c, const QString& type) {
  // The same constraint again on the selection it kept (mitcad#3232): as
  // before the selection was kept, when the constraint had cleared it, the
  // tool starts with no picks for the next ones. A selection made before
  // the command, or kept by another constraint, is taken as before.
  if (c.isKeptConstraintSelection(type, c.host().selection())) {
    c.keepConstraintSelection(QString(), Selection());
    c.host().setSelection({});
    qDebug().noquote() << QStringLiteral("%1 again on the selection it kept: the tool starts with no picks")
                              .arg(constraintName(type));
    return false;
  }
  // The sketch's axes and origin selected (mitcad#899): as the entities
  // the sketch has for them, else as their picks, which applyEach makes in
  // the constraint's step; body edges and vertices in the sketch plane
  // (mitcad#1782), for Collinear also straight edges out of it
  // (mitcad#3237), which applyEach projects in it. Fix/Unfix leaves both
  // out. A body item it cannot take: the tool starts and says why.
  bool outside = false;
  const QStringList picks = constraintSelectionPicks(c, c.host().selection(), type, outside);
  if (picks.isEmpty() || outside) {
    return false;
  }
  // Decided on the sketch with those picks as the fixed entities they
  // stand for, as the tool does.
  const SketchModel view = constraintView(c);
  const QVector<QStringList> sets = selectionSets(type, picks, view);
  if (sets.isEmpty()) {
    return false;
  }
  // Three points for Midpoint (mitcad#5711): the middle one held there.
  const bool middle = sets.size() == 1 && middleOfPoints(type, sets.first(), view);
  const bool done = sets.size() == 1 ? apply(c, type, sets.first()) : applyEach(c, type, sets);
  if (done && middle) {
    qDebug().noquote() << QStringLiteral("Midpoint held %1 at the middle of %2 and %3")
                              .arg(sets.first()[2], sets.first()[0], sets.first()[1]);
    c.hint(middleOfPointsAdded());
  }
  if (done && !keepSelectionAfterConstraint()) {
    // Keep Selection off (mitcad#4537, GitHub mitcad/Mitcad#1543): the
    // selection is cleared once the constraint is added, so the next click
    // starts a new one; nothing is kept for the same constraint again.
    c.keepConstraintSelection(QString(), Selection());
    c.host().setSelection({});
    qDebug().noquote() << QStringLiteral("%1 added: the selection is cleared (Keep selection off)")
                              .arg(constraintName(type));
  } else if (done) {
    // The selection stays for the next constraint or Construction
    // (mitcad#3232, GitHub mitcad/Mitcad#844), in its order, a merged point
    // as the kept one once (applyEach); Esc or a click on empty space
    // clears it.
    const Selection kept = existingSelection(c, c.host().selection());
    if (kept != c.host().selection()) {
      c.host().setSelection(kept);
    }
    c.keepConstraintSelection(type, kept);
  }
  return true;
}

std::unique_ptr<SketchTool> trimTool(SketchController& c) { return std::make_unique<TrimTool>(c, ClickMode::Trim); }

std::unique_ptr<SketchTool> extendTool(SketchController& c) { return std::make_unique<TrimTool>(c, ClickMode::Extend); }

std::unique_ptr<SketchTool> breakTool(SketchController& c) { return std::make_unique<TrimTool>(c, ClickMode::Break); }

std::unique_ptr<SketchTool> splitTool(SketchController& c) { return std::make_unique<TrimTool>(c, ClickMode::Split); }

std::unique_ptr<SketchTool> dimensionTool(SketchController& c) { return std::make_unique<DimensionTool>(c); }

std::unique_ptr<SketchTool> constraintTool(SketchController& c, const QString& type) {
  return std::make_unique<ConstraintTool>(c, type);
}

} // namespace mitcad::sketch
