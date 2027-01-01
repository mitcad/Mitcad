// SPDX-License-Identifier: MIT
#pragma once

// The interactive tools of sketch mode: drawing tools with a live preview,
// typed values and constraints inferred while drawing, and tools that pick
// sketch geometry (trim, extend, dimensions, constraints). A tool turns
// clicks into `sketch.*` commands through SketchOp, one undo step each.

#include <functional>

#include <qnamespace.h>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QString>
#include <QStringList>

#include "AutoConstraint.hpp"
#include "SketchModel.hpp"
#include "SketchSnap.hpp"

namespace mitcad::sketch {

class SketchController;

// What a tool shows while it works, in sketch coordinates.
struct ToolPreview {
  enum class Style {
    Draw,         // the geometry the next click makes
    Construction, // construction geometry it makes
    Highlight,    // what it acts on
    Remove,       // what it takes away (trim)
    Guide,        // helper lines (axes, radii)
  };
  struct Path {
    std::vector<V2> points;
    Style style = Style::Draw;
    bool closed = false;
  };

  std::vector<Path> paths;
  std::vector<V2> points;                       // points it makes
  std::vector<std::pair<V2, QString>> labels;   // values beside the geometry
  QString glyph;                                // a constraint inferred at the cursor
  std::optional<V2> glyphAt;                    // where it is shown (else by the cursor)
  std::optional<DimensionData> dimension;       // a dimension being placed
  // The sketch `dimension` refers to: a tool's own view of it with the body
  // edges and vertices it picks (mitcad#256); the sketch's when null.
  const SketchModel* model = nullptr;
  // Drawing-tool values use the same geometry and graphics as placed
  // dimensions. Their small models contain only the preview geometry.
  struct FieldDimension {
    QString field;
    DimensionData dimension;
    SketchModel model;
  };
  std::vector<FieldDimension> fieldDimensions;
  // The auto constraints the next click adds (mitcad#189), shown in a row
  // beside `marksAt`.
  QStringList marks;
  std::optional<V2> marksAt;
  // Sketch Dimension's value moved off the pointer (mitcad#4689): the
  // pointer, which `dimension`'s value box is joined to by a leader.
  std::optional<V2> dimensionLeaderTo;

  void add(std::vector<V2> polyline, Style style = Style::Draw, bool closed = false) {
    paths.push_back({std::move(polyline), style, closed});
  }
  void line(const V2& a, const V2& b, Style style = Style::Draw) { add({a, b}, style); }
  void curve(const Curve2& curve, double step, Style style = Style::Draw) {
    add(curve.sample(step), style, curve.isClosed());
  }
};

// An entry of a tool's own right-click menu (mitcad#1540): its text as the
// menu shows it, whether it is the current choice (a check mark), and what
// choosing it does.
struct ToolMenuEntry {
  QString text;
  bool checked = false;
  std::function<void()> run;
  bool separatorBefore = false;
};

class SketchTool {
public:
  explicit SketchTool(SketchController& controller) : m_c(controller) {}
  virtual ~SketchTool() = default;
  SketchTool(const SketchTool&) = delete;
  SketchTool& operator=(const SketchTool&) = delete;

