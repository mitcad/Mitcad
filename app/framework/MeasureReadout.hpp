// SPDX-License-Identifier: MIT
#pragma once

// Measure's live readout in the view (mitcad#3551, GitHub mitcad/Mitcad#1200;
// app/COMMANDS.md "Measure's readout in the view"): what Measure draws over
// the view beside its dimension line while its panel is open, made from the
// same numbers and texts as the panel's rows.
//
//   - the signed components of the main distance as a connected path from
//     its first point to its second, along X, then Y, then Z, each segment
//     in its axis' color (AxisX, AxisY, AxisZ); a component under
//     kComponentTolerance is left out;
//   - the marks "1" and "2" at the distance's first and second point;
//   - callouts: a name tag and a value for each shown segment and the main
//     distance on a thin leader to the segment's middle, one for the Axis
//     distance at its dashed segment's middle (mitcad#5213), and one for
//     each pick at its click ("pick1", "pick2"; mitcad#5213: the first
//     pick's stays after the second).
//
// Plain Qt Core and OCCT's points, without the view: InspectCommands
// builds it, view/MeasureReadoutOverlay draws it and takes the mouse on it,
// the unit test tests/measure_readout.cpp checks it.

#include <array>
#include <cstddef>
#include <optional>
#include <vector>

#include <QFont>
#include <QHash>
#include <QPointF>
#include <QPolygonF>
#include <QRectF>
#include <QSizeF>
#include <QString>

#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "AlignedValues.hpp"
#include "LengthUnits.hpp"
#include "Theme.hpp"

