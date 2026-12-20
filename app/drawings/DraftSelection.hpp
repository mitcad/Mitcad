// SPDX-License-Identifier: MIT
#pragma once

// 2D drafting selection and grips in the view (mitcad#4739, app/COMMANDS.md
// "2D drafting: selection and grips"): the model's `drafting_select`
// commands a click, a drag's window and Tab make, the `drafting_selection`
// answer read (how many are selected, their grips, the highlight of those
// the view shows) and painted over the drawing area, and the preference of
// the click rule.
//
// The click rule (docs/ui-conventions.md "Drafting selection"): MitCad's by
// default, a click replacing the selection and Ctrl or Shift + click
// adding or taking out, as in the 3D view; with Preferences › Display ›
// Classic drafting selection, the established drafting rule: a click adds,
// Shift + click takes out, Esc clears. At a command's selection prompt
// every click and window adds (Shift takes out) whatever the rule.

#include <functional>
#include <optional>

#include <QColor>
#include <QJsonObject>
#include <QPointF>
#include <QRectF>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QtCore/qnamespace.h>

#include "DraftingTiles.hpp"

class QPainter;

namespace mitcad::drawings {

// Preferences › Display › Classic drafting selection (the setting
// "drafting/classicSelection"), off by default. Read at each click, so
// that every open drawing follows a change at once.
bool classicDraftSelection();
// Saves it; true when the saved value changed.
bool saveClassicDraftSelection(bool on);
// The rule's id in `drafting_select`: "classic" or "mitcad".
QString draftSelectionRuleId(bool classic);

// A grip of a selected entity: its entity's handle, where it lies (the
// space's units) and its kind (`end`, `mid`, `center`, `quadrant`,
// `vertex`, `control`, `insertion`; `dynamic` for a dynamic block
// reference's own, mitcad#5230). A dynamic grip has a shape (`square`,
// `arrow_pair`, `circle`, `arrow`, `triangle`) and, for an arrow, where it
// points (a unit vector of the space; none: zero).
struct DraftGrip {
  QString handle;
  QPointF at;
  QString kind;
  QString shape;
  QPointF direction;
};

// What `drafting_selection` answered.
struct DraftSelectionState {
  int count = 0;
  QStringList handles;
  int previous = 0;
  // A command asks for a selection on the space.
  bool selecting = false;
  // None when more entities are selected than grips are shown for.
  QVector<DraftGrip> grips;
  // The selected entities the window shows, as one tile of one pen.
  DraftingTile highlight;
  int drawn = 0;
  bool more = false;

  static DraftSelectionState fromAnswer(const QJsonObject& answer);
};

// The grip nearest `at` within `reach` (the space's units); none when no
// grip is that near.
std::optional<int> draftGripNear(const QVector<DraftGrip>& grips, const QPointF& at, double reach);

// A drag from `from` to `to` (the space's units): "window" from left to
// right (what lies inside), "crossing" from right to left (also what it
// touches).
QString draftWindowKind(const QPointF& from, const QPointF& to);

// The space a selection is of: a drawing's model space, or a sheet's paper
// space.
struct DraftSelectSpace {
  QString drawing;
  std::optional<int> sheet;
};

// `drafting_select` for a click at `at` within `tolerance` (the space's
// units), the `cycle`-th of the entities under it (`replacing` the one the
// last click took, for Tab), with the keys held and the rule.
QJsonObject draftSelectClickCommand(const DraftSelectSpace& space, const QPointF& at, double tolerance, int cycle,
                                    const QString& replacing, Qt::KeyboardModifiers modifiers, bool classic);
// `drafting_select` for a drag's window from `from` to `to`, its kind by
// the drag's direction.
QJsonObject draftSelectWindowCommand(const DraftSelectSpace& space, const QPointF& from, const QPointF& to,
                                     Qt::KeyboardModifiers modifiers, bool classic);
// `drafting_selection` with the highlight of `window` at `pixel`.
QJsonObject draftSelectionQuery(const DraftSelectSpace& space, const QRectF& window, double pixel);

// Paints the selection over the drawing area: the highlight in `select`
// (its lines a little wider than the ink), each grip a filled square of
// kGripPixels in `select`, the grip under the pointer (`hot`) in `hover`.
// A dynamic grip is drawn in its shape within the same square: two arrows
// pointing apart along its direction, one arrow along it, a triangle
// pointing down, a circle.
// `toWidget` maps the space's points to the painter's.
constexpr double kGripPixels = 7.0;
void paintDraftSelection(QPainter& painter, const DraftSelectionState& state,
                         const std::function<QPointF(const QPointF&)>& toWidget, const QColor& select,
                         const QColor& hover, std::optional<int> hot);

} // namespace mitcad::drawings