  // The command's name, for hints and logs ("Line").
  virtual QString name() const = 0;
  virtual void start() {}
  // The cursor moved; `snap` is where it snapped (picking tools get the
  // raw position).
  virtual void move(const Snap& snap) { (void)snap; }
  virtual void press(const Snap& snap) = 0;
  virtual void release(const Snap& snap) { (void)snap; }
  virtual void doubleClick(const Snap& snap) { (void)snap; }
  // Enter: typed values or the end of a chain; false when there was
  // nothing to confirm.
  virtual bool confirm() { return false; }
  // Esc: one step back; false when the tool was at its start (it then
  // ends).
  virtual bool cancel() { return false; }
  // A typed value changed.
  virtual void fieldsEdited() {}
  // The tool's own panel (SketchController::openToolPanel, mitcad#6990: the
  // Text tool's settings): it opened; one of its inputs changed (its text as
  // typed and, for a value, what it gives, in mm or radians); it ended, with
  // OK (`committed`: its commands are the last undo step) or without.
  virtual void panelOpened() {}
  virtual void panelEdited(const QString& input, const QString& text, double value) {
    (void)input;
    (void)text;
    (void)value;
  }
  virtual void panelEnded(bool committed) { (void)committed; }
  virtual void paint(ToolPreview& preview) const { (void)preview; }
  // How many points of the shape in progress the tool holds (mitcad#5755):
  // a click it takes adds one or commits an action, a click it refuses
  // does neither, so the controller can tell them apart to release the
  // points acquired for their alignment. 0 for a tool that commits at each
  // click.
  virtual int pointsHeld() const { return 0; }
  // Where the click goes when the cursor snapped at `snap` onto an acquired
  // point's guide (mitcad#7599): the snap itself, or one the tool moved
  // along the guide to meet a direction it infers (the Line tool); off the
  // guide (Snap::aligned false) when what the tool places leaves it. The
  // overlay draws the guide and the marker there.
  virtual Snap placedSnap(const Snap& snap) const { return snap; }
  // Drawing tools snap the cursor; picking tools do not.
  virtual bool snaps() const { return true; }
  // Snapping also to body vertices, edge midpoints and edges in the sketch
  // plane (mitcad#258, mitcad#1967): every tool that snaps.
  virtual bool bodySnaps() const { return snaps(); }
  // The next click picks a curve, though the cursor snaps (Tangent Arc's
  // first): the Object snap menu's checks leave it alone (mitcad#8194).
  virtual bool picksCurve() const { return false; }
  // The object snaps whose direction the tool infers at a point ("tangent",
  // "perpendicular", "parallel", mitcad#8194): the Object snap menu offers
  // them, and the tool asks SketchController::objectSnapRuns before it
  // infers one.
  virtual QStringList infersSnaps() const { return {}; }
  // What the tool makes, for the sketch palette's Auto constraint section
  // (mitcad#189); None: the tool takes no auto constraints.
  virtual AutoKind autoKind() const { return AutoKind::None; }
  // The tool's own right-click menu where the right button was clicked
  // (`snap`, unsnapped), mitcad#1540: Sketch Dimension's Center or
  // Tangent for a circle or arc and Driving or Driven. Empty: the
  // right-click is the tool's Esc (mitcad#1085).
  virtual std::vector<ToolMenuEntry> menu(const Snap& snap) {
    (void)snap;
    return {};
  }
  // A key pressed in the tool's value boxes that the tool takes for
  // itself (Insert Block's Space turns the block, mitcad#2110); false
  // leaves it to the box.
  virtual bool key(int key, Qt::KeyboardModifiers modifiers) {
    (void)key;
    (void)modifiers;
    return false;
  }
  // A key pressed while the view has the keyboard that the tool takes for
  // itself (Extend to Meet's Tab steps to the next result, mitcad#2178);
  // false leaves it to the view.
  virtual bool viewKey(int key, Qt::KeyboardModifiers modifiers) {
    (void)key;
    (void)modifiers;
    return false;
  }
  // The tool's new geometry follows Construction (X) (mitcad#3652): its
  // precision cursor then shows the construction badge while the mode is
  // on. The drawing tools whose commands carry the mode say so.
  virtual bool usesConstruction() const { return false; }
  // Whether it picks the tangent handles of Fit Point Splines
  // (mitcad#3619: Sketch Dimension, Horizontal, Vertical, Parallel,
  // Perpendicular, Equal; mitcad#6707: Coincident, Collinear, Tangent):
  // their tips are shown while it runs, on every spline whose tangents can
  // be held. A pick is the handle as a line, or its tip as a point, by what
  // the tool takes.
  virtual bool picksHandles() const { return false; }
  // Whether it picks the control polygon segments of Control Point Splines
  // (mitcad#4706: Sketch Dimension, Horizontal/Vertical, Parallel,
  // Perpendicular, Equal; mitcad#6573: Coincident, Midpoint, Collinear) as
  // line operands, through SketchController::segmentOr.
  virtual bool picksSegments() const { return false; }

protected:
  SketchController& m_c;
};

// Drawing tools.
std::unique_ptr<SketchTool> lineTool(SketchController& c);
// A line from its midpoint and an end (mitcad#1393).
std::unique_ptr<SketchTool> midpointLineTool(SketchController& c);
// mode: two_point, three_point, center
std::unique_ptr<SketchTool> rectangleTool(SketchController& c, const QString& mode);
// mode: two_point, center; the corners rounded (mitcad#867)
std::unique_ptr<SketchTool> roundedRectangleTool(SketchController& c, const QString& mode);
// mode: center, two_point, three_point, two_tangent, three_tangent
std::unique_ptr<SketchTool> circleTool(SketchController& c, const QString& mode);
// mode: three_point, center, tangent
std::unique_ptr<SketchTool> arcTool(SketchController& c, const QString& mode);
// mode: circumscribed, inscribed, edge
std::unique_ptr<SketchTool> polygonTool(SketchController& c, const QString& mode);
// mode: center_to_center, overall, center_point, three_point_arc, center_point_arc
std::unique_ptr<SketchTool> slotTool(SketchController& c, const QString& mode);
std::unique_ptr<SketchTool> ellipseTool(SketchController& c);
// Conic Curve (mitcad#2236): start, end and shoulder, shaped by Rho.
std::unique_ptr<SketchTool> conicTool(SketchController& c);
// A conic's Rho as `sketch.conic` and `sketch.set_rho` take it: a number
// when the text is one, else the text (a parameter's name or an
// expression, which the conic then follows).
QJsonValue conicRhoValue(const QString& text);
std::unique_ptr<SketchTool> splineTool(SketchController& c, bool controlPoints);
std::unique_ptr<SketchTool> pointTool(SketchController& c);
std::unique_ptr<SketchTool> textTool(SketchController& c);
// Printable Circle (mitcad#3791): a circle with a pointed cap, its
// Diameter and Cap Angle driving.
std::unique_ptr<SketchTool> printableCircleTool(SketchController& c);

// Tools that pick sketch geometry.
std::unique_ptr<SketchTool> trimTool(SketchController& c);
std::unique_ptr<SketchTool> extendTool(SketchController& c);
// Break and Split at Point (mitcad#2108): a curve split into pieces that stay.
std::unique_ptr<SketchTool> breakTool(SketchController& c);
std::unique_ptr<SketchTool> splitTool(SketchController& c);
std::unique_ptr<SketchTool> dimensionTool(SketchController& c);
// type: coincident, horizontal_vertical, parallel, perpendicular, tangent,
// equal, concentric, collinear, midpoint, symmetric, smooth, fix
std::unique_ptr<SketchTool> constraintTool(SketchController& c, const QString& type);
// Extend to Meet (mitcad#2178, ExtendToMeet.cpp): two lines or arcs
// extended or shortened to one shared corner point.
std::unique_ptr<SketchTool> extendToMeetTool(SketchController& c);
// Applies a constraint to the selection when it fits the type; false when
// it does not (the tool then picks).
bool constrainSelection(SketchController& c, const QString& type);
// The name of a constraint type for menus and logs ("Horizontal/Vertical").
QString constraintName(const QString& type);

} // namespace mitcad::sketch