namespace mitcad {

// A component shorter than this (mm) is not drawn, and reads 0.
inline constexpr double kComponentTolerance = 1e-6;

// A row of a callout: its name in a tag of its color and its value, the
// same name, value and tooltip as the panel's row whose key it has (the
// key the panel's rows hover by: "Δx", "2 Area").
struct MeasureReadoutRow {
  QString name;
  QString value;
  QString tip;
  QString key;
  ColorRole tag = ColorRole::SketchDimension;
  // A component's row: hidden with Show Δx Δy Δz in the View off (the
  // component part of a combined callout).
  bool component = false;
};

struct MeasureCallout {
  // Which callout it is ("distance", "dx", "dy", "dz", "axis", "along",
  // "pick1", "pick2"): its place on the screen is kept by it while the measurement
  // is shown.
  QString key;
  // Where its leader points, in the design.
  gp_Pnt anchor;
  std::vector<MeasureReadoutRow> rows;
  // A component's callout: hidden with Show Δx Δy Δz in the View off.
  bool component = false;
};

// A segment of the components' path.
struct MeasureSegment {
  gp_Pnt from;
  gp_Pnt to;
  ColorRole role = ColorRole::AxisX;
  QString key; // its panel row's key: "Δx"
};

struct MeasureReadout {
  // What was measured: a new measurement forgets the callouts' places.
  QString identity;
  std::vector<MeasureSegment> segments;
  std::vector<MeasureCallout> callouts;
  // The marks "1" and "2" at the distance's points; none where the points
  // coincide.
  std::optional<gp_Pnt> first;
  std::optional<gp_Pnt> second;
  // The main distance's first and second point, which its components run
  // between, also where they coincide (addDistanceReadout); none without a
  // distance.
  std::optional<gp_Pnt> from;
  std::optional<gp_Pnt> to;
  bool empty() const { return segments.empty() && callouts.empty() && !first && !second; }
};

// The signed components from `p` to `q` (q minus p), as the panel's rows
// and the view show them.
struct MeasureComponent {
  QString name;  // "Δx"
  QString value; // componentLengthInUnit's text
  QString tip;   // what it is the difference of
  double millimetres = 0.0;
  bool retained = false; // at least kComponentTolerance
  gp_Pnt from;           // its segment on the path from p to q, along X,
  gp_Pnt to;             // then Y, then Z; empty where not retained
  ColorRole role = ColorRole::AxisX;
};
std::array<MeasureComponent, 3> measureComponents(const gp_Pnt& p, const gp_Pnt& q, const LengthFormat& unit);
// The same along the axes of another frame (mitcad#3702: Measure's Sketch
// coordinates): `axes` are its unit X, Y and Z in the design; each value is
// q minus p along its axis, and the path's segments run along those axes
// in the design, so that the view's lines agree with the panel's rows.
// `sketch` names the sketch's axes in the tooltips.
std::array<MeasureComponent, 3> measureComponents(const gp_Pnt& p, const gp_Pnt& q, const LengthFormat& unit,
                                                  const std::array<gp_Vec, 3>& axes, bool sketch);
int retainedComponents(const std::array<MeasureComponent, 3>& components);

// Adds the main distance from `p` to `q` and its components to `readout`:
// two or three retained components are segments with a callout each and
// the distance's own callout at its line's middle; one is the distance's
// line itself, its callout the distance's row and the component's row
// (component); none (the points coincide) is the distance's callout at the
// one point, without marks.
void addDistanceReadout(MeasureReadout& readout, const gp_Pnt& p, const gp_Pnt& q, const MeasureReadoutRow& distance,
                        const std::array<MeasureComponent, 3>& components);

// Adds the Axis distance's callout (mitcad#5213), keyed "axis": its row on
// a leader to the middle of the dashed axis-distance segment from `p` to
// `q`, at the one point where the axes coincide (0); never a component, so
// Show Δx Δy Δz in the View does not hide it. Added beside the main
// distance's callouts, which stay the main value.
void addAxisReadout(MeasureReadout& readout, const gp_Pnt& p, const gp_Pnt& q, const MeasureReadoutRow& axis);

// The main distance's component along a direction picked (mitcad#8215,
// Measure's Direction): how far `q` lies from `p` along it, never negative,
// as a direction picked has no way round of its own. `direction` need not be
// a unit vector; none without a length.
struct MeasureAlong {
  double millimetres = 0.0;
  QString value;         // componentLengthInUnit's text
  gp_Vec direction;      // the unit direction
  gp_Pnt foot;           // of q's projection on the line from p along it
  bool retained = false; // at least kComponentTolerance
};
std::optional<MeasureAlong> measureAlong(const gp_Pnt& p, const gp_Pnt& q, const gp_Vec& direction,
                                         const LengthFormat& unit);

// Adds the callout of the distance along the direction picked (mitcad#8215),
// keyed "along", as the Axis distance's: on a leader to the middle of its
// dashed segment from `p` to `foot`; never a component.
void addAlongReadout(MeasureReadout& readout, const gp_Pnt& p, const gp_Pnt& foot, const MeasureReadoutRow& along);

// Placing the callouts on the screen (MeasureReadoutOverlay): each box
// near its anchor, inside `view` and clear of the boxes placed before it,
// preferably on the side away from `away` (the middle of the measured
// points: off the part). A callout keeps its offset from its anchor as the
// camera moves (`kept`, updated) and moves only where that offset takes it
// into another box or out of the view; a dragged one (`dragged`) keeps its
// offset, only pushed back inside the view. `keepClear` are the view's own
// controls (mitcad#5504: the orientation cube's corner with its Home, Pan
// and Zoom buttons, the watermark, cards): a callout keeps off them as off
// another callout, and a kept offset that runs into one is placed afresh.
// `bodies` are the shown bodies' outlines on the screen (mitcad#5664,
// screenOutline): a callout placed afresh prefers a place off them, also
// farther from its anchor, and lies over a body only where every place
// near is over one (or over another callout, a control or out of the
// view, which weigh more). It goes up to two steps farther out rather than
// cut a body's corner (mitcad#7613). A kept offset is not given up for a
// body turned under it, so that the callouts do not jump as the camera
// orbits.
struct CalloutBox {
  QString key;
  QPointF anchor;
  QSizeF size;
};
std::vector<QRectF> placeCallouts(const std::vector<CalloutBox>& boxes, const QRectF& view, const QPointF& away,
                                  QHash<QString, QPointF>& kept, const QHash<QString, QPointF>& dragged,
                                  const std::vector<QRectF>& keepClear = {},
                                  const std::vector<QPolygonF>& bodies = {});
// mitcad#5663: a callout is placed off the other callouts' anchors and
// leaders too, and its own leader off the other callouts and their
// leaders (counted as an overlap), so that every anchor and leader stays
// in sight; a kept offset that now covers one is placed afresh.

// Where a callout's leader from `anchor` meets its `box`: the point of the
// box's outline nearest the anchor (the anchor itself inside it).
QPointF calloutLeaderEnd(const QPointF& anchor, const QRectF& box);

// The callouts (indices into `boxes`, their boxes `placed` in the same
// order) that lie over another callout's anchor or across another's
// leader (mitcad#5663; MeasureReadoutOverlay logs them for the UI tests).
std::vector<std::size_t> calloutsInTheWay(const std::vector<CalloutBox>& boxes, const std::vector<QRectF>& placed);

// A body's outline on the screen (mitcad#5664): the convex hull of its
// points there (the corners of its box in the design, projected), in
// order around it; the two ends where they all lie on one line. Points
// that are not finite are left out.
QPolygonF screenOutline(std::vector<QPointF> points);

// How much of `box` lies over the convex `outline`, as an area (0 for an
// outline of fewer than three points).
double areaOver(const QRectF& box, const QPolygonF& outline);

// How far `at` is from the segment `a`–`b` (the lines' hover,
// MeasureReadoutOverlay).
double distanceToSegment(const QPointF& at, const QPointF& a, const QPointF& b);

// A callout's rows laid out in a font (mitcad#4540, the callouts of
// MeasureReadoutOverlay): the names in a column of tags, the values beside
// them in one field on one decimal axis (AlignedValues: tabular digits,
// the units in a column of their own, a sign left of its digits). Where
// `room` (the view's width for it) is too narrow for both, each value goes
// under its name and is drawn as plain text, the box as wide as the wider
// of a tag and a value (the stacked fallback, as before).
struct CalloutRowsLayout {
  double tagWidth = 0.0;   // the tags' column, `pad` on both sides included
  double valueWidth = 0.0; // the values' field, `pad` on both sides included
  double line = 0.0;       // a row's height: the font's and `pad` above and below
  AlignedBlock block;      // the values on their axis, from the field's left edge plus `pad`
  bool stacked = false;
  QSizeF size;             // the callout's box
};
CalloutRowsLayout layoutCalloutRows(const std::vector<MeasureReadoutRow>& rows, const QFont& font, double room,
                                    double pad, double rowGap);

// Measure's "Also show in inches" ("… in millimeters" in an imperial
// design; mitcad#4288, the check in Measure's panel under Show Δx Δy Δz in
// the View): off unless the user turned it on, kept in the local settings
// ("measure/show_other_unit") across Measure's runs and the app's starts.
// Measure's lengths, areas and volumes then read "25.4 mm (1.000 in)"
// (LengthFormat::otherUnit), in the panel, in the view and in the history.
bool measureOtherUnitSetting();
void setMeasureOtherUnitSetting(bool shown);

} // namespace mitcad
