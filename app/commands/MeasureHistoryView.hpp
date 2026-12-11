// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <utility>

#include <QCoreApplication>
#include <QStringList>
#include <QWidget>

class QAction;
class QCheckBox;
class QListWidget;
class QListWidgetItem;
class QMenu;
class QPushButton;
class QToolButton;

namespace mitcad {

class MeasureHistory;

// The Measure panel's section under its result (mitcad#648, mitcad#1010;
// app/COMMANDS.md "Measure's panel" and "Measure's history"):
//
//   - Show Δx Δy Δz in the View (mitcad#3551), a check kept in the local
//     settings: the components' lines and callouts of Measure's readout
//     over the view ("Measure Show Δx Δy Δz in the View on|off");
//
//   - Also show in inches (in an imperial design: Also show in
//     millimeters; mitcad#4288), a check under it kept in the local
//     settings, off until turned on: each length, area and volume of the
//     panel, the view's readout and the history also in the other unit,
//     "25.4 mm (1.000 in)" ("Measure Also show in other unit on|off");
//
//   - the history, folded when the panel opens: its header "History (n)"
//     unfolds it, its ⋯ menu has Copy All and Clear; one line a row,
//     newest first, in a list of limited height that scrolls. A click on a
//     row shows it again; its context menu has Show and Copy. A row whose
//     geometry is gone is grey and its tooltip says so.
//
// What kept a measurement as an annotation (Keep as Dimension, Annotate ▾)
// is the Make tab's Annotate group since mitcad#1049: Measure measures.
//
// Logged for the UI tests: the rows whenever they change ("Measure
// history: 3 rows", "Measure history row 3: <picked>: <values>"), the
// places of the controls and the rows with the panel's ("Measure history
// at x,y", "Measure history row 3 at x,y"), whether a control's
// text is clipped ("Measure controls: none clipped"), the clicks and the
// menus' entries ("Context menu: Copy All | Clear").
class MeasureHistoryView : public QWidget {
  Q_DECLARE_TR_FUNCTIONS(mitcad::MeasureHistoryView)

public:
  struct Actions {
    std::function<void(int number)> show; // a row clicked, or its Show
    std::function<void()> clear;          // Clear chosen
    // Show Δx Δy Δz in the View turned on or off (mitcad#3551; the setting
    // is saved already).
    std::function<void(bool shown)> componentsShown;
    // Also show in inches|millimeters turned on or off (mitcad#4288; the
    // setting is saved already): Measure measures again.
    std::function<void(bool shown)> otherUnitShown;
  };

  explicit MeasureHistoryView(const MeasureHistory& history, QWidget* parent = nullptr);
  void setActions(Actions actions) { m_actions = std::move(actions); }
  // The design's length unit ("mm", "in", ...): the other unit's check says
  // "Also show in inches" in a metric design, "Also show in millimeters" in
  // an imperial one (mitcad#4288, otherLengthUnit).
  void setLengthUnit(const QString& unit);
  // The rows again from the history; logs them, and their places once laid
  // out.
  void refresh();
  // The controls' and the rows' places in the main window's coordinates
  // ("Measure history row 3 at x,y", "… out of sight" folded or scrolled
  // away), and whether a control's text is clipped.
  QStringList places() const;

private:
  void copyRow(int number);
  void copyAll();
  void logPlaces();
  void setOpen(bool open);
  void historyMenu();
  void rowMenu(QListWidgetItem* item, const QPoint& global);
  // The list as high as its rows up to a limit. Each row at least a line
  // of text high: a list not shown yet (Windows session 0) gave smaller
  // size hints, and only one row was in sight.
  void fitHeight();

  const MeasureHistory& m_history;
  Actions m_actions;
  QCheckBox* m_components = nullptr; // Show Δx Δy Δz in the View (mitcad#3551)
  QCheckBox* m_otherUnit = nullptr;  // Also show in inches|millimeters (mitcad#4288)
  QToolButton* m_toggle = nullptr; // "History (n)": folds the history
  QToolButton* m_more = nullptr;   // ⋯: Copy All, Clear
  QListWidget* m_list = nullptr;
  bool m_open = false; // the history unfolded
  QStringList m_logged; // the places logged last
};

} // namespace mitcad
