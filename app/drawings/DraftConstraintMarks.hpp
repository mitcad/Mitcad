// SPDX-License-Identifier: MIT
#pragma once

// What a drafting view draws of a space's constraints (mitcad#4753,
// app/COMMANDS.md "2D drafting: constraints"): the `constraints` of the
// model's `drafting_view` answer for the Model tab and a sheet's paper
// space, drawn over the drawing at a fixed size on the screen as the sketch
// draws its own, never plotted:
// - each geometric constraint's symbol beside each object it holds, the
//   sketch's symbol in the sketch's box, a row per point (Constraint Bar
//   shows and hides them);
// - each dynamic dimensional constraint as a dimension of its objects with
//   its label `name=expression` in the sketch's dimension box (Dynamic
//   Constraint Display shows and hides them);
// - the fully constrained entities in the sketch's fully constrained color;
// - a conflicting constraint (also every one of a group that does not hold
//   on its geometry as drawn) in the error's colors.
// A click on a symbol or a label picks its constraint (Delete deletes it,
// a double-click on a label edits its expression).
//
// Plain Qt: the colors come from the caller (DraftConstraintLook), so that
// the unit test draft_constraint_marks reads the layout without the theme.

#include <functional>
#include <optional>

#include <QColor>
#include <QJsonObject>
#include <QPointF>
#include <QRectF>
#include <QString>
#include <QStringList>
#include <QVector>

class QPainter;

namespace mitcad::drawings {

// A geometric constraint's symbol beside one object: its kind as the model
// names it (`horizontal`, `parallel`, ...), the point it is drawn by, and
// `conflicting`, `redundant` or empty.
struct DraftConstraintSymbol {
  QString constraint;
  QString kind;
  QString entity;
  QPointF at;
  QString state;
};

// What a dynamic dimensional constraint measures: `linear` (from `a` to
// `b` along `angle`), `angular` (about `center` from `start` turning by
// `sweep`, its objects `reach` from it) or `round` (a circle's radius or
// diameter); radians, the space's coordinates.
struct DraftConstraintShape {
  QString type;
  QPointF a;
  QPointF b;
  double angle = 0.0;
  QPointF center;
  double start = 0.0;
  double sweep = 0.0;
  double reach = 0.0;
  double radius = 0.0;
  bool diameter = false;
};

struct DraftConstraintDynamic {
  QString constraint;
  QString kind;
  QString name;
  QString expression;
  // `name=expression`.
  QString text;
  DraftConstraintShape shape;
  std::optional<QPointF> textAt;
  QString state;
};

// An annotational dimensional constraint's label (mitcad#5926): the
// renderer draws the constraint as a dimension; here its label is only
// where it is picked and its value edited (a double-click), the middle of
// the label at `at` (the space's coordinates).
struct DraftConstraintLabel {
  QString constraint;
  QString kind;
  QString name;
  QString expression;
  QPointF at;
};

struct DraftConstraintMarks {
  // Whether the answer had any (a space with constraints).
  bool present = false;
  bool symbolsShown = true;
  bool dynamicShown = true;
  QVector<DraftConstraintSymbol> symbols;
  QVector<DraftConstraintDynamic> dynamic;
  // The fully constrained entities' outlines, the space's coordinates.
  QVector<QVector<QPointF>> fullyConstrained;
  int groups = 0;
  int unmet = 0;
  int fully = 0;
  // The annotational constraints' labels (mitcad#5926).
  QVector<DraftConstraintLabel> labels;
};

// The answer's `constraints` read; none present for an empty object.
DraftConstraintMarks parseDraftConstraintMarks(const QJsonObject& json);

// The colors the marks take: the sketch's roles (the caller's theme), the
// lines of dimensions as on the background drawn on.
struct DraftConstraintLook {
  QColor guide;        // a symbol's frame
  QColor ink;          // a symbol's strokes
  QColor box;          // a symbol's and a label's box
  QColor conflict;     // a conflicting constraint's frame, strokes and lines
  QColor conflictFill; // its box
  QColor inactive;     // a redundant one's frame and strokes
  QColor inactiveFill; // its box
  QColor dimension;    // a dynamic constraint's value
  QColor dimensionLines;
  QColor fixed;    // the fully constrained entities
  QColor selected; // the constraint picked
  QColor hovered;  // the constraint under the pointer
};

// A mark drawn: its constraint and where it lies on the widget.
struct DraftConstraintHit {
  QString constraint;
  QString kind;
  // A dynamic constraint's label (its name and expression), else a
  // symbol.
  bool dynamic = false;
  QString name;
  QString expression;
  QRectF box;
  // An annotational constraint's label (mitcad#5926; `dynamic` too, so
  // that it is picked and edited as a value): drawn by the renderer, not
  // as a mark.
  bool annotational = false;
};

// What the marks drawn are.
struct DraftConstraintPlaced {
  QVector<DraftConstraintHit> hits;
  // What the log says of them (draftConstraintMarksText).
  QString text;
};

// The size of a symbol's box and the gap between two in a row (the
// sketch's, GlyphRows.hpp), and how far a dynamic constraint's line and a
// label stand off what they measure, in pixels.
constexpr double kDraftSymbolSize = 15.0;
constexpr double kDraftSymbolGap = 2.0;
constexpr double kDraftDimensionOffset = 24.0;

// Lays the marks out on the widget (`toWidget` maps the space's
// coordinates to it; those whose point is outside `area` are left out) and
// paints them when `painter` is given, the constraint `selected` and the
// one `hovered` (handles) in their colors. `labelWidth` measures a label's
// text (the painter's font when it is given).
DraftConstraintPlaced placeDraftConstraintMarks(QPainter* painter, const DraftConstraintMarks& marks,
                                                const std::function<QPointF(const QPointF&)>& toWidget,
                                                const QRectF& area, const DraftConstraintLook& look,
                                                const QString& selected, const QString& hovered,
                                                const std::function<double(const QString&)>& labelWidth);

// What the log says of the marks drawn, for the UI tests: "symbols:
// horizontal, parallel; dynamic: d1=80; unmet 0; fully constrained 1",
// "symbols: hidden" and "dynamic: hidden" while hidden; the annotational
// constraints' labels after it, "; annotational: d2=40", when there are
// any (mitcad#5926).
QString draftConstraintMarksText(const DraftConstraintMarks& marks, const QVector<DraftConstraintHit>& hits);

// The mark under a widget point: the last drawn (the topmost) first.
std::optional<DraftConstraintHit> draftConstraintHitAt(const QVector<DraftConstraintHit>& hits, const QPointF& at);

} // namespace mitcad::drawings
