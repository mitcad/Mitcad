// SPDX-License-Identifier: MIT
#pragma once

#include <QColor>
#include <QIcon>
#include <QRectF>
#include <QString>

#include "framework/NoticeLevel.hpp"

class QPainter;

namespace mitcad {

// How a feature's build state is shown (mitcad#961): its timeline cell's
// fill, rings and status badge, and the selection card's line. A failed
// feature must be told from the others in every state of its cell, by shape
// as well as by colour.
enum class FeatureState { Ok, Warning, Failed };

// The state from the model's status text: `error` failed, `warning`
// succeeded with warnings, anything else ok.
FeatureState featureState(const QString& status);

// The state's level (mitcad#1040): failed an error, a warning a warning;
// an ok feature none (Hint).
NoticeLevel featureStateLevel(FeatureState state);

namespace timeline {

// What a timeline cell shows. A folded group's cell has the worst state of
// its features.
struct CellState {
  FeatureState state = FeatureState::Ok;
  // An import note (mitcad#170), information since mitcad#1040: the
  // information badge, no status ring.
  bool noted = false;
  // A warning the user acknowledged (mitcad#1935): shown as ok, no ring
  // and no badge; told in the tooltip and the log only.
  bool acknowledged = false;
  bool selected = false;
  bool found = false;      // a match of the search (mitcad#179)
  // The feature that made something selected in the view (mitcad#1704):
  // the owner's mark, a dashed ring of the selection's colour.
  bool marked = false;
  bool hovered = false;
  bool rolledBack = false; // after the marker or suppressed: the icon dimmed, the badge not
};

// The strip's colours for the cells (TimelineWidget's stripColors).
struct CellColors {
  QColor errorFill, errorBorder, warningFill, warningBorder;
  QColor selectedFill, selectedBorder, hoverFill, found;
  QColor hoverRing; // outside the status ring of a failed or warned cell the pointer is on
  QColor halo;      // around the status badge: the strip's background
};

// What a cell is painted with: its fill, the status ring (the red or
// yellow border, or an import note's), the outer ring of the selection or
// a search match (or, faint, the pointer's on a failed or warned cell)
// drawn outside the status ring, and the status badge.
// An invalid colour: none.
struct CellLook {
  QColor fill;
  QColor statusRing;
  QColor outerRing;
  // The outer ring dashed: the owner's mark (mitcad#1704), not the
  // selection's ring.
  bool outerDashed = false;
  bool badge = false;
  // The badge's level: error, warning or information (mitcad#1040).
  NoticeLevel badgeLevel = NoticeLevel::Hint;
};

CellLook cellLook(const CellState& state, const CellColors& colors);

// The cell's fill and rings, under its icon. `bounds` is the cell's whole
// rectangle: with an outer ring, that ring is on its edge and the status
// ring just inside it; else the status ring is on the edge.
void paintCellFrame(QPainter& painter, const QRectF& bounds, const CellLook& look);

// Where the status badge is: over the top right corner of the cell (the
// fx badge of mitcad#809 is at the bottom right).
QRectF statusBadgeRect(const QRectF& bounds);

// The status badge over the icon, at full opacity: a red circle with a
// white "!" for a failed feature, an amber triangle with a dark "!" for a
// warning, each in a ring of `halo` that keeps it apart from the cell.
// Nothing for an ok one.
void paintStatusBadge(QPainter& painter, const QRectF& bounds, FeatureState state, const QColor& halo);

// The cell's badge of `level` (CellLook::badgeLevel) at the same place: the
// state's badges above, or the information badge (a blue circle with a
// white "i") of an import note (mitcad#1040).
void paintCellBadge(QPainter& painter, const QRectF& bounds, NoticeLevel level, const QColor& halo);

// For the log and the tests: "failed, selected, status ring, outer ring,
// badge" (the state, then what was painted).
QString describeCell(const CellState& state, const CellLook& look);

} // namespace timeline

// The failures' and warnings' buttons (mitcad#961) are badges of a colour of
// their own on every theme and background: red with white text, amber with
// dark text (at least 4.5:1), as capsules. Their fill, text colour and
// style sheet, for a failed or a warned state.
QColor issueBadgeColor(FeatureState state);
QColor issueBadgeTextColor(FeatureState state);
QString issueBadgeStyle(FeatureState state);

// The badge as an icon on those buttons: the red circle or the amber
// triangle in a halo of the button's text colour; empty for an ok feature.
QIcon featureStateIcon(FeatureState state);

// The selection card's line of a failed feature, the error's icon and
// `Failed: <error>` in the error colour, or of one with a warning, the
// warning's icon and `Warning: <message>` in the warning colour (rich text,
// mitcad#1040); empty for any other.
QString featureStatusLine(const QString& status, const QString& message, const QColor& errorColor,
                          const QColor& warningColor);

// Where Auto Fix is (mitcad#1677): the line a warned feature's tooltip (its
// timeline cell, its Browser row) ends with when Auto Fix can fix `fixable`
// of its warnings (the timeline's `auto_fix`), and the line the warnings
// badge's tooltip ends with when it can fix `fixable` of the badge's
// warnings. Plain text; empty when `fixable` is 0.
QString autoFixHint(int fixable);
QString autoFixBadgeHint(int fixable);

// A warning the user acknowledged (mitcad#1935), as a feature's tooltip
// (its timeline cell, its Browser row, a search result) tells it: marked
// acknowledged, without the warning's word. Plain text.
QString acknowledgedWarningText(const QString& message);
// Its entry in the warnings badge's menu: what a click does, the feature and
// the warning ("Show Warning Again: Fillet1: …", mitcad#7264).
QString showWarningAgainText(const QString& feature, const QString& message);

} // namespace mitcad
