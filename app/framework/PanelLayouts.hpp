// SPDX-License-Identifier: MIT
#pragma once

// Captured panel layouts of the Docked layout and the designs' own
// arrangements (mitcad#3634, GitHub mitcad/Mitcad#1232; app/COMMANDS.md
// "Panel layouts and design tags").
//
// Preferences › Display › Panel layouts captures the arrangement of the
// docks of the design worked in (framework/DockState.hpp's KeptDockState:
// each dock's area, size, docked or floating, shown or hidden, and each
// floating dock's frame and screen) under a name; the list keeps several,
// in the user's order, one of them the default (the first one captured
// becomes it). New designs start with the default; a saved design closed
// with an arrangement other than the default's keeps its own, which it
// opens with again before the default. With no default the Docked layout's
// own behavior stands (the arrangement kept at the last quit, framework/
// DockState.hpp). A design's own arrangement is a copy, not a reference to
// a capture: renaming or removing a capture leaves it usable.
//
// Kept in this computer's settings (never in Export Settings: they name its
// screens and files):
//   panelLayouts/order          the captures' ids in the list's order
//   panelLayouts/default        the default capture's id, or none
//   panelLayouts/<id>/name      a capture's name
//   panelLayouts/<id>/shapes    its docks' shapes (DockShapes, below)
//   panelLayouts/<id>/state ... the arrangement as DockState keeps it
//   designPanelLayouts/<key>/path, shapes, state ... a saved design's own
//                               arrangement, by designSettingsKey (DesignTags)

#include "framework/DockState.hpp"

#include <QHash>
#include <QList>
#include <QRect>
#include <QString>
#include <QStringList>

class QMainWindow;
class QSettings;

namespace mitcad {

// What tells two arrangements apart for the user: each dock's area
// ("left", "right", "top", "bottom" or "floating"), its place among the
// shown docks of its area (from 0; -1 for a hidden one), whether it is
// shown, its depth into the window (a left or right dock's width, a top or
// bottom dock's height) and a floating dock's frame. The split of a
// column between its docks is not compared: it follows the window's height.
struct DockShape {
  QString area;
  int order = -1;
  bool shown = false;
  int depth = 0;
  QRect frame;
};
using DockShapes = QHash<QString, DockShape>;

// The shapes of `window`'s docks (its direct children with an object
// name), but for `leftOut`; `shownOutside` count as shown although hidden
// now (hidden by the Start page, a drawing, another tab shown).
DockShapes dockShapesOf(const QMainWindow& window, const QStringList& leftOut, const QStringList& shownOutside);
// Whether two arrangements look the same: every dock both name at the same
// area and place, shown alike, as deep and floating at the same frame
// within `tolerance` pixels. Docks only one of them names are passed over.
bool sameDockShapes(const DockShapes& a, const DockShapes& b, int tolerance = 8);
// As the settings keep them: one line per dock,
// "<dock>|<area>|<order>|<shown 0/1>|<depth>|<x>,<y>,<w>,<h>"; lines that
// do not read are passed over.
QStringList dockShapesText(const DockShapes& shapes);
DockShapes dockShapesFromText(const QStringList& lines);

// Whether a floating panel's frame lies under one of `over` (the active
// design's floating panels' frames): they share at least a tenth of the
// smaller one's area, not only an edge or a corner.
bool floatingFrameCovered(const QRect& frame, const QList<QRect>& over);

// Where a dock goes that is shown again while no page (the Start page,
// Render, a drawing) keeps it hidden (MainWindow::showDocksAgain,
// mitcad#4494): a floating one under the active design's floating panels
// stays covered, a floating one of a design whose tab is not shown waits
// for its tab, as its Browser and Command windows do; the rest is shown.
enum class DockShownAgain { Shown, Covered, WithTab };
DockShownAgain dockShownAgain(bool floating, bool covered, bool tabShown);

struct PanelLayout {
  QString id;
  QString name;
  KeptDockState kept;
  DockShapes shapes;
  bool valid() const { return !id.isEmpty() && kept.valid(); }
};

// The captures in the list's order (those that do not read are left out),
// one by its id (invalid for none), and the default's id (empty for none or
// for an id that names no capture).
QList<PanelLayout> savedPanelLayouts(const QSettings& settings);
PanelLayout savedPanelLayout(const QSettings& settings, const QString& id);
QString defaultPanelLayoutId(const QSettings& settings);
// The default capture, invalid for none.
PanelLayout defaultPanelLayout(const QSettings& settings);

// A new capture at the end of the list, its id returned; the default when
// no capture is. Its name is `name` trimmed, made unique in the list
// ("Second screen 2"); "Panel layout" when empty.
QString addPanelLayout(QSettings& settings, const QString& name, const KeptDockState& kept,
                       const DockShapes& shapes);
// The name made unique among the captures but `except`'s.
QString uniquePanelLayoutName(const QSettings& settings, const QString& name, const QString& except = {});
// Each false when `id` names no capture (or the name is empty after
// trimming, or the move goes past an end).
bool renamePanelLayout(QSettings& settings, const QString& id, const QString& name);
// The default removed leaves no default: new designs take the Docked
// layout's own behavior until another is chosen.
bool removePanelLayout(QSettings& settings, const QString& id);
bool movePanelLayout(QSettings& settings, const QString& id, int delta);
// An empty id: no default.
bool setDefaultPanelLayout(QSettings& settings, const QString& id);
// "'Second screen' (default) | 'Wide'" for the logs; "none" for none.
QString panelLayoutsDescription(const QSettings& settings);

// A saved design's own arrangement by its file's path (invalid for none or
// an empty path), kept and forgotten.
struct DesignPanelLayout {
  KeptDockState kept;
  DockShapes shapes;
  bool valid() const { return kept.valid(); }
};
DesignPanelLayout savedDesignPanelLayout(const QSettings& settings, const QString& path);
void saveDesignPanelLayout(QSettings& settings, const QString& path, const KeptDockState& kept,
                           const DockShapes& shapes);
void forgetDesignPanelLayout(QSettings& settings, const QString& path);

} // namespace mitcad
