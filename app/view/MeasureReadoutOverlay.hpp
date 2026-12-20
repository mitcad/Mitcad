// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <functional>
#include <optional>
#include <vector>

#include <QHash>
#include <QPointF>
#include <QPolygonF>
#include <QRectF>
#include <QString>
#include <QWidget>

#include "../framework/MeasureReadout.hpp"

namespace mitcad {

class OcctViewer;

// What Measure's readout tells the panel (OcctViewer::setMeasureReadout):
// the panel row key of a line or callout row the pointer came over (empty:
// it left).
struct MeasureReadoutActions {
  std::function<void(const QString& key)> hovered;
  // Whether a callout row offers Make Parameter… beside Copy (mitcad#4708:
  // its panel row has a parameter, and Measure runs on its own), and what
  // choosing it does; either unset: Copy alone.
  std::function<bool(const QString& key)> offersParameter;
  std::function<void(const QString& key)> makeParameter;
};

// Show Δx Δy Δz in the View (mitcad#3551, the check in Measure's panel): on
// unless the user turned it off, kept in the local settings
// ("measure/show_components") across Measure's runs and the app's starts.
bool measureComponentsSetting();
void setMeasureComponentsSetting(bool shown);

// Measure's live readout over the view (mitcad#3551, framework/MeasureReadout.hpp,
// app/COMMANDS.md "Measure's readout in the view"): the components' lines
// with a thin halo over the bodies, the marks "1" and "2", and the callouts
// on their leaders, facing the screen at the app font's size whatever the
// zoom. A child of the view as large as it, under the view's own buttons
// and cards, as the annotations' overlay is (view/MeasurementOverlay); a
// picture of the view with its widgets (screenshots, Capture and Annotate)
// has it. It lets the mouse through itself and watches the view's: the
// pointer over a line or a callout's row hovers it (generous areas; the
// move still reaches the view), a left press on a callout drags it (its
// offset from its anchor kept while the measurement is shown), a right
// press on a row offers Copy, its value as the panel's row copies it, and
// Make Parameter… where its panel row does (mitcad#4708).
// Presses elsewhere reach the view: picking and navigation stay the view's.
//
// Logged for the UI tests: "Measure readout: <n> lines (Δx, …), <m>
// callouts (distance: Minimum distance = 37.417 mm | dx: Δx = 30 mm | …),
// marks 1 and 2" when it changes, "Measure readout callout <key> at x,y"
// (window coordinates) once laid out, then "Measure readout callouts clear
// of the view's controls" or "... over the view's controls: <key>, …"
// (mitcad#5504, OcctViewer::readoutObstacles), then "Measure readout
// anchors and leaders in sight" or "Measure readout anchors or leaders
// covered by: <key>, …" (mitcad#5663, calloutsInTheWay: the callouts over
// another's anchor or across another's leader), "Measure readout hovered: <key>|none",
// "Measure readout callout <key> dragged by dx,dy", "Context menu: Copy"
// and "Measure readout copied <key>: <value>".
class MeasureReadoutOverlay : public QWidget {
public:
  explicit MeasureReadoutOverlay(OcctViewer* viewer);

  // The readout and what it tells; an empty one hides it. A readout of
  // another measurement (its identity) forgets the callouts' places.
  void set(const MeasureReadout& readout, MeasureReadoutActions actions);
  const MeasureReadout& readout() const { return m_readout; }
  // The panel row the pointer is over (empty: none): its line or callout
  // row drawn hovered.
  void setHovered(const QString& key);
  // Show Δx Δy Δz in the View: the components' lines and callouts, and the
  // component rows of a combined callout.
  void setComponentsShown(bool on);
  bool componentsShown() const { return m_componentsShown; }
  // Whether a press at `at` (the view's coordinates) is the readout's: on
  // a callout, which a left press drags and a right press offers Copy on.
  // The view picks nothing there (OcctViewer::isCovered).
  bool takesPress(const QPointF& at) const;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void paintEvent(QPaintEvent* event) override;

private:
  // A callout as drawn: its box, each row's box and its leader.
  struct LaidRow {
    QRectF box;  // the whole row: its tag and its value
    QRectF tag;  // the name's tag
    QRectF value; // the value's field
    std::size_t row = 0;
  };
  struct LaidCallout {
    std::size_t callout = 0;
    QRectF box;
    QPointF anchor;
    bool stacked = false; // each value under its name (a narrow view)
    double tagWidth = 0.0; // the tags' column
    double line = 0.0;     // a row's height
    AlignedBlock block;    // its values on one decimal axis (mitcad#4540)
    std::vector<LaidRow> rows;
  };
  struct LaidLine {
    std::size_t segment = 0;
    QPointF from;
    QPointF to;
  };
  struct Layout {
    std::vector<LaidLine> lines;
    std::vector<LaidCallout> callouts;
    std::optional<QPointF> first;
    std::optional<QPointF> second;
    std::vector<QRectF> keepClear; // the view's controls (mitcad#5504)
    std::vector<QPolygonF> bodies; // the shown bodies' outlines (mitcad#5664)
  };

  bool shown(const MeasureCallout& callout) const;
  bool shown(const MeasureReadoutRow& row) const;
  // Where everything is on the view now; updates the kept places.
  Layout layout();
  // The panel row key under a point (a callout's row, else a line), and
  // the callout there (-1: none); `area`, when given, gets where that hit
  // is taken (view pixels): the row's or the callout's box with its reach,
  // where a tooltip of the row stays (mitcad#4105).
  QString hitAt(const QPointF& at, int* callout, QRectF* area = nullptr) const;
  bool mouse(QEvent* event);
  void hover(const QString& key);
  void copy(const MeasureReadoutRow& row, const QPoint& global);
  void follow();
  void logReadout() const;
  void logPlaces(const Layout& laid);

  OcctViewer* m_viewer;
  MeasureReadout m_readout;
  QString m_identity; // the last measurement shown
  MeasureReadoutActions m_actions;
  bool m_componentsShown = true;
  QString m_hovered; // a panel row key
  QHash<QString, QPointF> m_kept;    // automatic offsets of the callouts
  QHash<QString, QPointF> m_dragged; // the offsets callouts were dragged to
  Layout m_laid;                     // as painted last
  // A press on a callout and its drag.
  int m_pressed = -1;
  QPointF m_pressAt;
  QPointF m_pressOffset;
  bool m_dragging = false;
  bool m_swallowRelease = false;
  bool m_hand = false; // the hand cursor shown over a callout
  QString m_loggedPlaces;
};

} // namespace mitcad
