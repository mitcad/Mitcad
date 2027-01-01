// SPDX-License-Identifier: MIT
#pragma once

// Declarative command definitions (see app/COMMANDS.md). A feature command
// lists its inputs; the framework builds its panel, keeps the selections,
// previews the feature and adds or edits it. Actions and tools are commands
// without a panel that the toolbar, the command search and the shortcuts
// treat the same way.

#include <array>
#include <cstddef>
#include <functional>
#include <limits>
#include <memory>
#include <optional>
#include <tuple>
#include <utility>
#include <vector>

#include <QColor>
#include <QHash>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeySequence>
#include <QList>
#include <QPair>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>

#include <TopoDS_Shape.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "DragProxy.hpp"
#include "LengthUnits.hpp"
#include "NoteChart.hpp"
#include "NoteFigure.hpp"
#include "NoteTable.hpp"
#include "NoticeLevel.hpp"
#include "QueryAnswer.hpp"
#include "RememberedValues.hpp"
#include "Selection.hpp"
#include "Theme.hpp"
#include "ValueStep.hpp"
#include "../library/PlacedLooks.hpp"
#include "mitcad/geometry/shape.hpp"
#include "MeasureReadout.hpp"

namespace mitcad {

class CommandState;
class CommandHost;
class EditedRows;

// What the model knows, for command definitions (implemented by the main
// window on the document).
class CommandContext {
public:
  virtual ~CommandContext() = default;

  // A JSON query (reference/core.md); throws rust::Error when it is rejected.
  virtual QJsonValue query(const QJsonObject& query) const = 0;
  // The same with the JSON text it came as (mitcad#6624: the snapshot's key
  // is made of the answers' bytes). The default writes the value; a context
  // that asks the model gives the model's own text.
  virtual QueryAnswer queryAnswer(const QJsonObject& query) const;
  QJsonArray queryArray(const QString& name) const;
  QJsonObject queryObject(const QJsonObject& query) const;
  // Reads what the libraries' files hold (mitcad#7226: the tools a cutter
  // is chosen from) without holding the panel: the window asks a model of
  // its own off the UI thread, with the design's project, then `done` gets
  // the answer (null when it was refused) and the panel's inputs are shown
  // again. The default asks at once.
  virtual void readAside(const QJsonObject& request, std::function<void(const QJsonValue& answer)> done) const;

  // Body at the timeline marker, or null.
  virtual std::shared_ptr<geometry::Shape> bodyShape(const QString& uid) const = 0;
  // The shape that stands for an item in the view (placed by its
  // occurrence); null when there is none.
  virtual TopoDS_Shape itemShape(const SelectionItem& item) const = 0;
  // A shape of the model's analyses (reference/construction-measure.md, "The section query
  // and the shapes": sections, clips, overlaps); null when there is none.
  virtual TopoDS_Shape analysisShape(const QJsonObject& request) const = 0;
  QString bodyName(const QString& uid) const;
  QString featureName(const QString& uid) const;
  // An item in words for text a person sees (mitcad#1741): its kind and
  // its owner's name ("Face of Body1", "Profile of Sketch2", "Origin XY",
  // "Extrude1"); never a topological name, a region key or an id.
  // An origin plane, axis or point of a component other than the active
  // one is named with its occurrence ("Origin YZ of B:1"), the root's own
  // while the active component's origin is drawn elsewhere with the root's
  // name (mitcad#6000: the joint family's origins take them).
  QString itemText(const SelectionItem& item) const;
  // The occurrence the active component's origin is drawn and picked at
  // (component_origin::drawnAt, mitcad#3322); empty while the root's origin
  // is the one drawn (the root active, or the component placed where the
  // root is or nowhere) and without a window. An origin item without an
  // occurrence is then the root's own only while this is not empty.
  virtual QString originDrawnAt() const { return QString(); }
  // The occurrence the view places a sketch's curves and profiles by, or
  // another feature's geometry (empty in the root component, for a feature
  // it does not know and without a window): a sketch where it was made and
  // Isolate keeps it (sketch_place::drawnAt), anything else where its
  // component is seen. Profiles a command takes from elsewhere than a click
  // (the newest, a loaded definition) are highlighted where they are shown,
  // and a click on one is on the same entry (mitcad#199); a link's source
  // is there too when the pick names no occurrence (mitcad#6471).
  virtual QString profileOccurrence(const QString& /*sketch*/) const { return QString(); }

  // As profileOccurrence, for a body's faces, edges and vertices: the first
  // occurrence of the body's component (empty in the root). A loaded
  // definition's face of a placed component was otherwise highlighted
  // unplaced, on another part; a command that keeps loaded faces beside its
  // inputs gives them the same (mitcad#8162).
  virtual QString bodyOccurrence(const QString& /*body*/) const { return QString(); }
  // An origin datum's `label` ("Origin YZ", or the name Preferences gives
  // it) with the occurrence it is another component's origin at ("Origin
  // YZ of B:1"), or the root's name for the root's own (itemText).
  QString ofOtherOrigin(const SelectionItem& item, const QString& label) const;
  // The expression to show for a parameter of feature `owner`: its own
  // dimensions show their expression, other parameters their name.
  QString valueText(const QJsonValue& slot, const QString& owner) const;
  // Number of edges a selection of faces and edges stands for.
  int edgeCount(const Selection& items) const;
  // The document's length unit ("mm", "in", ...) and its size in mm. The
  // window answers it also while a job computes the model, from what it
  // last read (mitcad#888): a value box closed then gives its value the
  // unit without reading the document.
  virtual QString lengthUnit() const;
  double unitMillimetres() const;
  // The unit with the design's display of lengths (mitcad#3252: decimals
  // or fractional inches), as Measure shows lengths; answered from what the
  // window last read while a job computes, as lengthUnit.
  virtual LengthFormat lengthFormat() const;
  // The document's `units` as the model's `document` query answers them:
  // the unit, the display of lengths and how sketch readouts show numbers
  // (mitcad#3401: the Units dialog's Sketch length decimal places in the
  // document's unit; mitcad#3618: trailing zeros, the angles' places).
  // Empty when the document cannot be read; the window answers it while a
  // job computes, as lengthUnit.
  virtual QJsonObject documentUnits() const;
  // The size of one pixel of the 3D view in mm at a point of the design:
  // snap distances that keep their size on the screen (BUILD's `at.snap`,
  // mitcad#417). NaN without a view (an inspection on the model's worker).
  virtual double pixelSize(const gp_Pnt& /*point*/) const { return std::numeric_limits<double>::quiet_NaN(); }
  // The way from a point of the design towards the viewer (Place Part's
  // hole end, mitcad#525); none without a view.
  virtual std::optional<gp_Dir> towardViewer(const gp_Pnt& /*point*/) const { return std::nullopt; }
  // The keys held with the mouse's last move or click over the 3D view
  // (mitcad#1713: Flex's Shift and Alt); none without a view.
  virtual Qt::KeyboardModifiers pointerModifiers() const { return Qt::NoModifier; }
  // How far, in pixels on the screen, a point of the design lies from the
  // double-click in the 3D view that opened the running edit (mitcad#4637:
  // Fillet's and Chamfer's handles stand on the set's edge nearest it),
  // measured as the view showed the design at that click, so an orbit
  // since then moves nothing. None for every other start (the toolbar, the
  // Timeline, the Browser, a new feature) and without a view.
  virtual std::optional<double> editClickDistance(const gp_Pnt& /*point*/) const { return std::nullopt; }
  // The explode view the 3D view shows the bodies by now (mitcad#2328), as
  // the model's `measure` query takes it: `{"name", "time"}` (no time:
  // every step done); empty while it shows the design assembled (no view
  // shown, or a command that changes the design). Measure's picks are
  // measured where it shows them.
  virtual QJsonObject shownExplode() const { return QJsonObject(); }
  // Isolate's items: the bodies and components the view shows alone
  // (none: all of them; none without a view). The print and analysis
  // commands start from the bodies it leaves shown, as 3D Print does
  // (printStartBodies, mitcad#2490).
  virtual const Selection& isolation() const {
    static const Selection none;
    return none;
  }
  // Whether the view draws a sketch by the model's light bulb and View ›
  // Show, not counting a command's showing of it (mitcad#5378): the profile
  // commands' start takes the areas of a drawn sketch before a hidden
  // one's. Without a view every sketch counts as drawn.
  virtual bool sketchDrawn(const QString& /*sketch*/) const { return true; }

  // The state of the model its answers are of (mitcad#6628): the document
  // and a count of what may have changed it. Equal states give equal
  // answers. None while a job computes the model, and for a context that
  // cannot tell.
  struct ModelState {
    const void* document = nullptr;
    quint64 changes = 0;
    bool operator==(const ModelState& other) const {
      return document == other.document && changes == other.changes;
    }
  };
  virtual std::optional<ModelState> modelState() const { return std::nullopt; }
  // Of a 3D sketch's curves, what those tests need of the `sketch3d` query's
  // answer (mitcad#6639).
  struct SpatialCurves {
    QString name;                         // the sketch's name, its uid when it has none
    QHash<QString, QString> types;        // its curves' types by id
    std::optional<QSet<QString>> inPlane; // the curves in its sketch plane; none when it did not solve
    bool oneRoute = false;                // whether the whole sketch is one path (wholeRoute)
  };
  // Of a 2D sketch's curves, what the `sketch` query's one answer gives
  // (mitcad#6640, mitcad#8067).
  struct PlanarCurves {
    QHash<QString, QString> types; // its curves' types by id
    QSet<QString> openEnds;        // the profile curves with an end that meets nothing
  };
  // A closed flat loop of a 3D sketch's curves out of its sketch plane, as
  // the `spatial_profiles` query lists it (mitcad#7383).
  struct SpatialLoop {
    QJsonObject entry; // the entry of a feature's `profile_curves` that takes it
    QJsonObject frame; // its plane, in the sketch's component's coordinates
  };
  // What the pick tests ask of a sketch for each of its curves under the
  // pointer or in a window, and an edited feature's inputs for each curve
  // they hold (commands/SketchCurvePicks.cpp): empty until worked out, kept
  // while modelState() stays the same. Without a state nothing is kept:
  // every call gives empty facts. The reference is good until the next
  // call.
  struct SketchFacts {
    std::optional<bool> spatial;                 // whether it is a 3D sketch
    std::optional<QSet<QString>> boundingCurves; // the ids of the curves that bound its profiles
    std::optional<SpatialCurves> spatialCurves;  // of a 3D sketch: its curves (mitcad#6639)
    std::optional<PlanarCurves> planarCurves;    // of a 2D sketch: its curves (mitcad#6640)
    std::optional<QHash<QString, SpatialLoop>> loops;   // of a 3D sketch: its loops by profile name (mitcad#7383)
  };
  SketchFacts& sketchFacts(const QString& sketch) const;
  // What the handles of a command stand on (commands/MoveCommands.cpp,
  // mitcad#8055): the same for all of them and for every step of a handle's
  // drag, but worked out of every body shown. Empty until worked out.
  struct HandleFacts {
    QHash<QString, std::optional<gp_Pnt>> middles; // of the boxes around picked items, by the items
    std::optional<QJsonArray> occurrences;         // the `components` query's tree
  };
  // The facts to read and fill while a KeptHandleFacts lives and
  // modelState() stays the same; null otherwise: nothing is kept.
  HandleFacts* handleFacts() const;
  void forgetHandleFacts() const { m_handleFacts.reset(); }
  // The handles are made again in its lifetime (CommandSession::
  // updateManipulators). With `held`, a handle is being dragged: the facts
  // stay for the drag's next step. Else they are worked out anew.
  class KeptHandleFacts {
  public:
    KeptHandleFacts(const CommandContext& context, bool held);
    ~KeptHandleFacts();
    KeptHandleFacts(const KeptHandleFacts&) = delete;
    KeptHandleFacts& operator=(const KeptHandleFacts&) = delete;

  private:
    const CommandContext& m_context;
    bool m_held;
    bool m_before;
  };
  // Whether a job holds the model now, so that it cannot be asked: the
  // window's (CommandHost::modelBusy). A context without jobs never is.
  virtual bool modelBusy() const { return false; }
  // The loops last read of each 3D sketch, by profile name (mitcad#7383):
  // what a panel's rows, which are looked at while a preview computes too,
  // go by until the model can be asked again (cmd::spatialLoopOf).
  QHash<QString, QHash<QString, SpatialLoop>>& lastSpatialLoops() const { return m_lastSpatialLoops; }

private:
  mutable std::optional<ModelState> m_sketchFactsState;
  mutable QHash<QString, SketchFacts> m_sketchFacts;
  mutable bool m_handleFactsUsed = false;
  mutable std::optional<ModelState> m_handleFactsState;
  mutable std::optional<HandleFacts> m_handleFacts;
  mutable QHash<QString, QHash<QString, SpatialLoop>> m_lastSpatialLoops;
};

// What a value input holds. A ratio (mitcad#6184) is a unitless share typed
// and shown as a percentage: "12 %" is 0.12, and so is "0.12" (the model
// reads both, `evaluate` with the kind `ratio`).
enum class ValueKind { Length, Angle, Unitless, Ratio };

// What a choice shown as a tile shows (InputDef::choiceTile, mitcad#427):
// the chosen option's picture (null: none), its name and a smaller line
// under it (BUILD: the supplier and part number).
struct ChoiceTile {
  QImage image;
  QString title;
  QString detail;
};

// A handle in the view that drags a value input (U4): an arrow for a
// distance along a direction, a ring for an angle about an axis. Model
// coordinates of the design (placed by occurrences).
struct Manipulator {
  // Toggle (P9): a dot at a pattern's instance that a click turns on or off.
  // Marker: a labelled point from the preview, without pointer interaction.
  // Plane (mitcad#5529): a small square between two axes that a drag moves
  // in their plane, setting its own value and its partner's at once.
  enum class Kind { Arrow, Ring, Toggle, Marker, Plane };
  Kind kind = Kind::Arrow;
  gp_Pnt origin;
  // Arrow: the way the value grows, its handle at origin + value along it.
  // Ring: the axis, the angle right-handed about it.
  gp_Dir direction = gp_Dir(0, 0, 1);
  // Ring: where the angle 0 points (perpendicular to the axis).
  gp_Dir reference = gp_Dir(1, 0, 0);
  // Arrow: the value at the origin (a handle at origin + (value - base)).
  double base = 0.0;
  // Arrow: millimetres along the arrow per unit of the value (a diameter's
  // handle sits at the radius: 0.5). Ring: radians per unit of the value
  // (1: the value is the angle; a length along an arc of radius r, 1 / r:
  // Press Pull along a turn, mitcad#1850), a drag then stepping by the
  // zoom's step instead of whole degrees.
  double factor = 1.0;
  // Arrow and Ring: the smallest and the largest value a drag gives; the
  // handle stops there (mitcad#693; Two Sides distances cross their start
  // since mitcad#765). A ring turned past one stays at it, and turning back
  // moves it back at once (Drive Joint's limits, mitcad#3098). A value the
  // drag writes into its field reads as the bound itself, not rounded past
  // it.
  double minimum = -std::numeric_limits<double>::infinity();
  double maximum = std::numeric_limits<double>::infinity();
  // Arrow: the size of the geometry it works on, in the value's unit (a
  // fillet's shortest edge or face, an extrusion's profile, a hole's
  // diameter; mitcad#1431): a drag steps by the zoom's step or, finer, by
  // a hundredth of it (framework/HandleStep.hpp). 0: not known.
  double scale = 0.0;
  // Arrow without a scale: whether the value a drag starts from counts as
  // one (a 0.4 mm length steps by 0.02 mm). Off where a click rounds the
  // value by the zoom alone and a drag must round it alike (Place's
  // distances, mitcad#656).
  bool valueScale = true;
  // Toggle: the element it stands for and whether it is on.
  int element = -1;
  bool on = true;
  // Toggle: a short text drawn in its dot, which grows to hold it (Bend
  // Order's bend numbers on a Flat Pattern, mitcad#3379); empty: a plain dot.
  // Pointing Marker: a caption beside its arrow (PreviewMarker::captioned,
  // mitcad#3529); empty: none.
  QString text;
  // Marker: a short arrow from origin along direction instead of a labelled
  // point (a construction plane's normal in its preview, mitcad#2048).
  // Toggle: an arrow from origin along direction instead of a dot, the
  // whole arrow taking the click (a Contour's outline, which a click flips
  // to its other side, mitcad#3018).
  bool pointing = false;
  // Toggle without `pointing`: its dot this many pixels from origin along
  // direction as seen on the screen, a thin line from origin to it, so that
  // it stands clear of what is drawn there (a wing section's number off the
  // values' handles, mitcad#7196); on origin while direction is seen end-on.
  // 0: on origin.
  double standOff = 0.0;
  // Toggle without `pointing` and `text`: a pick target (mitcad#7752: the
  // points of a section that go on its line), one of several points of a
  // choice, named so here. A small dot without a handle's look: white, the
  // one chosen (`on`) larger in the selection's blue in a white ring, the
  // one under the pointer in the hover's color. The name is its tooltip; a
  // press held still where several are within reach lists them by it in
  // the shared pick list (view/PickList), nearest first. Of those drawn at
  // one place a click takes the nearest to the viewer, which is drawn on
  // top. Empty: none.
  QString target;
  // Arrow and Ring: the value in a box at the handle (mitcad#656): an
  // arrow is drawn as a dimension line from its origin (the reference it
  // measures from) with the box at its middle, a ring with the box beside
  // its knob. A click on the box opens a field there that edits the value
  // as the panel's field does.
  bool valueBox = false;
  // With valueBox: whether the box shows while the value is 0 (an Offset
  // or an Angle not used: only while its handle or the box is under the
  // mouse, mitcad#656).
  bool boxAtZero = true;
  // With valueBox on an arrow: the box beyond its tip, as a size reads (a
  // box's length, a hole's depth, mitcad#656), not on the line as a
  // distance from a reference does.
  bool boxAtTip = false;
  // Arrow and Ring: its color in the view while neither hovered nor
  // dragged (then the selection's blue); Free Move's arrows and rings take
  // their axis' color (AxisX, AxisY, AxisZ; mitcad#1581), and hovered or
  // dragged HandleActive, none of the axis colors (mitcad#1707).
  ColorRole color = ColorRole::Handle;
  // Arrow and Ring: about 1.5 times the usual size, its reach too (Free
  // Move's, mitcad#1581: 100 px rings, 12 px reach), the arrows 130 px
  // long, so that their heads lie outside the rings (mitcad#1707); the
  // other commands' handles keep 34 px, 70 px and 9 px, so that they take
  // no click they did not take before (a BUILD side click flush with a
  // part's end). A large arrow seen end-on (within about 15 degrees of the
  // view direction) takes no press and is not drawn while so seen
  // (ManipulatorOverlay::seenEdgeOn; drawn fainter before mitcad#3895).
  bool large = false;
  // Ring: drawn round geometry this many millimetres from its origin (an
  // image reference's half diagonal, mitcad#1747), an arrow's length and
  // twice its reach further out, so that arrows at the geometry's edge
  // stay inside it; 0: the usual size on the screen.
  double radius = 0.0;
  // The value the handle stands at while its input has none (an empty
  // Width: the image's size from its file, mitcad#1747); NaN: no handle
  // then. A drag gives the input a value.
  double autoValue = std::numeric_limits<double>::quiet_NaN();
  // Arrow and Ring with valueBox: the value box, a dimension's line from
  // the origin and a ring's arc only while the handle or its box is under
  // the mouse or dragged (an image reference's seven handles, mitcad#1747).
  bool quiet = false;
  // Arrow: kept clear of its origin on the screen (an Extrude's distance
  // and its Start Offset, which start at zero on their profile,
  // mitcad#2481, mitcad#2508): at zero the knob and the head are drawn
  // more than a click's reach beyond the origin along the arrow (a short
  // dashed line from the origin), so that a click on what the arrow starts
  // from (the profile) still picks it. The lift fades out linearly as the
  // value's point moves away from the origin on the screen, either way,
  // and is gone four lifts away (ManipulatorOverlay::draw): the knob's
  // place is a continuous, rising function of the value, so that a drag
  // moves the value from where the knob is drawn without a jump, the
  // first move by about the pointer's movement (four thirds of it ahead,
  // four fifths back), and ends with the knob where the pointer is
  // released.
  bool clearOfOrigin = false;
  // With clearOfOrigin: how many such arrows on the same line it is drawn
  // past at zero, each a lift and an arrow's length further out (an
  // Extrude's distance past its Start Offset's arrow, which starts where
  // the distance's arrow does and points the same way, mitcad#2508), so
  // that each is grabbed on its own.
  int clearPast = 0;
  // Plane (mitcad#5529: Edit Form's Transform): `direction` is the way its
  // own value grows (base and factor as an arrow's), `reference` the way
  // the value of input `partner` grows, at right angles to it; the square
  // lies in their plane beside the point origin + both values along them,
  // so that it goes along with what they move. A drag moves the point in
  // the plane under the pointer and sets both values, each rounded as an
  // arrow's (ManipulatorOverlay). Drawn in `color`, the color of the axis
  // square to the plane; not drawn and taking no press while the plane is
  // seen edge-on; a press any arrow or ring takes stays theirs.
  QString partner;
  double partnerValue = 0.0;
  // Arrow: values a drag stops at (mitcad#5789: a joint's offset where a
  // face of one side lies flush with a face of the other): while the
  // pointer's value lies within 10 px of one on the screen, the drag gives
  // that value itself, not rounded by the step. Empty: none.
  std::vector<double> snapValues;
  // Arrow: held by the name of its zone (the ViewZone of this input's `key`,
  // a CAM height plane) instead of an arrow: a drag of the name moves the
  // zone along `direction`, a click on it types the value. Not there while
  // the zone is not drawn.
  bool byName = false;
  // Arrow: a square knob on a line from its origin instead of a shaft with a
  // head (mitcad#8224: Edit Form's Transform's scales, beside its arrows that
  // move): the knob alone takes the press.
  bool square = false;
  // Marker: a size the feature came out with (PreviewMarker::measuredTo,
  // mitcad#7307), a dimension line from origin to here with its value in a
  // box: read only, a click goes to what is under it.
  std::optional<gp_Pnt> measuredTo{};
  // Ring: the steps a drag turns by, in radians, and with the fine modifier
  // held (Ctrl; Option on macOS), as the input's field steps
  // (InputDef::stepsFor, mitcad#7161). 0: whole degrees.
  double ringStep = 0.0;
  double ringFine = 0.0;
};

// A handle a sketch command shows in the sketch (CommandDef::sketchHandle,
// mitcad#1563: Move/Copy's Translate): an arrow along the sketch's x axis,
// one along its y axis and a square between them at `at`. Dragging an
// arrow changes the value input `x` or `y` by how far the pointer goes
// along it, the square both; the place snaps as the drawing tools' points
// do, away from the entities in `moves`. Sketch coordinates, millimetres.
//
// A sketch Rectangular Pattern's handle (mitcad#1640) has two arrows and no
// square: each along its own direction (`axes`: Direction and the way at
// right angles to it, either against it while its Flip is on), starting
// where the next copy of the originals lies (`starts`), so that a drag
// moves that copy and sets its Spacing by how far the pointer goes along
// the arrow; it steps by the grid only (`snapsToGeometry` off), not onto
// the copies it moves. An arrow whose Quantity is 1 would move no copy: it
// is not drawn and takes no drag (mitcad#3895; drawn faint before).
struct SketchHandle {
  std::array<double, 2> at{};
  QString x;     // the value input along the first arrow (the sketch's x axis)
  QString y;     // and along the second one (its y axis)
  std::array<double, 2> values{}; // their values now
  QStringList moves; // the entities the values move
  // The arrows' directions, unit vectors at right angles to each other:
  // the sketch's x and y axes unless a command gives others.
  std::array<std::array<double, 2>, 2> axes{{{1.0, 0.0}, {0.0, 1.0}}};
  // Where each arrow starts; none: both at `at`.
  std::optional<std::array<std::array<double, 2>, 2>> starts;
  bool square = true;              // the square between the arrows, which drags both
  std::array<bool, 2> hidden{};    // an arrow that drags nothing: not drawn, takes no press
  bool snapsToGeometry = true;     // a drag snaps onto points and curves, else to the grid only
  QString dragHint;                // the hint while it is dragged; empty: Move/Copy's
  // An arrow's own hint while it is dragged (mitcad#4021: the row it
  // drags); empty: dragHint.
  std::array<QString, 2> arrowHints{};
};

// A sketch command's own use of the pointer in the sketch that sketch mode
// edits (CommandDef::sketchPointer, mitcad#2674: Trace Image's magnetic
// path, brushed corridor and region). Sketch coordinates, millimetres.
struct SketchPointerEvent {
  enum class Type { Move, Press, Release, DoubleClick, Leave, Key };
  Type type = Type::Move;
  // Where the pointer is on the sketch plane; Leave and Key: where it was
  // last.
  std::array<double, 2> at{};
  bool onPlane = false;   // whether `at` is a place on the plane
  bool leftHeld = false;  // Move: the left button is held
  int key = 0;            // Key: the key (Qt::Key)
  Qt::KeyboardModifiers modifiers;
  double pixel = 0.0;     // millimetres per pixel of the view there
};

// What the command did with such an event: nothing (the view's, as
// without it), took it, or took it and asks for OK (a double-click ends a
// magnetic path; the main window then presses OK).
enum class SketchPointerAnswer { Ignored, Taken, Finish };

// What the command draws over the sketch while it uses the pointer, in
// sketch coordinates: a path it follows (Line), a band `width` mm wide
// (Band: a brushed corridor or a painted region), a dashed outline
// (Outline: a dragged box) or points (Points: a magnetic path's fixed
// points).
struct SketchGuide {
  enum class Style { Line, Band, Outline, Points };
  Style style = Style::Line;
  std::vector<std::array<double, 2>> points;
  bool closed = false;
  double width = 0.0; // Band: millimetres
};

// The pointer hooks of a sketch command (CommandDef::sketchPointer):
// `takes` says whether the pointer is the command's in a state (unset:
// always while `event` is set); `event` gets each mouse event in the view
// and each key pressed there (Backspace), with a `choose` that changes an
// input as if typed or chosen in the panel (CommandSession::choose), which
// previews again; `guides` gives what sketch mode draws for it.
struct SketchPointer {
  std::function<bool(const CommandState&)> takes;
  std::function<SketchPointerAnswer(const SketchPointerEvent&, const CommandState&,
                                    const std::function<void(const QString&, const QString&)>& choose)>
      event;
  std::function<std::vector<SketchGuide>(const CommandState&)> guides;
};

// A labelled, non-interactive point from a successful feature preview,
// in design coordinates (for example a pattern's inferred anchor).
struct PreviewMarker {
  QString label;
  gp_Pnt point;
  // A way it points: drawn as a short arrow from the point that way, no
  // label shown (a construction plane's normal, mitcad#2048); none: a
  // labelled point. A datum preview's markers are in the coordinates of
  // the datum's component, placed as the datum is.
  std::optional<gp_Dir> direction{};
  // A pick's marker (CommandDef::pickMarkers, hoverMarker; mitcad#3467):
  // the selection input whose colour it takes, as the panel's swatch shows
  // it; empty: a preview's marker in the markers' own look.
  QString input{};
  // A pick's marker of what a click would take (CommandDef::hoverMarker):
  // drawn hollow in the input's hover colour.
  bool provisional = false;
  // A pick's marker where a click gives the input nothing
  // (docs/ui-conventions.md "Where the next one would go", mitcad#4873: a
  // Ctrl + click of Hole off the face of its holes): drawn in the view's
  // error colour (ColorRole::ErrorBorder) instead of the input's, its
  // label the reason in words. Logged with " refused".
  bool refused = false;
  // With a direction: the label drawn as a caption beside the arrow, so
  // that it reads as information, not as a handle (Plane Along Path's
  // "Plane normal", mitcad#3529); off: the arrow alone.
  bool captioned = false;
  // With captioned: the caption's text where it is not the label, which
  // the log keeps (a construction plane's normal, logged as "normal" and
  // captioned Plane normal, mitcad#3895); empty: the label.
  QString caption{};
  // With a direction, in a preview: left out while a drag arrow of the
  // command shows the same direction at the point (arrowShowsWay,
  // mitcad#6564: a plane's normal under Offset Plane's Distance arrow).
  bool unlessArrow = false;
  // In a preview: its name in the log where that is not the label (a mount
  // frame's own name, "end_a", labelled End A, mitcad#6920); empty: the label.
  QString logged{};
  // In a preview: a size the feature came out with, drawn as a dimension
  // from the point to here with the distance in a box (a Contour Flange's
  // finished straights, mitcad#7307); the label is its name in the log. No
  // direction with it.
  std::optional<gp_Pnt> measuredTo{};
};

// An InputNote action's "icon" that shows it as a link (mitcad#655): after
// the text buttons on their line, else on a row of its own.
inline QString linkActionIcon() { return QStringLiteral("__link"); }

// A line a command draws over the view (CommandDef::viewZones, mitcad#3997:
// Place Component's cells under the pointer and under a drag): its points
// in the design, in the colour of `role` as the view shows it; `closed`
// joins the last point to the first, `filled` also fills it faintly.
struct ViewZone {
  std::vector<gp_Pnt> points;
  ColorRole role = ColorRole::Hover;
  bool closed = true;
  bool filled = false;
  // A filled zone's opacity (0-1).
  float fill = 0.22F;
  // Its name drawn beside it (a CAM height plane's, "Clearance Z15"); none
  // when empty.
  QString label;
  // The value input its name drags (Manipulator::byName); empty: none.
  QString key{};
  friend bool operator==(const ViewZone& a, const ViewZone& b) {
    if (a.role != b.role || a.closed != b.closed || a.filled != b.filled || a.fill != b.fill ||
        a.label != b.label || a.key != b.key || a.points.size() != b.points.size()) {
      return false;
    }
    for (std::size_t i = 0; i < a.points.size(); ++i) {
      if (!a.points[i].IsEqual(b.points[i], 1e-9)) {
        return false;
      }
    }
    return true;
  }
  friend bool operator!=(const ViewZone& a, const ViewZone& b) { return !(a == b); }
};

// Where a left drag a command takes on its own plane is
// (CommandDef::planeDragged, mitcad#3997): pressed (whether it takes the
// drag), moved past the click distance and on, let go, or cut off
// (Escape, another window taking the mouse, a release without a drag).
enum class PlaneDragPhase { Pressed, Moved, Finished, Cancelled };

// What a note row shows (InputDef::Type::Note, mitcad#655): a short text,
// wrapped, never clipped, and the buttons under it by their texts (3D
// Print's "[Import from Slicer…] plate.3mf imported", its link beside the
// button). A row with neither is hidden.
struct InputNote {
  QString text;
  QStringList actions;
  // An action's small icon (app/icons), by its index: shown as an icon
  // button on the text's line with the action's text as its tooltip (3D
  // Print's Edit pencil); none: a button under the text; linkActionIcon():
  // a link on the text's line (3D Print's own settings: each body's name).
  QStringList icons;
  // The text on one line, elided, its whole text the tooltip (mitcad#655:
  // 3D Print's Materials summary); else wrapped.
  bool oneLine = false;
  // A notice under the text and its icon buttons, at its level
  // (mitcad#1062: 3D Print's note under its material rows says which materials name no
  // preset of the slicer, a warning): an error or a warning in the level's
  // highlight box with its icon and word, as the panel's message
  // (docs/ui-conventions.md, "Messages and severity"); any other level
  // plain grey text. Empty: none.
  QString notice{};
  NoticeLevel noticeLevel = NoticeLevel::Information;
  // What the row is about in the view (mitcad#1643: Send to Slicer's
  // filament change at a plane or a face), painted while the pointer is
  // over the row: `places` as a notice's places (mitcad#1327,
  // DocumentHost::hoverNoticePlaces), `hover` highlighted as the items
  // they are (a construction plane, a face). Empty: nothing; a frontend
  // that cannot tell the pointer over a row paints nothing.
  QJsonArray places{};
  Selection hover{};
  // A line chart under the text (mitcad#3354: Load–Displacement's curve,
  // NoteChart.hpp); none without points.
  NoteChart chart{};
  // A table between the notice and the chart (mitcad#6123: a flow study's
  // numbers and its kept results side by side, NoteTable.hpp); none without
  // lines.
  NoteTable table{};
  // A dimensioned figure under them (mitcad#6571: the Weld panel's section
  // with the size each field sets, NoteFigure.hpp); none without areas.
  NoteFigure figure{};
  // What each line of the table is about in the view (mitcad#6149: a
  // support of a load case's reactions), by the line's place: highlighted
  // while the pointer is over the line, instead of the row's own `hover`.
  // Shorter than the table: the lines after it are about nothing.
  QVector<Selection> lineHover{};
  // What the session log says in the text's place: the new lines of a list
  // that grows while it is shown (mitcad#7002: Convergence during a solve),
  // which would else be logged whole each time. Empty: the text.
  QString log{};
  // The actions that cannot be done now, by their index: their buttons stay
  // where they are, disabled (mitcad#7196: Move Up of a list's first row).
  // A frontend that cannot disable them shows them enabled; the command
  // then does nothing.
  QList<int> unavailable{};

  bool isEmpty() const {
    return text.isEmpty() && actions.isEmpty() && notice.isEmpty() && chart.isEmpty() && table.isEmpty() &&
           figure.isEmpty();
  }
};

// A mark in a value field (InputDef::markFor, mitcad#980: a Hole field
// that no longer follows the screw size): a small icon (its name in
// app/icons) in the field, `tooltip` saying why; with an `action` (its
// name, "Reset to size") a click on the icon does it (InputDef::onMark).
// No mark when the tooltip is empty.
struct FieldMark {
  QString tooltip;
  QString icon;
  QString action;

  bool isEmpty() const { return tooltip.isEmpty(); }
  bool operator==(const FieldMark& other) const {
    return tooltip == other.tooltip && icon == other.icon && action == other.action;
  }
  bool operator!=(const FieldMark& other) const { return !(*this == other); }
};

// A small icon beside an option of a drop-down (InputDef::choiceIcon,
// mitcad#655): its name in app/icons (none when empty) and what hovering
// over it says.
struct ChoiceIcon {
  QString icon;
  QString tooltip;
};

// An option of a choice as its picker lists it (InputDef::choicePicker,
// mitcad#1108): under a heading (none when empty), by a short label
// (empty: the option's own) with a small tag at its right; the search
// also matches `search`.
struct ChoicePickerRow {
  QString value;
  QString heading;
  QString shortLabel;
  QString tag;
  QString search;
};

// A choice whose value starts with this is a heading of the options after
// it (mitcad#655: 3D Print's places, Built-in, My library, ...), shown as
// a small line in the secondary text's colour that cannot be chosen
// (makeChoiceHeading); a frontend without headings lists it, and choosing
// it changes nothing. A heading may be the input's
// value, as a state rather than an option: the closed field then shows
// its label (with a picker, its row's short label, the label the
// tooltip), and a picker does not list it (mitcad#1141: Send to Slicer's
// material rows show what their bodies print with; a material chosen is
// given to them, and the row shows them again).
inline QString choiceHeadingPrefix() { return QStringLiteral("__heading/"); }

// A choice whose value starts with this is a separator line between the
// options (mitcad#828: 3D Print's New printer… / New process… stands apart
// from the profiles above it). Its label is empty; it cannot be chosen and
// the keyboard skips it. A script that chooses it is refused.
inline QString choiceSeparatorPrefix() { return QStringLiteral("__separator/"); }
inline bool isChoiceSeparator(const QString& value) { return value.startsWith(choiceSeparatorPrefix()); }

// How a value whose unit the design gives is kept for every design
// (InputDef::toKept, fromKept): the field's text to its kept one and back, in
// the panel's state (a stiffness has another unit per area).
struct KeptText {
  std::function<QString(const QString& text, const CommandState& state)> keep;
  std::function<QString(const QString& kept, const CommandState& state)> start;
};

// One input of a feature command's panel.
struct InputDef {
  enum class Type {
    Selection,
    Value,
    Choice,
    Check,
    Flip,
    Text, // plain text, not evaluated (names, thread designations)
    CutTargets, // persistent assembly-cut scope and preview-fed checklist
    List, // rows of the `children` inputs (fillet sets, hole positions)
    Note, // a line of text and its buttons, no value (noteFor, onNoteAction)
  };

  Type type = Type::Value;
  QString id;    // key in the command state
  QString label; // shown in the panel
  QString tooltip;

  // Selection: what the input accepts and how many (max 0: any number).
  SelectFilter filter;
  std::function<bool(const SelectionItem&)> test; // beyond the filter
  // Selection: kinds taken from what was selected before the command (and
  // offered so by the view's context menu) beyond `filter`, in the form
  // `convert` gives them, which `filter` takes; the view still picks only
  // `filter`'s kinds (a member's edge selected before names the member,
  // as its body, while clicks pick its faces, mitcad#522).
  SelectFilter alsoTakes;
  // Mesh bodies and their faces (item.geometry "mesh": triangles without
  // surfaces) are not taken: the operation needs surfaces (mitcad#399).
  bool refusesMeshes = false;
  // Selection of edges: also an opening of a surface body, picked by one of
  // its free edges (openingEdgeItem, mitcad#1927: Patch, the surface
  // features' edges); other inputs never take such an item.
  bool takesOpenings = false;
  // Outline picks (AF3b P3: the milling Contour's Outlines, 2D Chamfer's
  // Edges, Pocket's and Adaptive Clearing's Areas): edges win farther
  // from the pointer (OcctViewer::setEdgesFirst, kOutlineEdgeSensitivity),
  // the face only where no edge is near.
  bool edgesFirst = false;
  // The check that decides how such an input keeps a picked free edge
  // (mitcad#1955, Whole Opening): on, as its whole opening
  // (wholeOpeningItem); off, as the single edge (freeEdgeItem). Empty: the
  // whole opening always.
  QString wholeOpeningCheck;
  // Such an input keeps a picked free edge as that single edge, never as
  // its whole opening (mitcad#2820: Surface Sweep's Path, Surface Loft's
  // Rail, whose edges run end to end; Measure's Selection 1 and 2,
  // mitcad#6374; withFreeEdges).
  bool freeEdgesOnly = false;
  int min = 1;
  int max = 1;
  // Selection: its `max` while the panel edits a feature, when not -1
  // (mitcad#2670: Axis Through Cylinder/Cone/Torus takes several faces
  // for new axes, one axis each, and one face in an axis's edit).
  int editMax = -1;
  int maxWhen(bool editing) const { return editing && editMax >= 0 ? editMax : max; }
  QColor color; // highlight colour; the palette's next when invalid
  // The order of the picks matters (loft sections): the panel lists them
  // with buttons that move them.
  bool ordered = false;
  // A pick of an item already selected keeps it (and still reaches
  // onPick): a face clicked again adds another hole position.
  bool keepOnRepick = false;
  // A pick of an item already selected that chooses something else on it
  // than the pick kept (mitcad#8128: Blend Curve's ends on the runs of one
  // curve feature): it is kept and reaches onPick, instead of being taken
  // out.
  std::function<bool(const SelectionItem&, const CommandState&, const CommandContext&)> repickChooses;
  // Selection that needs no pick (min 0): whenever a choice shows it, it
  // takes the next picks, as an empty input that needs one does
  // (mitcad#2565: Align Point Cloud's Point Pairs, whose clicks on a cloud
  // are no picks).
  bool activeWhenShown = false;
  // Selection of many picks that change only how often the feature repeats
  // what it does (mitcad#7526: Hole's Sketch Points): the picks after the
  // first are previewed together once they pause, not one by one, and a
  // click while a preview computes stops it, so that the click is taken at
  // once. OK computes the picks there are, as ever.
  bool previewOnPause = false;
  // Selection that needs no pick (min 0) but takes the picks while it is
  // empty, as an input that needs one does, when no input before it needs
  // picks: an optional input the command usually starts with (mitcad#4619:
  // Draft's Plane, which Fixed Edges and a Pull Direction make optional).
  bool picksWhileEmpty = false;
  // Selection of one item: while its pick is gone from the model (its body
  // or the face, edge or vertex of it, a linked design read again), it
  // needs a pick as an empty one does: an edit opens with it taking the
  // clicks, and the picks go on to it (mitcad#7366: a joint's broken origin
  // B, whose hole origin A refused as it is on B's component).
  bool repicksWhenGone = false;
  // Selection: takes the next picks when the command starts with the
  // first shown selection input full of what was selected before the
  // command, every input that needs picks has them, and this one is shown
  // and has room (mitcad#3168: Measure's Selection 2 after a face selected
  // before I). Without it the first input stays active and a click
  // replaces, removes or is refused. An input filled by the command itself
  // (a preselect hook's first body) is no selection made before it.
  bool activeAfterPreselection = false;
  // Selection: `onPick` also runs for each item a selection made before
  // the command puts in it, as for a click (mitcad#3168: Length's mode from
  // the component, Shaft Spline's teeth from the face).
  bool onPickPreselected = false;
  // Selection of sketch profiles that are evaluated together: the letters
  // of a sketch text, once they are all picked, are one entry, the text
  // (mitcad#7368, framework/TextProfiles.hpp), and a frame around it leaves
  // the openings in its letters open; while it says so. Unset for an input
  // of one region per entry (loft sections, a new sheet's Face).
  std::function<bool(const CommandState&)> wholeTexts;
  // The form a pick is kept in (a face stands for the feature that made it).
  std::function<SelectionItem(const SelectionItem&)> convert;
  // The form a pick is kept in that depends on the state and the model,
  // in place of `convert` for picks, a selection made before the command
  // and a script's items (takenIn): Move/Copy's Components keeps a body
  // clicked as the occurrence placed in the move's component on the
  // body's path (mitcad#1891). `convert` stays the form without them
  // (takes(), the context menu's offer).
  std::function<SelectionItem(const SelectionItem&, const CommandState&, const CommandContext&)> convertNow;
  // Called after a pick was taken, with the item as picked (with `at`).
  std::function<void(const SelectionItem&, CommandState&, const CommandContext&)> onPick;
  // Selection: the Delete key is OK while this input takes the picks and
  // this says so (mitcad#3366: Remove Region's Triangles, once a triangle
  // is picked, removes them as Enter does), unless a field is being typed
  // in. Anywhere else, and while it says no, Delete is what it was; the
  // shortcut table is not changed.
  std::function<bool(const CommandState&)> deleteApplies;
  // Occurrences to draw as ghosts for an item of the input (mitcad#147):
  // paths of uids from the root, `O1/O4`, with the occurrences inside them,
  // or ownBodiesGhost(path) for an occurrence's own bodies only
  // (framework/ViewGhosts.hpp, mitcad#2027). Their bodies are see-through and
  // not pickable, and so are the highlights on them, while the item is in
  // the input and the input does not take picks itself; a later input then
  // picks what lies behind them. Called with each item, the state (a list
  // row's for an input of a row) and the model, whenever the selections or
  // the active input change: a command can stop naming them (Joint: once
  // origin B is picked, the preview shows A where the joint puts it).
  std::function<QStringList(const SelectionItem&, const CommandState&, const CommandContext&)> ghosts;
  // The hover shows the whole tangent chain of an edge or face of a body
  // of these kinds (mitcad#290; the model's `tangent_chains` query) while
  // the command's check input `chainCheck` is on: what the operation will
  // take with the pick. Picks stay the item clicked.
  SelectFilter chainKinds;
  QString chainCheck;
  // Set: the chain is shown only while it says so as well (mitcad#2438:
  // Press Pull's faces continued Straight or Along the Walls take no chain).
  std::function<bool(const CommandState&)> chainWhen;
  // What it takes now, following the other inputs (mitcad#394: BUILD's
  // planes and other faces only in a ground placement, a profile's faces
  // otherwise): the kinds (within `filter`) and a test with the state,
  // beside `test`. The hover highlights only what they take, the origin's
  // planes show only while the kinds have planes, and the active input
  // takes them again when they change.
  std::function<SelectFilter(const CommandState&)> filterNow;
  std::function<bool(const SelectionItem&, const CommandState&)> testNow;
  // Construction planes and axes are hidden while the input is active and
  // takes none now (BUILD's side and end placements); shown again when it
  // takes them, another input is active or the command ends.
  bool hidesConstruction = false;
  // A Shift + click that this input takes is also the command's OK
  // (mitcad#451: BUILD's placements, "Shift+click places at once"): the
  // pick, then OK as Enter would press it. Only for an input of one item
  // (max 1), where Shift adds nothing to a selection; Ctrl + Shift and a
  // window selection stay what they are. A pick OK refuses stays as a
  // plain click leaves it.
  bool shiftClickApplies = false;
  // Selection: also takes the origin plane, axis or point of a component
  // other than the active one, picked from that component's Origin folder
  // in the Browser at its occurrence, and the root's origin while another
  // component is active (mitcad#6000: the joint family's origins, whose
  // sides carry their occurrence path). Other inputs refuse them
  // (CommandHost::originRefusal, mitcad#3322); a loaded origin item of
  // such an input keeps its occurrence, the empty one the root's.
  bool takesOtherOrigins = false;
  // Selection of one item (max 1) that also holds several items of one of
  // these kinds, added by Ctrl + click (Cmd + click on macOS) (mitcad#4419:
  // Measure's Selection 1, several edges or sketch curves and their Total
  // length). While the input is shown and empty or holding only items of
  // the clicked item's kind, a Ctrl + click on an item of these kinds that
  // it takes adds the item to it, or takes it out when it is there,
  // whichever input takes the picks then; afterwards the picks go on as
  // after a click into it (to the next input with room once it is full).
  // A plain click, Ctrl + Shift and a window selection stay what they are;
  // a Ctrl + click on another kind is a plain click. withCtrlAdds(). A
  // chain of the command (CommandDef::ctrlClickChains, mitcad#5069) whose
  // second input holds a pick takes the Ctrl + click first.
  SelectFilter ctrlAddsKinds;
  // Selection with ctrlAddsKinds: what a Ctrl + click (Cmd + click on
  // macOS) on an item of those kinds makes of the picks while the input
  // holds items of another kind (mitcad#5421: Measure's Selection 1
  // holding faces, an edge of their boundary clicked, becomes the edges of
  // that edge's boundary loop). Called with the item clicked, the state
  // and the model; the picks it gives replace the input's, and none leaves
  // the click a plain click, as without it. withCtrlClickTurns().
  std::function<std::optional<Selection>(const SelectionItem&, const CommandState&, const CommandContext&)>
      ctrlClickTurns;
  // Selection: the picks by name, which the panel shows instead of their
  // count (Combine's tools in occurrences: "Screw:1, Screw:2", mitcad#544);
  // empty: the count. Called with the picks, the state and the model
  // whenever a selection changes.
  std::function<QString(const Selection&, const CommandState&, const CommandContext&)> itemsText;
  // Selection: the same picks in words for the panel where itemsText names
  // them by ids for the log (mitcad#1741: a 3D sketch's route, "5 curves of
  // 3DSketch1"); unset: the panel shows itemsText.
  std::function<QString(const Selection&, const CommandState&, const CommandContext&)> itemsWords;
  // Selection: what an empty row's button says instead of "None", with the
  // colour of its swatch then (mitcad#656: an empty Align is Reference 1,
  // in Reference 1's green); an empty text: "None" and its own colour.
  std::function<std::pair<QString, QColor>(const CommandState&)> emptyShows;
  // Selection of the bodies an operation acts on, where none picked is an
  // automatic scope (mitcad#3545: a Join's or Cut's Local Bodies, Hole's
  // Objects to Cut, Rib's, Web's and Emboss's Objects): the empty chip
  // says "All eligible bodies" (targetScopeText), and the ▸ beside it
  // opens this row's own list under it, apart from the lists of the other
  // inputs (PanelPicksState, closed in each new panel, mitcad#4783): the
  // scope while none is picked, else the picks by name with its ✕.
  // withTargetScope().
  bool targetScope = false;
  // Selection: its picks only say where a creation command's part goes
  // (the placement input, mitcad#656): the view's context menu offers the
  // command under More for them, as for a face or a plane.
  bool places = false;
  // Selection: planes by their depth (OcctViewer::setPlanesByDepth): while
  // a component is active, its pick priority does not put the origin's
  // planes before nearer faces of other components, so a face in front of
  // an origin plane is the pick (an extent's object, mitcad#762).
  bool planesByDepth = false;
  // Selection: sketches behind the bodies (OcctViewer::setSketchesBehind,
  // mitcad#869): a sketch's curves and points under the cursor come after
  // the bodies' faces, edges and vertices there, except those of the sketch
  // that sketch mode edits (Measure's Faces, Edges and Vertices).
  bool sketchesBehind = false;
  // Selection: sketch curves behind the sketch regions
  // (OcctViewer::setCurvesBehindProfiles, mitcad#3447): an input that takes
  // profiles and sketch curves both picks a region under the cursor before
  // a curve there (Revolve's, Sweep's and Loft's Profiles: a path or rail
  // across a profile, a small circle's own curve).
  bool curvesBehindProfiles = false;
  // Selection: also the closed flat loops of the shown 3D sketches out of
  // their sketch planes (mitcad#7383): the window draws them as profiles,
  // which a click inside picks, only while such an input takes the picks
  // (MainWindow::followSpatialLoops). The command writes one as the profile
  // of curves it is (cmd::spatialLoopEntries), never as a region.
  bool spatialLoops = false;
  // Selection: a sketch text's outline behind its own letters and counters
  // (OcctViewer::setTextOutlinesBehindLetters, mitcad#4339): an input that
  // takes a text's outline as the whole text (Extrude's and Emboss's
  // Profiles) picks the letter or counter under the cursor before the
  // outline around it; the outline is picked from outside the letters.
  bool textOutlinesBehindLetters = false;
  // Selection of one whole sketch that the command shows for its time
  // (mitcad#5378: Extrude's Sketch): the sketch it holds as the command
  // starts is shown with those of the other inputs' picks (view/
  // CommandSketches.hpp), and when it comes to hold another sketch the one
  // before, shown only for the command, hides again (unless another
  // input's picks are of it) and the new one shows; the view's picks then
  // come from the sketches shown, as always (CommandHost::picksChanged).
  bool showsSketch = false;
  // Selection: while it takes picks, the regions of the sketch this names
  // in the state come before other sketches' regions under the cursor
  // (OcctViewer::setProfilesOfFirst, mitcad#5378: Extrude's Profiles and
  // the Sketch's sketch, where sketches made of the same curves lie on top
  // of each other); empty: no sketch first.
  std::function<QString(const CommandState&)> profilesFirstOf;
  // Selection: also the x and y axes of the sketch that sketch mode edits
  // (mitcad#876: Mirror's line), which the view does not show: sketch mode
  // picks them where no entity of the sketch is nearer, as their pick ids
  // (axisPick(): "x_axis", "y_axis"), also where the model made the line.
  // Other inputs never get them.
  bool sketchAxes = false;
  // Selection of a point in the sketch that sketch mode edits, picked with
  // the sketch's snaps (mitcad#1563: Move/Copy's Origin and Target Point):
  // while the input is active, sketch mode snaps the pointer as the
  // drawing tools do and a click picks the point it snapped to, or the
  // place (sketch::placePick, "@x,y") where it snapped to no point (a
  // curve's middle, a quadrant, a crossing, the grid).
  bool sketchSnaps = false;
  // With sketchSnaps in a 3D sketch (mitcad#6144: Move/Copy there): what
  // else than `filter` the snaps find in the view (bodies' vertices, edges
  // and faces, other sketches' geometry, construction points). The view
  // picks it for them; the input itself never takes it.
  SelectFilter snapKinds;
  // Selection of bodies the command consumes (Combine's tools without Keep
  // Tools, mitcad#561): while the input is active, a picked body that the
  // preview removes stays drawn where other occurrences show it, as a tool
  // overlay (BodyDisplay::Style::Tool, CutTool for a cut: neutral) that a click
  // picks, so that the same body can be picked in another occurrence.
  bool toolOverlays = false;

  // Value: an expression with units, as text.
  ValueKind valueKind = ValueKind::Length;
  QString defaultText;
  // The model's printed-fit table supplies this field's initial name.
  // Empty for ordinary fields; used only for a new command's defaults.
  QString printedFitFeature;
  // Value: a new feature's panel starts with what was given in the field
  // on the command's last OK, from any design, instead of `defaultText`
  // (mitcad#1028, framework/RememberedValues.hpp: Fillet's Radius); the
  // default when nothing is kept or it does not evaluate in the design.
  // Choice: likewise the option chosen, instead of `defaultChoice`, when
  // the choice offers it (mitcad#1868: Flange's Measured and Position).
  // Check: likewise on or off (mitcad#3642: Extrude's Manual Profile
  // Selection), instead of `defaultChecked`.
  // For a list's input, the first row's value is kept. Editing a feature
  // and Cancel keep nothing.
  bool remembered = false;
  // Value, choice or check: offers right-click › Make Default (D16,
  // framework/PanelDefaults.hpp) unless false (CAM's Setup, Machine and
  // Tool: the command picks them from the design).
  bool makeDefault = true;
  // Check or choice that shows a saved setting itself (mitcad#4700:
  // Project's Project the Face's Edges into a Sketch on a Face and
  // Geometry Type): Repeat and the settings kept with a size leave it as
  // the panel starts it, so that no older panel's value comes back and
  // is saved again. withoutRepeat().
  bool notRepeated = false;
  // Value: the field that gets the keyboard when the panel hands it to
  // the values (mitcad#338), in place of the first visible one, while it
  // is shown (mitcad#2098: Flange's Length before its Angle). The rows keep
  // their order.
  bool keyboardFirst = false;
  // Value: a length default that is a standard size (a thread's pitch, a
  // gear's module, a filament's diameter) keeps its text in every design;
  // other length defaults are shown in the design's unit, as a sensible
  // value of it (mitcad#1165, framework/LengthUnits.hpp).
  bool exactDefault = false;
  // Value: a length default shown in the design's unit at the same length
  // rather than as a sensible value of the unit (mitcad#3032: a plain
  // Hole's 6 mm Diameter is 0.2362204724 in, framework/LengthUnits.hpp
  // sameLengthText); not with exactDefault.
  bool sameLengthDefault = false;
  // Value, not a length: a default whose unit the design gives (mitcad#7321:
  // a fluid temperature of 20 °C is 68 in a design in inches): `defaultText`
  // as a design of this length unit starts it; as it stands when unset.
  std::function<QString(const QString& defaultText, const QString& lengthUnit)> defaultInUnit;
  // Value, a length: an independently entered distance (mitcad#3245:
  // Extrude's, Press Pull's, Chamfer's, Offset Face's and Offset Plane's
  // Distance). A new feature's panel starts it at Preferences › General ›
  // Default distance when one is set (framework/DefaultDistance.hpp), ahead
  // of its remembered value; at its own default when none is set or the
  // distance is below the field's smallest value (stepMinimum). Not for a
  // value derived from geometry, one that follows another input, or a size
  // a standard or the tool's specification sets.
  bool defaultDistance = false;
  // The preference the input's value or starting value comes from
  // (mitcad#3246: a PreferenceLink's id, framework/PreferenceLinks.hpp):
  // the card's title row settings button opens it (mitcad#5827,
  // settingsLinkOf, by its card-level link). Not needed for a
  // `defaultDistance` input (Default distance) or the Operation of a
  // command with `autoOperation` (Extrude starts with), which have theirs.
  QString preferenceLink;
  // A handle in the view that drags the value; none when it returns none.
  std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&)>
      manipulator;
  // Value: as `manipulator`, given also the shown preview's report (empty
  // while none is shown), for a handle placed where the model says
  // (mitcad#3144: a pattern's Direction arrows and Total Angle ring from
  // the original's place in `element_points`). Not with `manipulator`.
  std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&, const QJsonObject&)>
      previewManipulator;
  // Value: several handles that drag the value (mitcad#1747: an image's
  // four corners drag its Width), each named by its Manipulator::element
  // (0, 1, ...); asked also while the value is none (Manipulator::autoValue).
  // Also beside a `manipulator`, element -1 (mitcad#5529: Edit Form's
  // Transform, a plane square on its X Distance beside its arrow).
  std::function<std::vector<Manipulator>(const CommandState&, const CommandContext&)> manipulators;
  // Value with `manipulators`: called after a drag of handle `element` set
  // the value, before onChange, with the inputs as they were when the drag
  // began: sets the inputs that follow that handle (an image's corner: its
  // centre, so that the opposite corner stays where it was). With a single
  // `manipulator` too, `element` then -1 (mitcad#4553: a Free Move ring's
  // turn read into its X, Y and Z Angles). In a command with a dragMotion
  // it also sets the inputs its provisional motion is drawn from, so it
  // must not query the model there.
  std::function<void(int element, const CommandState& atStart, CommandState&, const CommandContext&)>
      onHandleDrag;
  // Value with a manipulator: called once a drag of its handle ended (the
  // mouse released, after the drag's last value; mitcad#5789: Joint's
  // offset that snapped flush takes the faces as its reference). Unset:
  // nothing.
  std::function<void(CommandState&, const CommandContext&)> onHandleReleased;
  // Text: toggles in the view (P9: a dot at each instance of a pattern)
  // from the shown preview's report; a click toggles the element's number
  // in the text ("2, 5": the suppressed ones). Selection: a click picks
  // `toggledItem` (mitcad#3379).
  std::function<std::vector<Manipulator>(const CommandState&, const CommandContext&, const QJsonObject&)>
      toggles;
  // With toggles: they are shown also while no preview is (called
  // with an empty report then), as Boundary Fill's dots of the closed
  // regions before any is picked (mitcad#2149): what they stand for comes
  // from the model's queries, not from the preview.
  bool togglesUnpreviewed = false;
  // Any input with toggles: they are shown only while it takes the picks
  // (mitcad#7161: the free pipe ends of Piping's Connect To, and those its
  // To can run to).
  bool togglesWhileActive = false;
  // Selection with toggles: the item a click on toggle `element` picks, as
  // a click on that item in the view would (taken, or taken out again when
  // the input has it), the input made the active one first (mitcad#3379:
  // Bend Order's numbered bend lines on a Flat Pattern shown in the view,
  // whose flat faces do not tell its bends apart). None: the click does
  // nothing. A text input's toggles change its numbers instead.
  std::function<std::optional<SelectionItem>(int element, const CommandState&, const CommandContext&)> toggledItem;
  // Any input with toggles: what a click on toggle `element` does, in
  // place of a text's numbers or a selection's item (the Setup panel's
  // points on the stock set its Work Zero; EditedRows::inView's marks
  // choose the row shown, mitcad#7196; Profile's points on the section
  // choose its Align, mitcad#7752).
  std::function<void(int element, CommandState&)> onToggle;

  // Choice: (value, label) pairs.
  QVector<QPair<QString, QString>> choices;
  QString defaultChoice;
  // Choice: options that follow other inputs (a thread's sizes follow its
  // standard, P9); `choices` when unset. The panel shows their labels as
  // given, not through the context Choice: the command translates its own
  // words and leaves the user's (a hole preset's name, mitcad#3934) as typed.
  std::function<QVector<QPair<QString, QString>>(const CommandState&)> choicesFor;
  // Called after the user changed an object, a selection, a choice, a value (typed, or dragged by
  // its handle) or a text: sets the inputs that follow it (a new thread
  // size takes its coarse designation; a length typed in BUILD detaches it
  // from its auto length, a search text narrows its picker).
  std::function<void(CommandState&, const CommandContext&)> onChange;
  // Value: called when the field is left or Enter is pressed in it (its
  // value committed, as a spin box without keyboard tracking takes it),
  // not at each key: what costs too much to follow the typing (Let It
  // Hang's Length resamples the hanging item, mitcad#1713) reads what this
  // keeps.
  std::function<void(CommandState&, const CommandContext&)> onCommit;
  // Choice: Tab, while the main window has the keyboard and the input is
  // shown, steps the choice to the next of these values (BUILD's auto
  // length: face, centre, through; mitcad#375). Shift+Tab still moves the
  // keyboard between the fields.
  QStringList tabCycle;
  // Choice: as tabCycle, values that follow the other inputs (BUILD
  // Connector's slots, mitcad#3654); used instead of tabCycle when set.
  std::function<QStringList(const CommandState&)> tabCycleFor;
  // Choice with a cycle: Tab steps it only while the 3D view itself has the
  // keyboard, once a press, so that Tab goes on through the panel's fields
  // (Edit Form's Display, mitcad#7440).
  bool tabInView = false;
  // Check, Flip or Choice: this plain key (a letter, no modifier) reverses
  // it, or takes a choice's next option (mitcad#7161: Piping's F steps
  // Connected End; logged `<command>: <key> steps <label> to <value>`), while
  // the pointer is over the 3D view and no field is being typed in, before
  // the window's shortcuts take it (BUILD Connector's F flips it,
  // mitcad#3654); logged `<command>: <key> reverses <label>`. 0: none.
  int viewKey = 0;
  // Selection of one item (max 1): Tab, while the main window has the
  // keyboard and the input is the active one, picks the next of these
  // items (after the one picked, the first when none is), so that Enter
  // takes it (mitcad#857: 3D Print's print bed faces to choose from, each
  // shown in turn). None, or an empty list: Tab as before.
  std::function<Selection(const CommandState&)> tabPicks;
  // Selection: a click on an item of the input's kinds that it does not
  // take shows this text in the status bar (logged "<command> <label>:
  // <item> not taken: <text>"); none, or an empty text: nothing
  // (mitcad#857: "Not one of the print bed faces: click a green face.").
  // The state is the input's scope, as the pick rule's (withPickRule): a
  // list row's state for a row's input (mitcad#3067).
  std::function<QString(const SelectionItem&, const CommandState&)> refusedHint;
  // Selection of faces: a face that refusedHint has words for hides the
  // faces behind it, so that a click on it tells the words instead of
  // picking a face out of sight through it, and the hover marks none there
  // (mitcad#7314: a round face in front of one for Mount Component).
  bool refusedFaceHides = false;
  // Selection: an item of the input's kinds that it does not take itself,
  // whose click goes to another selection input of the command (mitcad#8068:
  // a body's face clicked while Extrude's Profiles hold sketch profiles is
  // the extent's Object). The view offers such an item as one the input
  // takes; the input keeps the picks and its own items. When the first
  // preview with the item fails, the session takes the click back and says
  // the model's reason in the status bar, as for a refused pick. Not for the
  // inputs of a list's rows.
  struct RoutedPick {
    QString input; // the id of the input that gets the item
    // Whether a click on the item goes there now. Only items that input
    // accepts are asked about.
    std::function<bool(const SelectionItem&, const CommandState&)> takes;
    // What the click does, the 3D view's tooltip at the pointer; empty: none.
    std::function<QString(const SelectionItem&, const CommandState&)> tip;
    // The click: sets the inputs and returns what sets them back as they were
    // (false when the user changed them since); none when it changed nothing.
    std::function<std::function<bool(CommandState&)>(const SelectionItem&, CommandState&)> take;
  };
  std::optional<RoutedPick> routed;
  // Choice: a picture for each option (by its value) beside its label;
  // a null image for none (BUILD's connectors: the library's previews).
  std::function<QImage(const QString&)> choiceImage;
  // Choice: shown as a row of icon buttons, one per option (by its value:
  // the icon's name in app/icons), the chosen one pressed, instead of a
  // drop-down (BUILD's X / Y / Z direction, mitcad#394). A frontend that
  // has no such row shows the drop-down.
  QHash<QString, QString> choiceIcons;
  // Choice with choiceIcons: why an option cannot be chosen now, in words;
  // empty: it can. In the drop-down list that stands in for the icon buttons
  // (choiceListNames) it is disabled and says so in its tooltip.
  std::function<QString(const CommandState&, const QString&)> choiceRefused;
  // Choice with choiceIcons: the options' names, by value, as the drop-down
  // list shows them that stands in for the icon buttons while Preferences ›
  // Design › Use drop-down lists for command options is on
  // (ChoiceDropDowns.hpp, choiceListEntries; mitcad#7660), for options whose
  // label is a sentence that explains the icon (Build's "Spacing: repeated
  // at a center distance, …": Spacing); that label is then the entry's
  // tooltip. An option without one goes by its label. English source texts
  // of the context Choice, as the labels are.
  QHash<QString, QString> choiceListNames;
  // Choice: whether an option is offered in a state (unset: every one; a
  // Wall started on another body's face has no Lapped plates, mitcad#524):
  // its icon button hidden, or in a drop-down of fixed options the option
  // left out, the chosen one kept (mitcad#3376). A frontend without it
  // offers them all.
  std::function<bool(const CommandState&, const QString&)> choiceOffered;
  // Choice: a button beside the drop-down (`buttonText`, `buttonTooltip`)
  // that calls `onButton` with the input's state and the model (BUILD's
  // part picker, mitcad#418); beside a row of icon buttons (choiceIcons)
  // too, after the row (mitcad#5789: Joint's Animate and its Play). It
  // changes nothing itself; what it opens may choose an option later
  // through the main window
  // (DocumentHost::chooseInCommand, CommandSession::choose). A frontend
  // without such a button shows none.
  QString buttonText;
  QString buttonTooltip;
  std::function<void(const CommandState&, const CommandContext&)> onButton;
  // Or a button that fills in the panel's fields: called with the panel's
  // state to change (the speeds and feeds calculator's Calculate… writes
  // an operation's speeds); its values are evaluated and shown again.
  std::function<void(CommandState&, const CommandContext&)> onButtonEdit;
  // The button as a small icon (its name in app/icons) instead of its text,
  // the text then its accessible name (mitcad#655; Send to Slicer's Edit
  // pencil until mitcad#1134).
  QString buttonIcon;
  // A note row without a label in the field column, under the fields
  // above it, not across the panel (mitcad#655: 3D Print's Import from
  // slicer… and Overrides under Process).
  bool fieldColumn = false;
  // The button enabled only while this holds (mitcad#655: Send to
  // Slicer's Edit on Slicer default, until mitcad#1134); always when unset.
  std::function<bool(const CommandState&)> buttonEnabled;
  // The button's tooltip from the state instead of `buttonTooltip`
  // (mitcad#5789: Joint's Play names the motion it plays); an empty text
  // keeps `buttonTooltip`. Unset: `buttonTooltip` always.
  std::function<QString(const CommandState&)> buttonTooltipFor;
  // Choice: shown as a tile instead of the drop-down and its button
  // (BUILD's part, mitcad#427): the chosen option's picture, name and a
  // smaller line under it, from the state. A click on it, or Enter or Space
  // while it has the keyboard, calls `onButton` (BUILD: the part picker,
  // whose choice sets the input). It takes the keyboard by Tab only, so
  // that Enter after a click still confirms the command. A frontend without
  // tiles shows the drop-down and its button.
  std::function<ChoiceTile(const CommandState&)> choiceTile;
  // The tile's picture size in px (mitcad#3104, GitHub mitcad/Mitcad#1093):
  // 40 for a component's picture (BUILD), a line high (24) for a material's
  // or an appearance's swatch, whose name must stay readable beside it.
  int choiceTileImageSize = 40;
  // Choice: shown as a list of rows under these column headings instead of
  // a drop-down (Gear Pair's candidates, mitcad#656), the chosen row
  // selected; each option's label holds its columns separated by tabs. A
  // frontend without such a list shows the drop-down.
  QStringList choiceColumns;
  // The headings in a state, when they carry a value (Gear Pair's "Centre
  // distance 60 mm", mitcad#656); choiceColumns when unset.
  std::function<QStringList(const CommandState&)> choiceColumnsFor;
  // Choice shown as rows of columns: what an option (by its value) is
  // about in the view, painted while the pointer is over its row as a
  // notice's places (mitcad#1794: Project Again's edges that could take a
  // lost source's place; DocumentHost::hoverNoticePlaces). Unset or
  // empty: nothing; a frontend that cannot tell the pointer over a row
  // paints nothing.
  std::function<QJsonArray(const CommandState&, const QString&)> choicePlaces;
  // Choice shown as rows of columns: as high as its rows, two to six of
  // them, then it scrolls, and as wide as the panel with every column in it:
  // the column `fittedText` (-1: the widest one) takes the room the others
  // leave, and the widest are elided where they do not fit, the whole text the
  // tooltip (mitcad#7196: a list's rows, EditedRows::table;
  // FittedColumns.hpp). Else six rows high, every column as wide as its cells.
  bool fittedRows = false;
  int fittedText = -1;
  // List: called once the user added a row (its number from 0), the row's
  // defaults set, with the whole state (mitcad#7196: an extra rib's id,
  // kept beside its inputs; hidden texts of a row go with it as its inputs
  // do).
  std::function<void(CommandState&, int row)> onRowAdded;
  // List: called once the user removed a row (the number it had, from 0), with
  // the whole state: another list whose rows name this one's by their numbers
  // (mitcad#7998: a filter its driver group) follows here.
  std::function<void(CommandState&, int row)> onRowRemoved;
  // Choice shown as rows of columns: keys that do an action of the note row
  // `rowKeysNote` while the list has the keyboard (mitcad#7196: Insert adds
  // a section, Delete removes the chosen one): the key with its modifiers
  // (QKeyCombination::toCombined) and the action's index. An action whose
  // button is hidden or disabled does nothing. A frontend without them has
  // the buttons.
  QString rowKeysNote;
  QVector<QPair<int, int>> rowKeys;
  // Choice shown as a drop-down: a small icon beside each option (by its
  // value), its tooltip on the option (mitcad#655: the place of a printer,
  // a lock for Mitcad's own; mitcad#7112: a pattern's drawing). An option
  // without one keeps its label in line with the others'. A frontend
  // without icons shows the labels.
  std::function<ChoiceIcon(const QString&)> choiceIcon;
  // Choice shown as a drop-down: opened, a searchable picker instead of its
  // list (mitcad#1108: Send to Slicer's Printer and Process), a window
  // titled "<label> Picker" as wide as its names need. It lists the
  // options in their order with the rows' headings, short labels and tags
  // (an option without a row by its label, without a heading); the closed
  // field shows the chosen row's short label, its whole label the
  // tooltip. The options' pictures (choiceImage) are its rows' swatches
  // (mitcad#1141: Send to Slicer's materials). A frontend without such a
  // picker shows the drop-down.
  std::function<QVector<ChoicePickerRow>(const CommandState&)> choicePicker;
  // Note (mitcad#655): what the row shows in a state, and what a click on
  // its button `action` (the index in InputNote::actions) does, with the
  // row's state and the model; the panel shows the inputs again afterwards
  // (CommandDef::modelChanged first).
  std::function<InputNote(const CommandState&)> noteFor;
  std::function<void(int action, const CommandState&, const CommandContext&)> onNoteAction;
  // Note: a button that changes the panel's own values (idea A1, a
  // refusal's fix: "Use Bottom -5 mm"), by its index; the command's own
  // state (not a list row's), shown again as after a field's mark click.
  // Runs after onNoteAction when both are set.
  std::function<void(int action, CommandState&, const CommandContext&)> onNoteEdit;
  // Note: a line of the panel's message that the row's notice has as a line
  // of its own (InputNote::notice) is left out of the message while the row
  // is shown, and the row is brought into view in its place (mitcad#7424: a
  // milling operation's heights, with the button that puts them right).
  bool noteSaysMessage = false;
  // Value: also a box at the cursor in the view (BUILD's length), in step
  // with the panel's field: what is typed in either is the input's text.
  // With several, the box is the first shown one's, or the one whose
  // handle was dragged last (BUILD's tilt, mitcad#444).
  // The shown inspection's report may give the box another text while the
  // input's own is not typed: {"cursor": {"<key>": "742.5 mm"}}.
  bool cursorBox = false;

  // Check and Flip.
  bool defaultChecked = false;
  // Check: the default read when the panel opens, instead of
  // defaultChecked (mitcad#3836: Project with Options…'s Projection Link
  // from Preferences › Sketch).
  std::function<bool()> defaultCheckedNow;
  // Flip: an action, not a setting (mitcad#3416: Extrude's Flip Start
  // Offset): the button does not stay pressed and each click (or each set
  // by a script, true or false) calls onChange once, which changes other
  // inputs (reverses a value's sign); the state's check stays off, so
  // nothing of it is saved or remembered. A frontend without such buttons
  // shows a check box whose every change does the same.
  bool flipAction = false;
  // Check: shown as a small disclosure button with its label ("More",
  // mitcad#394) that opens the inputs below it whose `visible` follows it;
  // a frontend without one shows a check box.
  bool disclosure = false;
  // Check: shown as a small "fx" button, pressed while checked, with the
  // label as its tooltip (mitcad#1059: the Material and Appearance tools'
  // value bound to an option, usually besidePrevious); a frontend without
  // one shows a check box.
  bool fxToggle = false;
  // Choice: the size of each option's picture (choiceImage) in the
  // drop-down, in pixels (mitcad#1059: a material's swatch).
  int choiceImageSize = 48;
  // Choice: the options' pictures are masks (mitcad#2758: a font's "Ag"
  // sample): only their coverage counts, drawn in the colour of the text
  // beside them, which follows the theme and the row's state (maskIcon; on
  // macOS a template image).
  bool choiceImageMask = false;
  // Choice: the closed field keeps room for this many characters (of the
  // font's X) of the chosen option's label beside its picture and cuts a
  // longer label at its end, whole in the open list and the field's tooltip;
  // a form that wraps long rows then puts the field under its label where
  // the two do not fit side by side (mitcad#2758: Edit Text's font name
  // beside its sample and File…). 0: the drop-down's own sizing.
  int choiceShownLength = 0;

  // List: the inputs of a row, by their own ids (CommandState::row).
  std::vector<InputDef> children;
  QString addLabel; // the button that adds a row
  QString rowLabel; // "Set %1"
  int minRows = 1;
  // List: the preview leaves out a row whose selections are not all made
  // yet (an empty row, one with only its first pick) and shows the
  // complete rows; the panel still says what the row needs, and OK waits
  // for it (mitcad#1813: Constraint Set's rows). Without it a row that
  // waits for a pick takes the whole preview away.
  bool previewCompleteRows = false;
  // List: each row has Move up and Move down beside its remove button, for
  // rows whose order matters (mitcad#2506: a lathe setup's blocks of manual
  // G-code); CommandState::moveRow.
  bool orderedRows = false;
  // List of values and texts: a grid, as lathe CAM programs give a table
  // of points (a turning setup's points profile): the children's labels
  // once as the columns' headings, then each row on one line (its number,
  // a compact field per child, its remove button), the fields sharing the
  // panel's width, without their fx and step buttons (a parameter name
  // typed is still offered, and the right-click menu still inserts one).
  // An empty field shows what its child's autoText works out for its row
  // (CommandState::rowIndex) as its placeholder, without "Auto".
  bool gridRows = false;

  // Shown only while this holds (for a list's input: of its row's state).
  // Asked while a job computes the model too (a drag let go): one that
  // reads the design goes through cmd::askedWhenIdle (mitcad#7558).
  std::function<bool(const CommandState&)> visible;
  // Enabled only while this holds (mitcad#655: 3D Print's Printer and
  // Process with STL show disabled rather than hidden); frontends without
  // it show the row enabled.
  std::function<bool(const CommandState&)> enabled;

  // The label in a state, where it follows other inputs (a pattern's length
  // row says Spacing or Extent by its Distance Type, mitcad#545); `label`
  // when unset. A frontend that builds its labels once shows `label`.
  std::function<QString(const CommandState&)> labelFor;
  // Value: a number without a unit of its own that the design's unit gives
  // a meaning (mitcad#6478: a surface speed, in ft/min in an inch design).
  // Its text as Make Default and Repeat keep it, the same in every design,
  // and a kept text as this design's field has it; as typed when unset. The
  // state is the panel's (the inputs before this one while it starts), for a
  // unit that follows another input (mitcad#7325).
  std::function<QString(const QString& text, const CommandState& state)> toKept;
  std::function<QString(const QString& kept, const CommandState& state)> fromKept;
  // The tooltip in a state, where it follows other inputs (mitcad#4819:
  // Draft's Pull Direction, optional in Fixed Plane and needed in Parting
  // Line; mitcad#6458: a length in it in the design's unit); `tooltip` when
  // unset. On a value's or a text's field and on a check's box as on its
  // label. A frontend that builds its
  // tooltips once shows `tooltip`.
  std::function<QString(const CommandState&)> tooltipFor;

  // The tab of the command's panel the input is on (CommandDef::tabs, by
  // PanelTab::id); empty: above the tabs, always shown.
  QString tab;
  // The heading of a section above the row, shown and hidden with it: the
  // first input of a group of inputs (a thread's Extra clearance). In
  // sentence case; the Qt panel draws it as a flat folding heading
  // (docs/ui-conventions.md, Typography) whose section runs to the next
  // heading, or to a list that shows its own title. On a list it stands in
  // place of the list's own title.
  QString heading;
  // With `heading`: the heading in a state, where the section is about
  // what the state says (mitcad#7196: the tip's profile of a wing of one
  // section, the selected one's of several).
  std::function<QString(const CommandState&)> headingFor;
  // With `heading`: the section is folded when the panel opens while this
  // holds for the state it opens with (mitcad#2691: Split for Print Bed's
  // Print bed while the printer's bed is used); open when unset. Then it
  // stays as the user leaves it; an error under one of its inputs opens it.
  std::function<bool(const CommandState&)> headingFolded;
  // With `heading`: a line after the heading while the section is folded,
  // what its inputs give (the bed in use), read when the command starts,
  // when its inputs change and with the row notes; none when unset or
  // empty.
  std::function<QString(const CommandState&, const CommandContext&)> headingSummary;
  // With `heading`: a stable key (not translated, "cam_op.feeds") under
  // which the section's fold is remembered between openings (the user's
  // settings, panelSections/<key>): only a click on the heading saves it,
  // and a saved fold wins over headingFolded. Empty: not remembered.
  QString headingRemember;
  // With `headingSummary`: a line of the panel's message (as the model
  // gives it, before it is translated) that the folded section's line
  // already says, left out of the message while the section is folded
  // (mitcad#2691: Split for Print Bed's "No printer chosen: …" under its
  // Print bed line "… (no printer chosen)"); the timeline and the agents
  // keep it.
  std::function<bool(const QString& line)> headingSays;
  // List: each row's inputs on one line, without the row's name, the
  // inputs' labels as their fields' tooltips and accessible names, and
  // `rowJoiner` (a "→") between two fields (mitcad#2691: Table Pattern's
  // Column → Parameter); on lines of their own in a panel too narrow, as a
  // list of values is (ListLineLayout). Rows of values only are always so,
  // with their names and labels.
  bool rowsOnOneLine = false;
  QString rowJoiner;
  // List: its rows are the design's (mitcad#6149: a load case's, one per
  // load of the study), set by the panel: no name, no remove button, and
  // with rowsOnOneLine a child whose label follows its row (withLabel)
  // keeps the label before its field.
  bool fixedRows = false;
  // Shown on the line of the input before it, after its field and without
  // a label of its own (mitcad#656: a reference's distance beside the
  // edge it is measured from, Flip beside Offset), hidden and shown on
  // its own. A frontend without such lines shows it as a row of its own.
  bool besidePrevious = false;
  // Its field on a line of its own under its label, across the panel, so
  // that a long choice's text is whole at the panel's width (mitcad#1010:
  // Measure's Selection Filter). A frontend without such lines shows the
  // label beside the field.
  bool fieldBelow = false;
  // Check: its label is the box's own text, on a row across the panel, so
  // that a long label does not widen the labels' column and squeeze every
  // field beside it (mitcad#1162: Send to Slicer's Use the Open Slicer
  // Window took 69 pixels from each field, and Send as assembled went past
  // the panel's edge). A frontend without such rows shows the label
  // beside the box.
  bool textBeside = false;
  // Check with textBeside: the text beside the box wraps at the panel's
  // width instead of widening it, and a click on it toggles the box
  // (mitcad#4700: Project's Project the Face's Edges into a Sketch on a
  // Face). The box is named "box_<id>", its row's line "input_<id>". A
  // frontend without it shows the box's own text.
  bool textWraps = false;
  // Value: its handle stays in the view while the input is hidden (folded
  // away under More, mitcad#656: a placement's Offset and Angle).
  bool handleWhenHidden = false;
  // Value with handleWhenHidden: the view's value box of its handle opens
  // while the input is hidden too, the view being its only field
  // (mitcad#4873: each earlier hole's distances of Hole's Ctrl + clicks, a
  // list the panel never shows); the panel's field is not given the
  // keyboard after it. Without it a hidden input's box opens none
  // (mitcad#3917).
  bool viewBoxWhenHidden = false;
  // Value of a list's rows: its handles show in the row being edited only
  // (mitcad#4639: Points from Coordinates' X, Y and Z arrows): the row
  // whose field last took the keyboard, a row just added, else the last
  // row. A drag of such a handle edits its own row's value.
  bool handlesInEditedRow = false;
  // Selection: its field is in a window beside the panel, not a row of it
  // (mitcad#1800: Filament Change's To Object). The panel never draws it;
  // while it is shown (`visible`) it takes the view's picks when that
  // window makes it the active one (CommandSession::pickInWindow).
  bool windowPick = false;
  // Selection: never the command's first selection (primarySelection), the
  // one the selection made before the command fills and the view's context
  // menu offers the command for: a pick of a later mode only, hidden at the
  // start (mitcad#1965: Profile's Lines along sketch lines, ahead of its
  // At by clicks in the panel).
  bool notPrimary = false;
  // Selection: takes picks only once it is the active input by a click on
  // its row (or the input before it filled up): a selection made before the
  // command never goes to it, and the panel's start passes it by when it
  // picks the input that takes the first clicks (mitcad#3642: Extrude's
  // Sketch, which the command fills itself, ahead of its Profiles, which
  // keep the clicks). Its pick is drawn in the view only while it takes the
  // picks: a whole sketch drawn over the areas would take their clicks.
  // It takes no colour of the panel's palette order: it shows in the next
  // selection input's colour, and the inputs after it keep theirs. Set
  // with notPrimary.
  bool chosenByClick = false;
  // Selection that needs no pick (min 0): a reference the command measures
  // or works along, beside its own picks (mitcad#8215: Measure's
  // Direction). It takes picks only once its row is clicked: a selection
  // made before the command never goes to it, and the picks do not go on to
  // it when the input before it fills up. Once it has its pick, the picks go
  // back to the command's own inputs, the first with room or the last; a
  // click on empty space that clears those (CommandDef::emptyClickClears)
  // keeps it. Its pick is drawn all the while. withStandingReference().
  bool standingReference = false;
  // Text under the row, in grey, read after each preview that succeeded
  // (mitcad#656: Check Belt's belt length, nearest belt and travel, one
  // per line); none when empty.
  std::function<QString(const CommandState&, const CommandContext&)> rowNote;
  // That note's tooltip (mitcad#7662: the names behind Material's counts),
  // asked right after each `rowNote` that gave a text; none when empty.
  std::function<QString(const CommandState&, const CommandContext&)> rowNoteTip;
  // Selection: what the panel says while the input still needs items, in
  // place of "Select <label>." when it gives a text (mitcad#2194:
  // Profiles emptied by a whole sketch whose closed curves cross, which
  // says to click its areas).
  std::function<QString(const CommandState&, const CommandContext&)> missingText;
  // Value: may be left empty, which means the model works it out (mitcad#656:
  // "0 means automatic" made explicit); the empty field shows this text as
  // its placeholder, read after each preview that succeeded ("Auto (24.5
  // mm)", the worked-out value; "Auto" when it returns nothing). With a
  // `placeholder` the empty field shows that alone (mitcad#7237: a Tolerance
  // Stack's limit, whose empty field is no limit and nothing worked out).
  std::function<QString(const CommandState&, const CommandContext&)> autoText;
  // Value: whether the field's text, no value of its own, stands as it is:
  // no error, and no value given (mitcad#8084: a construction plane's own
  // width and height as its edit loaded them, "220 mm × 30 mm", which stay
  // while the field is left so). Asked before the text is evaluated.
  std::function<bool(const QString& text, const CommandState&)> keptText;
  // Value or Text: what the empty field shows, in the placeholder's
  // color (mitcad#2691: Table Pattern's Suppressed, "None —
  // click a dot to leave a row out"); none when empty.
  QString placeholder;
  // Text: the same read from the model, in an application panel too, as
  // autoFromModel's are (mitcad#6728: the name a support or a load gets while
  // Name is empty); in a list for each row, with the row's state (mitcad#7998).
  std::function<QString(const CommandState&, const CommandContext&)> placeholderText;
  // Value: `autoText` is the model's worked-out value also in an application
  // panel (CommandDef::accept), read after each preview while the model is
  // idle (mitcad#2792: a CAM operation's Bottom, the depth the model
  // resolves from the picks), and so is its rowNote (H1b: what Drill's Hole
  // Selection finds). An application panel reads no other autoText or
  // rowNote (3D Print's would read the design while its jobs compute it).
  bool autoFromModel = false;
  // Value with autoText: where the worked-out value comes from, read with
  // it ("Auto: the picked floor", mitcad#2813); the field's tooltip while
  // it says something, the input's own tooltip when it is empty.
  std::function<QString(const CommandState&, const CommandContext&)> autoSource;
  // Value: a mark in the field in a state (FieldMark, mitcad#980), and
  // what a click on it does: the field's input changed by it, the panel
  // shown again as after a choice (onChange's way). A frontend without
  // marks shows none.
  std::function<FieldMark(const CommandState&)> markFor;
  std::function<void(CommandState&, const CommandContext&)> onMark;
  // Value: the smallest value Up, Down and the wheel step the field to
  // (mitcad#1254, framework/ValueStep.hpp), in mm, degrees or as the
  // number (a quantity's 1); above it, not at it, with stepAboveMinimum (a
  // radius above 0). What is typed is checked by the model as before.
  double stepMinimum = -std::numeric_limits<double>::infinity();
  bool stepAboveMinimum = false;
  // Value: whether the steps stay above stepMinimum in a state, where that
  // follows other inputs (mitcad#3850: a Variable fillet's Radius and End
  // Radius step down to 0, a Constant one's stays above it); none:
  // stepAboveMinimum. stepAboveIn reads it.
  std::function<bool(const CommandState&)> stepAboveMinimumWhen;
  // Value: its own steps in a state (mitcad#7161: a fitting's angle by 45°,
  // finely by 5°, a flange's by its bolt holes), the step and the fine one
  // in mm or degrees; none, or a step of 0: the steps of 1, 10 and 0.1.
  // A ring of the input steps alike with Manipulator::ringStep.
  std::function<std::pair<double, double>(const CommandState&)> stepsFor;
  // How Up, Down and the wheel step the field in a state.
  ValueStepLimit stepLimitIn(const CommandState& state) const {
    ValueStepLimit limit;
    limit.minimum = stepMinimum;
    limit.above = stepAboveIn(state);
    if (stepsFor) {
      std::tie(limit.step, limit.fine) = stepsFor(state);
    }
    return limit;
  }
  // A slider beside a value field (mitcad#1713: Let It Hang's Damping), for
  // a unitless value: its range and the decimals a drag writes into the
  // field, which it sets as typing would; it follows the field's value. None
  // while the maximum is not above the minimum.
  double sliderMinimum = 0.0;
  double sliderMaximum = 0.0;
  int sliderDecimals = 2;
  // The slider's greatest value in a state, where it follows the results
  // (mitcad#6152: a thermal study's last time); none: sliderMaximum.
  std::function<double(const CommandState&)> sliderMaximumFor;
  int sliderToSteps = 1000; // up to there
  // A slider between two ends that follow the state (mitcad#7238:
  // Interference's Position along a motion), in the input's own measure
  // (mm, radians, a number). While the field is empty (autoText) its handle
  // stands at `resting`. `marked`: the stretches drawn in the warning color
  // along it (framework/MarkedSlider.hpp). A drag writes sliderText's text
  // into the field. Unset: the sliders above.
  struct SliderSpan {
    double least = 0.0;
    double most = 0.0;
    double resting = 0.0;
    std::vector<std::pair<double, double>> marked;
    bool operator==(const SliderSpan& other) const {
      return least == other.least && most == other.most && resting == other.resting && marked == other.marked;
    }
  };
  std::function<SliderSpan(const CommandState&)> sliderSpanFor;
  std::function<QString(double)> sliderText;
  bool hasSlider() const { return type == Type::Value && sliderMaximum > sliderMinimum; }
  // Text: a box of several lines (mitcad#2029: Edit Text's Text), a few
  // lines tall and growing with its content up to a limit, where Enter
  // starts a new line and Ctrl+Enter is OK; Tab still moves to the next
  // field. Its text keeps its line breaks as `\n`.
  bool multiLine = false;
  // Text: an equation curve's formula (mitcad#2237), the name of its
  // variable (`x`, `t`): the field suggests the design's parameters while
  // a name is typed, as a value field does, and its fx opens Edit Formula,
  // which takes the variable as a known name (`formula_help`'s
  // `variable`). Empty: a plain text field.
  QString formulaVariable;
  // The choice input whose value is what that variable is (mitcad#2264:
  // `none`, `length` or `angle`, `formula_help`'s `variable_unit`); empty:
  // a plain number.
  QString formulaVariableUnit;
  // The state's object with the units such a formula is read in when they
  // are not the design's, a copied curve's own (mitcad#6908):
  // {"length": "mm", "angle": "deg"}, `formula_help`'s `expression_units`.
  // The command that edits the curve sets it.
  static constexpr const char* kFormulaUnits = "expression_units";
  // Text or Note: what the user writes in it, or what the note says, is not
  // for agents (mitcad#6274: Add Comment's text and its images' names, which
  // an agent reads only once they are approved). Live MCP gives the input as
  // `withheld` without its text, its pictures have the field blank, and
  // ui_log leaves the text out. A note's buttons stay.
  bool privateFromAgents = false;

  InputDef& withTooltip(const QString& tip) {
    tooltip = tip;
    return *this;
  }
  InputDef& withFormulaVariable(const QString& variable, const QString& unitInput = QString()) {
    formulaVariable = variable;
    formulaVariableUnit = unitInput;
    return *this;
  }
  InputDef& withPrintedFit(const QString& feature) {
    printedFitFeature = feature;
    return *this;
  }
  InputDef& withRemembered() {
    remembered = true;
    return *this;
  }
  InputDef& withoutMakeDefault() {
    makeDefault = false;
    return *this;
  }
  InputDef& withoutRepeat() {
    notRepeated = true;
    return *this;
  }
  InputDef& withChosenByClick() {
    chosenByClick = true;
    notPrimary = true;
    return *this;
  }

  InputDef& withStandingReference() { // mitcad#8215
    standingReference = true;
    return *this;
  }
  InputDef& withKeyboardFirst() {
    keyboardFirst = true;
    return *this;
  }
  InputDef& withExactDefault() {
    exactDefault = true;
    return *this;
  }
  InputDef& withSameLengthDefault() {
    sameLengthDefault = true;
    return *this;
  }
  InputDef& withDefaultInUnit(std::function<QString(const QString&, const QString&)> start) {
    defaultInUnit = std::move(start);
    return *this;
  }
  InputDef& withDefaultDistance() {
    defaultDistance = true;
    return *this;
  }
  InputDef& withPreferenceLink(const QString& preferenceId) {
    preferenceLink = preferenceId;
    return *this;
  }
  InputDef& withHeading(const QString& text) {
    heading = text;
    return *this;
  }
  // A heading whose section may start folded, with its line while folded
  // (headingFolded, headingSummary).
  InputDef& withHeading(const QString& text, std::function<bool(const CommandState&)> folded,
                        std::function<QString(const CommandState&, const CommandContext&)> summary) {
    heading = text;
    headingFolded = std::move(folded);
    headingSummary = std::move(summary);
    return *this;
  }
  InputDef& withHeadingFor(std::function<QString(const CommandState&)> shown) {
    headingFor = std::move(shown);
    return *this;
  }
  InputDef& withHeadingRemembered(const QString& key) {
    headingRemember = key;
    return *this;
  }
  InputDef& withHeadingSays(std::function<bool(const QString& line)> says) {
    headingSays = std::move(says);
    return *this;
  }
  InputDef& withRowsOnOneLine(const QString& joiner) {
    rowsOnOneLine = true;
    rowJoiner = joiner;
    return *this;
  }
  InputDef& withFixedRows() {
    fixedRows = true;
    return *this;
  }
  InputDef& withAccepts(std::function<bool(const SelectionItem&)> extra) {
    test = std::move(extra);
    return *this;
  }
  InputDef& withoutMeshes() {
    refusesMeshes = true;
    return *this;
  }
  // The bodies an operation acts on, none picked: all eligible ones
  // (targetScope, mitcad#3545).
  InputDef& withTargetScope() {
    targetScope = true;
    return *this;
  }
  InputDef& withEdgesFirst(bool on = true) {
    edgesFirst = on;
    return *this;
  }
  InputDef& withOpenings(const QString& wholeCheck = QString()) {
    takesOpenings = true;
    wholeOpeningCheck = wholeCheck;
    return *this;
  }
  // Single free edges of surface bodies too, never their whole openings
  // (mitcad#2820).
  InputDef& withFreeEdges() {
    takesOpenings = true;
    wholeOpeningCheck.clear();
    freeEdgesOnly = true;
    return *this;
  }
  InputDef& withToolOverlays() {
    toolOverlays = true;
    return *this;
  }
  InputDef& withPlanesByDepth() {
    planesByDepth = true;
    return *this;
  }
  InputDef& withMultiLine() {
    multiLine = true;
    return *this;
  }
  InputDef& withPrivateFromAgents() {
    privateFromAgents = true;
    return *this;
  }
  InputDef& withSketchesBehind() {
    sketchesBehind = true;
    return *this;
  }
  InputDef& withCurvesBehindProfiles() {
    curvesBehindProfiles = true;
    return *this;
  }
  InputDef& withSpatialLoops() {
    spatialLoops = true;
    return *this;
  }
  InputDef& withTextOutlinesBehindLetters() {
    textOutlinesBehindLetters = true;
    return *this;
  }
  InputDef& withShowsSketch() {
    showsSketch = true;
    return *this;
  }
  InputDef& withProfilesFirstOf(std::function<QString(const CommandState&)> sketch) {
    profilesFirstOf = std::move(sketch);
    return *this;
  }
  InputDef& withVisible(std::function<bool(const CommandState&)> shown) {
    visible = std::move(shown);
    return *this;
  }
  InputDef& withEnabled(std::function<bool(const CommandState&)> on) {
    enabled = std::move(on);
    return *this;
  }
  InputDef& withLabel(std::function<QString(const CommandState&)> shown) {
    labelFor = std::move(shown);
    return *this;
  }
  InputDef& withKept(std::function<QString(const QString&)> keep, std::function<QString(const QString&)> start) {
    toKept = [keep = std::move(keep)](const QString& text, const CommandState&) { return keep(text); };
    fromKept = [start = std::move(start)](const QString& kept, const CommandState&) { return start(kept); };
    return *this;
  }
  InputDef& withKept(KeptText kept) {
    toKept = std::move(kept.keep);
    fromKept = std::move(kept.start);
    return *this;
  }
  InputDef& withTooltipFor(std::function<QString(const CommandState&)> shown) {
    tooltipFor = std::move(shown);
    return *this;
  }
  InputDef& withColor(const QColor& highlight) {
    color = highlight;
    return *this;
  }
  InputDef& withOrdered() {
    ordered = true;
    return *this;
  }
  InputDef& withConvert(std::function<SelectionItem(const SelectionItem&)> form) {
    convert = std::move(form);
    return *this;
  }
  InputDef& withConvertNow(
      std::function<SelectionItem(const SelectionItem&, const CommandState&, const CommandContext&)> form) {
    convertNow = std::move(form);
    return *this;
  }
  InputDef& withAlsoTakes(SelectFilter kinds) {
    alsoTakes = kinds;
    return *this;
  }
  InputDef& withPreviewOnPause() {
    previewOnPause = true;
    return *this;
  }
  InputDef& withActiveWhenShown() {
    activeWhenShown = true;
    return *this;
  }
  InputDef& withPicksWhileEmpty() {
    picksWhileEmpty = true;
    return *this;
  }
  InputDef& withRepickWhenGone() {
    repicksWhenGone = true;
    return *this;
  }
  InputDef& withDeleteApplies(std::function<bool(const CommandState&)> when) {
    deleteApplies = std::move(when);
    return *this;
  }
  InputDef& withActiveAfterPreselection() {
    activeAfterPreselection = true;
    return *this;
  }
  InputDef& withCtrlAdds(SelectFilter kinds) { // mitcad#4419
    ctrlAddsKinds = kinds;
    return *this;
  }
  InputDef& withCtrlClickTurns( // mitcad#5421
      std::function<std::optional<Selection>(const SelectionItem&, const CommandState&, const CommandContext&)>
          turn) {
    ctrlClickTurns = std::move(turn);
    return *this;
  }
  InputDef& withWholeTexts( // mitcad#7368
      std::function<bool(const CommandState&)> when = [](const CommandState&) { return true; }) {
    wholeTexts = std::move(when);
    return *this;
  }
  InputDef& withOnPickPreselected() {
    onPickPreselected = true;
    return *this;
  }
  InputDef& withOnPick(
      std::function<void(const SelectionItem&, CommandState&, const CommandContext&)> call,
      bool keep = true) {
    onPick = std::move(call);
    keepOnRepick = keep;
    return *this;
  }
  InputDef& withRepickChooses(
      std::function<bool(const SelectionItem&, const CommandState&, const CommandContext&)> call) {
    repickChooses = std::move(call);
    return *this;
  }
  InputDef& withManipulator(
      std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&)> handle) {
    manipulator = std::move(handle);
    return *this;
  }
  InputDef& withPreviewManipulator(
      std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&, const QJsonObject&)>
          handle) {
    previewManipulator = std::move(handle);
    return *this;
  }
  InputDef& withManipulators(
      std::function<std::vector<Manipulator>(const CommandState&, const CommandContext&)> handles) {
    manipulators = std::move(handles);
    return *this;
  }
  InputDef& withHandleReleased(std::function<void(CommandState&, const CommandContext&)> call) {
    onHandleReleased = std::move(call);
    return *this;
  }
  InputDef& withHandleDrag(
      std::function<void(int element, const CommandState& atStart, CommandState&, const CommandContext&)> call) {
    onHandleDrag = std::move(call);
    return *this;
  }
  InputDef& withToggles(
      std::function<std::vector<Manipulator>(const CommandState&, const CommandContext&, const QJsonObject&)> made) {
    toggles = std::move(made);
    return *this;
  }
  InputDef& withOnToggle(std::function<void(int element, CommandState&)> call) {
    onToggle = std::move(call);
    return *this;
  }
  InputDef& withToggledItem(
      std::function<std::optional<SelectionItem>(int element, const CommandState&, const CommandContext&)> item) {
    toggledItem = std::move(item);
    return *this;
  }
  InputDef& withGhosts(
      std::function<QStringList(const SelectionItem&, const CommandState&, const CommandContext&)> named) {
    ghosts = std::move(named);
    return *this;
  }
  InputDef& withHoverChain(SelectFilter kinds, const QString& check,
                           std::function<bool(const CommandState&)> when = {}) {
    chainKinds = kinds;
    chainCheck = check;
    chainWhen = std::move(when);
    return *this;
  }
  InputDef& withChoices(std::function<QVector<QPair<QString, QString>>(const CommandState&)> options) {
    choicesFor = std::move(options);
    return *this;
  }
  InputDef& withOnChange(std::function<void(CommandState&, const CommandContext&)> call) {
    onChange = std::move(call);
    return *this;
  }
  InputDef& withOnCommit(std::function<void(CommandState&, const CommandContext&)> call) {
    onCommit = std::move(call);
    return *this;
  }
  InputDef& withTabCycle(const QStringList& values) {
    tabCycle = values;
    return *this;
  }
  InputDef& withTabCycleInView(const QStringList& values) {
    tabCycle = values;
    tabInView = true;
    return *this;
  }
  InputDef& withTabCycleFor(std::function<QStringList(const CommandState&)> values) {
    tabCycleFor = std::move(values);
    return *this;
  }
  InputDef& withViewKey(int key) {
    viewKey = key;
    return *this;
  }
  InputDef& withTabPicks(std::function<Selection(const CommandState&)> items) {
    tabPicks = std::move(items);
    return *this;
  }
  InputDef& withRefusedHint(std::function<QString(const SelectionItem&, const CommandState&)> hint) {
    refusedHint = std::move(hint);
    return *this;
  }
  InputDef& withRouted(RoutedPick pick) {
    routed = std::move(pick);
    return *this;
  }
  InputDef& withRefusedFaceHides() {
    refusedFaceHides = true;
    return *this;
  }
  InputDef& withItemsText(
      std::function<QString(const Selection&, const CommandState&, const CommandContext&)> text) {
    itemsText = std::move(text);
    return *this;
  }
  // What an empty selection row says (emptyShows, with the row's own color).
  InputDef& withEmptyText(const QString& text) {
    emptyShows = [text](const CommandState&) { return std::make_pair(text, QColor()); };
    return *this;
  }
  InputDef& withItemsWords(
      std::function<QString(const Selection&, const CommandState&, const CommandContext&)> words) {
    itemsWords = std::move(words);
    return *this;
  }
  InputDef& withChoiceImages(std::function<QImage(const QString&)> image) {
    choiceImage = std::move(image);
    return *this;
  }
  InputDef& withCursorBox() {
    cursorBox = true;
    return *this;
  }
  InputDef& withPickRule(std::function<SelectFilter(const CommandState&)> kinds,
                         std::function<bool(const SelectionItem&, const CommandState&)> takes) {
    filterNow = std::move(kinds);
    testNow = std::move(takes);
    return *this;
  }
  InputDef& withHiddenConstruction() {
    hidesConstruction = true;
    return *this;
  }
  InputDef& withShiftClickApplies() {
    shiftClickApplies = true;
    return *this;
  }
  InputDef& withOtherOrigins() {
    takesOtherOrigins = true;
    return *this;
  }
  InputDef& withChoiceIcons(const QHash<QString, QString>& icons) {
    choiceIcons = icons;
    return *this;
  }
  InputDef& withSteps(std::function<std::pair<double, double>(const CommandState&)> steps) {
    stepsFor = std::move(steps);
    return *this;
  }
  InputDef& withChoiceListNames(const QHash<QString, QString>& names) {
    choiceListNames = names;
    return *this;
  }
  InputDef& withChoiceOffered(std::function<bool(const CommandState&, const QString&)> offered) {
    choiceOffered = std::move(offered);
    return *this;
  }
  InputDef& withDisclosure() {
    disclosure = true;
    return *this;
  }
  InputDef& withFxToggle() {
    fxToggle = true;
    return *this;
  }
  InputDef& withFlipAction() {
    flipAction = true;
    return *this;
  }
  InputDef& withButton(const QString& text, const QString& tip,
                       std::function<void(const CommandState&, const CommandContext&)> call) {
    buttonText = text;
    buttonTooltip = tip;
    onButton = std::move(call);
    return *this;
  }
  InputDef& withButtonEdit(const QString& text, const QString& tip,
                           std::function<void(CommandState&, const CommandContext&)> call) {
    buttonText = text;
    buttonTooltip = tip;
    onButtonEdit = std::move(call);
    return *this;
  }
  InputDef& withChoiceTile(std::function<ChoiceTile(const CommandState&)> tile, int imageSize = 40) {
    choiceTile = std::move(tile);
    choiceTileImageSize = imageSize;
    return *this;
  }
  InputDef& withChoiceColumns(const QStringList& headings) {
    choiceColumns = headings;
    return *this;
  }
  InputDef& withChoiceColumns(const QStringList& headings, std::function<QStringList(const CommandState&)> now) {
    choiceColumns = headings;
    choiceColumnsFor = std::move(now);
    return *this;
  }
  InputDef& withFittedRows(int textColumn = -1) {
    fittedRows = true;
    fittedText = textColumn;
    return *this;
  }
  InputDef& withOnRowAdded(std::function<void(CommandState&, int row)> call) {
    onRowAdded = std::move(call);
    return *this;
  }
  InputDef& withOnRowRemoved(std::function<void(CommandState&, int row)> call) {
    onRowRemoved = std::move(call);
    return *this;
  }
  InputDef& withRowKeys(const QString& note, const QVector<QPair<int, int>>& keys) {
    rowKeysNote = note;
    rowKeys = keys;
    return *this;
  }
  InputDef& withChoicePlaces(std::function<QJsonArray(const CommandState&, const QString&)> placesOf) {
    choicePlaces = std::move(placesOf);
    return *this;
  }
  InputDef& withPlaces() {
    places = true;
    return *this;
  }
  InputDef& withBesidePrevious() {
    besidePrevious = true;
    return *this;
  }
  InputDef& withHandleWhenHidden() {
    handleWhenHidden = true;
    return *this;
  }
  InputDef& withViewBoxWhenHidden() {
    handleWhenHidden = true;
    viewBoxWhenHidden = true;
    return *this;
  }
  InputDef& withHandlesInEditedRow() {
    handlesInEditedRow = true;
    return *this;
  }
  InputDef& withWindowPick() {
    windowPick = true;
    return *this;
  }
  InputDef& withRowNote(std::function<QString(const CommandState&, const CommandContext&)> note) {
    rowNote = std::move(note);
    return *this;
  }
  InputDef& withRowNoteTip(std::function<QString(const CommandState&, const CommandContext&)> tip) {
    rowNoteTip = std::move(tip);
    return *this;
  }
  InputDef& withMissingText(std::function<QString(const CommandState&, const CommandContext&)> text) {
    missingText = std::move(text);
    return *this;
  }
  InputDef& withPlaceholder(const QString& text) {
    placeholder = text;
    return *this;
  }
  InputDef& withPlaceholderFromModel(std::function<QString(const CommandState&, const CommandContext&)> text) {
    placeholderText = std::move(text);
    autoFromModel = true;
    return *this;
  }
  InputDef& withAuto(std::function<QString(const CommandState&, const CommandContext&)> text) {
    autoText = std::move(text);
    return *this;
  }
  InputDef& withKeptText(std::function<bool(const QString& text, const CommandState&)> kept) {
    keptText = std::move(kept);
    return *this;
  }
  // autoText read from the model in an application panel too (autoFromModel).
  InputDef& withAutoFromModel(std::function<QString(const CommandState&, const CommandContext&)> text) {
    autoText = std::move(text);
    autoFromModel = true;
    return *this;
  }
  InputDef& withAutoSource(std::function<QString(const CommandState&, const CommandContext&)> source) {
    autoSource = std::move(source);
    return *this;
  }
  InputDef& withChoiceIcon(std::function<ChoiceIcon(const QString&)> icon) {
    choiceIcon = std::move(icon);
    return *this;
  }
  InputDef& withChoicePicker(std::function<QVector<ChoicePickerRow>(const CommandState&)> rows) {
    choicePicker = std::move(rows);
    return *this;
  }
  InputDef& withButtonIcon(const QString& icon) {
    buttonIcon = icon;
    return *this;
  }
  InputDef& withFieldColumn() {
    fieldColumn = true;
    return *this;
  }
  InputDef& withTextBeside() {
    textBeside = true;
    return *this;
  }
  // textBeside with the text wrapping (mitcad#4700).
  InputDef& withWrappedTextBeside() {
    textBeside = true;
    textWraps = true;
    return *this;
  }
  InputDef& withButtonEnabled(std::function<bool(const CommandState&)> on) {
    buttonEnabled = std::move(on);
    return *this;
  }
  InputDef& withButtonTooltip(std::function<QString(const CommandState&)> tip) {
    buttonTooltipFor = std::move(tip);
    return *this;
  }
  InputDef& withMark(std::function<FieldMark(const CommandState&)> mark,
                     std::function<void(CommandState&, const CommandContext&)> action) {
    markFor = std::move(mark);
    onMark = std::move(action);
    return *this;
  }
  InputDef& withNoteEdit(std::function<void(int action, CommandState&, const CommandContext&)> edit) {
    onNoteEdit = std::move(edit);
    return *this;
  }
  InputDef& withNoteSayingMessage() {
    noteSaysMessage = true;
    return *this;
  }
  InputDef& withSlider(double least, double most, int decimals = 2) {
    sliderMinimum = least;
    sliderMaximum = most;
    sliderDecimals = decimals;
    return *this;
  }
  // A slider from 0 to an end that follows the state, in so many steps.
  InputDef& withSliderTo(std::function<double(const CommandState&)> most, int steps = 1000) {
    sliderToSteps = steps;
    sliderMinimum = 0.0;
    sliderMaximum = 1.0;
    sliderMaximumFor = std::move(most);
    return *this;
  }
  // A slider over a span that follows the state (sliderSpanFor), whose drag
  // writes `text` of its value into the field.
  InputDef& withSliderSpan(std::function<SliderSpan(const CommandState&)> span, std::function<QString(double)> text) {
    sliderMinimum = 0.0;
    sliderMaximum = 1.0;
    sliderSpanFor = std::move(span);
    sliderText = std::move(text);
    return *this;
  }
  InputDef& withStepMinimum(double least, bool above = false) {
    stepMinimum = least;
    stepAboveMinimum = above;
    return *this;
  }
  // The steps' minimum, above it or at it as `above` says in the state
  // (stepAboveMinimumWhen, mitcad#3850). (A name of its own: a lambda
  // without captures would convert to withStepMinimum's bool too.)
  InputDef& withStepMinimumAboveWhen(double least, std::function<bool(const CommandState&)> above) {
    stepMinimum = least;
    stepAboveMinimum = true;
    stepAboveMinimumWhen = std::move(above);
    return *this;
  }
  InputDef& withCompleteRowsPreviewed() {
    previewCompleteRows = true;
    return *this;
  }
  InputDef& withOrderedRows() {
    orderedRows = true;
    return *this;
  }
  InputDef& asGrid() {
    gridRows = true;
    return *this;
  }
  // Selection: its points made visible (OcctViewer::setPointPickCue,
  // mitcad#3544, GitHub mitcad/Mitcad#1191): the point a click takes is
  // marked under the pointer, and a press held still shows a close-up
  // twice as large beside the pick list whose marks choose its rows.
  // Move/Copy's Origin Point and Target Point, and since mitcad#5474 its
  // Point and Pivot Point (not Move Face's, which shares the motion's
  // inputs).
  bool pickCloseUp = false;
  // Whether that point of a flat face is its middle; false: a face has none
  // (mitcad#8201: Linear Dimension's Fixed Reference, a face's plane).
  bool pickCloseUpFaces = true;
  InputDef& withPickCloseUp(bool faces = true) {
    pickCloseUp = true;
    pickCloseUpFaces = faces;
    return *this;
  }
  // Selection of faces whose picks stand for the points where the clicks
  // hit them (mitcad#4114: Measure's Points on Faces, SelectionItem::at):
  // the point a click takes is marked under the pointer and follows it
  // over the face (OcctViewer::setPointPickCue, with pickCloseUp's
  // close-up), the face under the pointer is not highlighted
  // (OcctViewer::setHoverHighlightShown), and the picked faces are not
  // highlighted either: the command marks the points.
  bool clickPoints = false;
  InputDef& withClickPoints() {
    clickPoints = true;
    return *this;
  }
  // Selection: whether the view draws a pick in the input's color; unset:
  // every pick (mitcad#6169: Print Appearance's relief stands for the
  // picks it covers, and a face left out of its whole body is none). The
  // picks of such an input take no clicks themselves: a click on a whole
  // body picked is on its face there.
  std::function<bool(const SelectionItem&, const CommandState&)> drawsPick;
  InputDef& withDrawnPicks(std::function<bool(const SelectionItem&, const CommandState&)> drawn) {
    drawsPick = std::move(drawn);
    return *this;
  }
  // Its picks get no faint copy through the bodies (mitcad#4533: Mount
  // Component's Place On, a face the component lies on, whose copy
  // covered the component and its preview): only their highlight where
  // nothing is in front of them (HighlightDisplay::noThroughCopy).
  bool noThroughCopy = false;
  InputDef& withoutThroughCopy() {
    noThroughCopy = true;
    return *this;
  }
  // Choice: left out of the "Panel <name> choices:" line a command logs as
  // it starts (CommandSession), the line UI tests read the panel's start
  // defaults from: a choice of a mode hidden at the start (mitcad#4503: a
  // custom thread's Based On and Class, shown only for Thread Type
  // Custom), so the line lists the same choices as before it came.
  bool unloggedAtStart = false;
  InputDef& withUnloggedAtStart() {
    unloggedAtStart = true;
    return *this;
  }
  // Selection: what the view draws in the field's colour while the
  // pointer is over its button (mitcad#4636, GitHub mitcad/Mitcad#1520),
  // from the input's scope (a list row's own state; CommandState::whole
  // for the rest); unset: the input's own picks. Boundary Surface's Own
  // Continuity row: the whole chain its pick is of.
  std::function<Selection(const CommandState&)> hoverPicks;
  InputDef& withHoverPicks(std::function<Selection(const CommandState&)> items) {
    hoverPicks = std::move(items);
    return *this;
  }
  // Selection: the picks drawn in a lighter colour: those the command put
  // in itself (a CAM Boundary's small edges between the ones clicked);
  // unset: none.
  std::function<bool(const SelectionItem&, const CommandState&)> lighterPick;
  // Selection: what the view draws in the input's colour beside its picks,
  // from the picks, the input's scope and the model (mitcad#5639: a path's
  // curves that Chain Selection joins to the picked ones, which the feature
  // follows too); unset: the picks alone. Not picks: a click on one is a
  // click as any other.
  std::function<Selection(const Selection&, const CommandState&, const CommandContext&)> addedPicks;
  InputDef& withAddedPicks(std::function<Selection(const Selection&, const CommandState&, const CommandContext&)> items) {
    addedPicks = std::move(items);
    return *this;
  }
  // Selection: what a double click's second click on `item` takes, the
  // item its first click picked (mitcad#5278: Project's Geometry on
  // another sketch's curve takes the curve's loop or chain). The item
  // stays picked and `items` are added to it (CommandSession::picked);
  // `words` name them in the log ("loop c3, c6, c8, c10 of F1"). Nullopt:
  // the second click is a click as any other (it takes the item out).
  struct DoubleClickPicks {
    Selection items;
    QString words;
  };
  std::function<std::optional<DoubleClickPicks>(const SelectionItem& item, const CommandContext&)> doubleClickPicks;
  InputDef& withDoubleClickPicks(
      std::function<std::optional<DoubleClickPicks>(const SelectionItem&, const CommandContext&)> picks) {
    doubleClickPicks = std::move(picks);
    return *this;
  }
  // Selection: an input whose picks are whole things, which the view has no
  // item of its own for (mitcad#7845: Delete's Build operations, a component
  // with its bodies). `at` gives what a click on an item of the view, the
  // Browser or the timeline may take there, the one it does take first: the
  // hover shows that one whole in place of the view's own highlight, the
  // hold-button list has them all, and where it gives none the click takes
  // nothing and `none` says why, in the panel too. `drawn` gives the items
  // of the design that a thing is drawn as, `name` what it is called.
  struct WholeThings {
    std::function<Selection(const SelectionItem&, const CommandState&, const CommandContext&)> at;
    std::function<Selection(const SelectionItem&, const CommandContext&)> drawn;
    std::function<QString(const SelectionItem&, const CommandContext&)> name;
    std::function<QString(const SelectionItem&, const CommandContext&)> none;
  };
  std::optional<WholeThings> wholeThings;
  InputDef& withWholeThings(WholeThings things) {
    convertNow = [at = things.at](const SelectionItem& item, const CommandState& state, const CommandContext& context) {
      const Selection there = at(item, state, context);
      return there.isEmpty() ? SelectionItem() : there.first();
    };
    wholeThings = std::move(things);
    return *this;
  }
  // Selection: takes the picks while the choice `takenWhile.first` is
  // `takenWhile.second` (mitcad#7845: Delete's Components, Bodies and Build
  // Operations): choosing that option makes this input the active one, and
  // a click on this input's field chooses the option.
  std::pair<QString, QString> takenWhile;
  InputDef& withTakenWhile(const QString& choice, const QString& option) {
    takenWhile = {choice, option};
    return *this;
  }
  // Selection: the panel opens with the lists of its picks open
  // (PanelPicksState), as a panel whose picks are what it is about does.
  bool picksListed = false;
  InputDef& withPicksListed() {
    picksListed = true;
    return *this;
  }

  // A choice's options in a state.
  QVector<QPair<QString, QString>> choicesIn(const CommandState& state) const {
    return choicesFor ? choicesFor(state) : choices;
  }
  // A choice shown as icon buttons, or as a drop-down list of their names by
  // the preference (ChoiceDropDowns.hpp).
  bool iconChoice() const {
    return type == Type::Choice && !choiceIcons.isEmpty() && choiceColumns.isEmpty() && !(choiceTile && onButton);
  }
  // The label shown in a state (labelFor).
  QString labelIn(const CommandState& state) const { return labelFor ? labelFor(state) : label; }
  // The tooltip shown in a state (tooltipFor, mitcad#4819).
  QString tooltipIn(const CommandState& state) const { return tooltipFor ? tooltipFor(state) : tooltip; }
  // Whether the steps stay above stepMinimum in a state
  // (stepAboveMinimumWhen, mitcad#3850).
  bool stepAboveIn(const CommandState& state) const {
    return stepAboveMinimumWhen ? stepAboveMinimumWhen(state) : stepAboveMinimum;
  }
  bool accepts(const SelectionItem& item) const;
  // What a selection input takes in a state (filterNow, testNow).
  SelectFilter filterIn(const CommandState& state) const;
  bool acceptsIn(const SelectionItem& item, const CommandState& state) const;
  // Whether an item selected before the command goes to the input: taken
  // as it is, or one of `alsoTakes` in `convert`'s form (taken()).
  bool takes(const SelectionItem& item) const;
  bool takesIn(const SelectionItem& item, const CommandState& state) const;
  SelectionItem taken(const SelectionItem& item) const { return convert ? convert(item) : item; }
  // The form an item is kept in by the input in a state (convertNow, else
  // convert).
  // A single free edge of an input that takes openings, with its Whole
  // Opening on, as its whole opening (mitcad#1955).
  SelectionItem takenIn(const SelectionItem& item, const CommandState& state, const CommandContext& context) const {
    const SelectionItem kept = convertNow ? convertNow(item, state, context) : taken(item);
    return takesWholeOpenings(state) ? wholeOpeningItem(kept) : kept;
  }
  // Whether the input takes a picked free edge as its whole opening in a
  // state (Command.cpp).
  bool takesWholeOpenings(const CommandState& state) const;
  bool isRequired() const { return type == Type::Selection && min > 0; }
};

// A kind as the model's `evaluate` query names it ("length").
QString valueKindKey(ValueKind kind);

InputDef selectionInput(const QString& id, const QString& label, SelectFilter filter, int min = 1,
                        int max = 1);
InputDef valueInput(const QString& id, const QString& label, ValueKind kind,
                    const QString& defaultText);
InputDef choiceInput(const QString& id, const QString& label,
                     const QVector<QPair<QString, QString>>& choices, const QString& defaultChoice);
InputDef checkInput(const QString& id, const QString& label, bool defaultChecked = false);
InputDef flipInput(const QString& id, const QString& label);
InputDef textInput(const QString& id, const QString& label, const QString& defaultText = QString());
InputDef listInput(const QString& id, const QString& label, std::vector<InputDef> children,
                   const QString& addLabel, const QString& rowLabel, int minRows = 1);
// A note row (mitcad#655): the text and buttons `note` gives, the whole
// width of the panel, or beside `label` when one is given.
InputDef noteInput(const QString& id, std::function<InputNote(const CommandState&)> note,
                   std::function<void(int action, const CommandState&, const CommandContext&)> onAction,
                   const QString& label = QString());
// A CommandDef::offeredAtTop (mitcad#735): a selection of one kind whose
// every item one of the inputs takes (Move/Copy: bodies, or placed
// components; not a mix, which would go to two inputs).
std::function<bool(const Selection&)> takenWholeByOneOf(const std::vector<InputDef>& inputs);

// The current values of a command's inputs. The inputs of a list's rows
// are kept under "<list>.<row>.<input>"; row() gives a row's state with
// its inputs under their own ids.
class CommandState {
public:
  // Whether the panel is opening a fresh feature, rather than editing or repeating one.
  bool startsNewFeature() const { return m_startsNewFeature; }
  void setStartsNewFeature(bool fresh) { m_startsNewFeature = fresh; }
  // The value field that has the keyboard, if any (the CAM panels' height
  // plane drawn stronger while its field is in use); not one of the inputs.
  const QString& focusedValue() const { return m_focusedValue; }
  void setFocusedValue(const QString& key) {
    m_focusedValue = key;
    if (!key.isEmpty()) {
      m_lastFocusedValue = key;
    }
  }
  // The value field that had the keyboard last (a pick in the view for it
  // once the keyboard left it: a CAM height from the model).
  const QString& lastFocusedValue() const { return m_lastFocusedValue; }

  const Selection& items(const QString& id) const;
  Selection& items(const QString& id) { return m_items[key(id)]; }
  void setItems(const QString& id, const Selection& selection) { m_items[key(id)] = selection; }

  // What the user typed in a value input.
  QString text(const QString& id) const { return m_texts.value(key(id)); }
  void setText(const QString& id, const QString& typed) { m_texts[key(id)] = typed; }
  bool hasText(const QString& id) const { return m_texts.contains(key(id)); }
  QJsonObject object(const QString& id) const { return m_objects.value(key(id)); }
  void setObject(const QString& id, const QJsonObject& value) { m_objects[key(id)] = value; }
  // The expression to give the model: the text, with the document's unit
  // added to a bare number ("20" becomes "20 mm").
  QString expression(const QString& id) const {
    return m_expressions.value(key(id), m_texts.value(key(id)).trimmed());
  }
  void setExpression(const QString& id, const QString& normalized) {
    m_expressions[key(id)] = normalized;
  }
  // The evaluated value in mm or radians (NaN until evaluated or when the
  // expression is invalid).
  double value(const QString& id) const {
    return m_values.value(key(id), std::numeric_limits<double>::quiet_NaN());
  }
  void setValue(const QString& id, double number) { m_values[key(id)] = number; }
  // The parameter a value input edits, when the feature owns one (d5):
  // shown with its label (mitcad#231).
  QString parameterName(const QString& id) const { return m_parameters.value(key(id)); }
  void setParameterName(const QString& id, const QString& name) { m_parameters[key(id)] = name; }
  // That parameter as a sketch dimension's tooltip tells of it: "d5 = d1 / 2
  // → 20 mm (Extrude1 distance)" (mitcad#250); empty while invalid.
  QString parameterTooltip(const QString& id) const { return m_parameterTips.value(key(id)); }
  void setParameterTooltip(const QString& id, const QString& text) { m_parameterTips[key(id)] = text; }
  // A selection's picks by name (InputDef::itemsText); empty: their count.
  QString itemsText(const QString& id) const { return m_itemsTexts.value(key(id)); }
  void setItemsText(const QString& id, const QString& text) { m_itemsTexts[key(id)] = text; }
  // An ordered selection's picks in words, one per pick in order
  // (CommandContext::itemText, mitcad#1741: the panel's list of them);
  // empty until the model was asked.
  QStringList itemWords(const QString& id) const { return m_itemWords.value(key(id)); }
  // A selection's picks as the panel lists them in words (InputDef::itemsWords,
  // mitcad#1741); empty: itemsText.
  QString itemsWords(const QString& id) const { return m_itemsWords.value(key(id)); }
  void setItemsWords(const QString& id, const QString& words) { m_itemsWords[key(id)] = words; }
  void setItemWords(const QString& id, const QStringList& words) { m_itemWords[key(id)] = words; }
  // A selection's picks that are gone from the model (mitcad#1780): their
  // places in items(id), which the shown preview's error named and the
  // model no longer has (CommandSession::markMissingPicks); empty while
  // none is known to be. The panel's chip counts them, its list marks them.
  QList<int> missingItems(const QString& id) const { return m_missing.value(key(id)); }
  void setMissingItems(const QString& id, const QList<int>& indices) {
    if (indices.isEmpty()) {
      m_missing.remove(key(id));
    } else {
      m_missing[key(id)] = indices;
    }
  }
  // A selection's picks the shown preview's errors and warnings are about
  // (mitcad#5895, CommandSession::markNoticedPicks): each one's place in
  // items(id), level and message; empty while none is. The panel's chip
  // counts them and its list marks them; a gone pick (missingItems) is
  // marked as gone instead.
  QList<PickNotice> pickNotices(const QString& id) const { return m_pickNotices.value(key(id)); }
  void setPickNotices(const QString& id, const QList<PickNotice>& notices) {
    if (notices.isEmpty()) {
      m_pickNotices.remove(key(id));
    } else {
      m_pickNotices[key(id)] = notices;
    }
  }

  QString choice(const QString& id) const { return m_choices.value(key(id)); }
  void setChoice(const QString& id, const QString& option) { m_choices[key(id)] = option; }
  bool hasChoice(const QString& id) const { return m_choices.contains(key(id)); }

  bool checked(const QString& id) const { return m_checks.value(key(id)); }
  void setChecked(const QString& id, bool on) { m_checks[key(id)] = on; }
  bool hasCheck(const QString& id) const { return m_checks.contains(key(id)); }

  // Lists: the number of rows, a row's state, and taking a row out.
  int rows(const QString& list) const { return m_rows.value(key(list)); }
  void setRows(const QString& list, int count) { m_rows[key(list)] = count; }
  CommandState row(const QString& list, int index) const;
  // The whole command's state, also from a row's state: its inputs outside
  // the lists under their own ids (mitcad#2027: a constraint row's ghost
  // reads the command's holder and component).
  CommandState whole() const {
    CommandState all = *this;
    all.m_prefix.clear();
    return all;
  }
  // The row a row's state is of (row()), -1 in the whole state.
  int rowIndex() const {
    const qsizetype dot = m_prefix.lastIndexOf(QLatin1Char('.'), -2);
    bool number = false;
    const int index = dot < 0 ? -1 : m_prefix.mid(dot + 1, m_prefix.size() - dot - 2).toInt(&number);
    return number ? index : -1;
  }
  void removeRow(const QString& list, int index);
  // A row moved to another place in its list, the rows between shifted
  // (mitcad#2506, InputDef::orderedRows); places past the ends are refused.
  void moveRow(const QString& list, int from, int to);
  // An empty row made at `at` (0 to the count of rows), the rows from there
  // on shifted (mitcad#7196).
  void insertRow(const QString& list, int at);
  // The row of a list that the panel's own inputs show, for a list edited
  // one row at a time (EditedRows, mitcad#7196); -1 without rows.
  int currentRow(const QString& list) const { return m_currentRows.value(key(list), -1); }
  void setCurrentRow(const QString& list, int row) {
    m_currentRows[key(list)] = row;
    ++m_rowsRevision;
  }
  // Another number each time a list's rows or its current row were changed
  // by setCurrentRow: the session then evaluates and shows them again.
  int rowsRevision() const { return m_rowsRevision; }
  // Everything `from` has under `fromPrefix` + key for the keys `takes` says
  // yes to (texts, expressions, values, the parameters' names, choices,
  // checks, picks, objects and the counts of lists' rows), kept here under `toPrefix` + key; what was
  // here under those keys goes.
  void copyInputs(const CommandState& from, const QString& fromPrefix, const QString& toPrefix,
                  const std::function<bool(const QString& key)>& takes);
  // The inputs `takes` says yes to edit no parameter of a feature any more
  // (a copy of a row, whose values become parameters of its own).
  void forgetParameters(const std::function<bool(const QString& key)>& takes);
  // The key of a row's input in the whole state.
  static QString rowKey(const QString& list, int index, const QString& id) {
    return QStringLiteral("%1.%2.%3").arg(list).arg(index).arg(id);
  }

private:
  QString key(const QString& id) const { return m_prefix.isEmpty() ? id : m_prefix + id; }

  QString m_prefix; // "<list>.<row>." in a row's state
  bool m_startsNewFeature = true;
  QString m_focusedValue;
  QString m_lastFocusedValue;
  QHash<QString, Selection> m_items;
  QHash<QString, QString> m_texts;
  QHash<QString, QJsonObject> m_objects;
  QHash<QString, QString> m_expressions;
  QHash<QString, double> m_values;
  QHash<QString, QString> m_parameters;
  QHash<QString, QString> m_parameterTips;
  QHash<QString, QString> m_itemsTexts;
  QHash<QString, QStringList> m_itemWords;
  QHash<QString, QString> m_itemsWords;
  QHash<QString, QList<int>> m_missing;
  QHash<QString, QList<PickNotice>> m_pickNotices;
  QHash<QString, QString> m_choices;
  QHash<QString, bool> m_checks;
  QHash<QString, int> m_rows;
  QHash<QString, int> m_currentRows;
  int m_rowsRevision = 0;
};

// The outcome of building a definition from the inputs.
struct Built {
  QJsonObject def;
  QString error; // empty when the definition is complete
  QString input; // the input the error is about, if any
  // Instead of a definition: a feature to edit with its own command, and
  // the input that takes the keyboard there (P6: Press Pull on a fillet's
  // face opens the fillet).
  QString edit;
  QString editInput;
  // The error only says what the command waits for next (mitcad#1713: a
  // route's first clicks): the panel shows it as a hint, not as a failure.
  bool asks = false;
  // Further definitions OK adds after `def`, a new feature each, all of
  // them one undo step with `def` (mitcad#2670: an axis through each
  // picked round face). The preview shows `def`. When one is refused, the
  // whole batch is taken back and the panel stays open with its picks.
  // Not for an edit.
  QVector<QJsonObject> more{};
  // The preview computes `more` too, each after the one before
  // (mitcad#3829: Fillet and Chamfer on the edges of several bodies, a
  // feature for each body): every body of the batch is drawn, and OK waits
  // until all of them compute.
  bool previewMore = false;
  // What each definition works on, in words a person reads ("Body2"):
  // `def`'s first, then those of `more`. A failure of the batch's preview
  // or of its OK starts with the name of the definition it is about.
  QStringList names{};

  static Built of(const QJsonObject& definition) { return {definition, QString(), QString(), QString(), QString()}; }
  static Built failure(const QString& message, const QString& input = QString()) {
    return {QJsonObject(), message, input, QString(), QString()};
  }
  static Built asking(const QString& message, const QString& input = QString()) {
    Built built = failure(message, input);
    built.asks = true;
    return built;
  }
  static Built editing(const QString& feature, const QString& input) {
    return {QJsonObject(), QString(), QString(), feature, input};
  }
};

// Whether a build's message only says what the command waits for
// (mitcad#4890, GitHub mitcad/Mitcad#1648): made with Built::asking, or
// about a selection row shown in `state` (its `input`, a row of a list
// too) that has no picks yet, a pick still to be made. The panel shows it
// as a hint, grey and without a box, and on the status line, OK off; any
// other message of a build (a row whose picks are of the wrong kind or
// body, a value the command cannot take) is an error.
bool builtAsks(const QVector<InputDef>& inputs, const CommandState& state, const Built& built);

// What an inspection command shows instead of a feature (Measure,
// Interference, Section Analysis).
struct Inspection {
  QString text;       // the answer, rich text for the panel
  QString log;        // the answer in a line, for the log (UI tests); an error's words in logname::text
  QString error;      // the model could not answer
  // Warning notices of the answer ({level, message, places}), shown in the
  // panel's message while there is no error; the pointer over it paints
  // their places (mitcad#3655: a connector's screw heads that touch). With
  // an error the message is the error alone, its places those of the
  // notices (mitcad#6892: mount holes off the face).
  QJsonArray notices;
  // The error only says which input the command waits for next (mitcad#2819:
  // Build's next placement before its click): the panel shows it as a
  // hint, not as a failure, and OK stays off until the input is given.
  bool asks = false;
  // What the inputs ask for is still being made (mitcad#6519: Print
  // Appearance's relief, read in the background), in words: the busy mark
  // beside OK says so, and the OK of a command with `apply` stays off until
  // an inspection without it. Enter pressed meanwhile is done then. The
  // command asks for that inspection itself (CommandSession::previewAgain).
  QString waits;
  TopoDS_Shape shape; // drawn over the view (overlaps, the section plane)
  bool red = false;   // the shape is a problem (interference)
  // The bodies of a component being placed (mitcad#6717: Place Component,
  // Mount Component), drawn in their own appearances in place of `shape`
  // (OcctViewer::setPlacedPreview); none: `shape` in the preview's look.
  std::vector<PlacedBody> placed;
  // Occurrences (paths from the root) the view leaves out while this is
  // shown (CommandHost::setOccurrencesHidden, mitcad#4533): Mount
  // Component's component at its place now while `shape` draws it where it
  // goes, so that it is not seen twice. Shown again with the next
  // inspection that hides nothing and when the panel ends.
  QStringList hides;
  // Occurrences the preview leaves in sight but whose input picks it does
  // not highlight (mitcad#4533: Shift+Mount's next copy, whose ghost shows
  // where it goes, not the component mounted already in the input's
  // colour). Shown again as `hides` is.
  QStringList unhighlighted;
  // Where the view shows the occurrences while this is shown (mitcad#7238:
  // Interference at a position of a motion; CommandHost::showMotionPose):
  // the `placements` of a model preview or of the `motion_pose` query. The
  // design does not move; the next inspection without them and the panel's
  // end put the view back.
  QJsonArray pose;
  // Measurement guide edges, opaque and visible through the measured body.
  bool measurementWire = false;
  // A second shape drawn beside `shape`, dashed in the dimension colour and
  // under it (OcctViewer::setPreviewGuide, mitcad#1979): Measure's pick
  // axes and axis distance, told apart from the main distance where they
  // overlap; none when null.
  TopoDS_Shape guide;
  // Edges drawn beside `shape`, each in a colour role of its own
  // (OcctViewer::setPreviewEdges, mitcad#2521): Continuity Analysis' edges
  // by the class they reach; none when empty.
  std::vector<std::pair<TopoDS_Shape, ColorRole>> coloredEdges;
  QJsonValue section; // a plane reference: the bodies are shown cut there
  // Items highlighted besides the inputs' (orange; a component's bodies for
  // a Component item): BUILD's auto-length target (mitcad#375).
  Selection highlights;
  // Items that OK takes away, drawn in the red of a cut's preview in place
  // of `shape` (mitcad#7845: Delete's picks and what goes with them); found
  // in the window's design once the answer is there, so that an inspection
  // read off the UI thread needs no shapes.
  Selection takesAway;
  // Given to the definition's previewMarkers for labelled points over the
  // view (BUILD: the junctions, the new part's length at its free end).
  QJsonObject report;
  // A line shown over the top of the view while the command waits for
  // something there (BUILD's first part: "Click a plane or a face, or
  // press Enter", mitcad#394); none when empty.
  QString viewHint;
  // A measurement the panel shows once the view shows the inspection
  // (Section Analysis' area and length, mitcad#438): a model query that the
  // host answers after the view's update, off the UI thread
  // (CommandHost::measureLater), whose answer `measured` turns into this
  // result's text and log line. The panel shows `text` meanwhile.
  QJsonObject laterQuery;
  std::function<void(const QJsonObject& answer, Inspection& result)> measured;
  // Print Analysis (mitcad#620): its overhang and thin-wall triangles, the
  // thinnest point and the legend's settings (commands/PrintAnalysis.hpp,
  // printOverlayJson), drawn over the bodies (CommandHost::showPrintAnalysis);
  // empty: nothing drawn.
  QJsonObject printOverlay;
  // A finished measurement for the panel's history (Measure, mitcad#648):
  // what was picked ("Face of Body1 ↔ Edge of Body2"), its main values
  // ("Distance 40 mm", "Angle 90°") and the selection inputs that hold the
  // picks; none when `picked` is empty.
  // Also the main value alone ("40 mm") and the picks' kinds ("Face ↔
  // Face"), for the history's one-line rows (mitcad#1010).
  struct Record {
    QString picked;
    QStringList values;
    QStringList inputs;
    QString main;
    QString kinds;
    // The picks are where they were clicked (Measure's Points on Faces,
    // mitcad#4114): two spots on one face are two measurements.
    bool clicks = false;
  };
  Record record;
  // The answer as rows of a name and a value (Measure, mitcad#1010): the
  // pair's values first (`values`, the `main` one shown larger), then a
  // group for each pick titled by its kind ("Selection 1: cylindrical
  // face"). A panel that can shows these instead of `text`; `text` stays
  // the whole answer for the others. A value is its number and unit as
  // shown and copied ("6.843 mm"); `tip` adds what does not fit on its
  // line (the points a distance is measured between). `places` are
  // painted in the view while the pointer is over the row, as a notice's
  // (DocumentHost::hoverNoticePlaces; mitcad#1979: a distance's segment,
  // {"kind": "segment", "from": [x, y, z], "to": [x, y, z]}); none: the
  // row paints nothing.
  // A row may also have a `swatch`, a small square of that color before its
  // name (a legend's class, Accessibility Analysis, mitcad#2638), and a
  // `link` its click activates as a link of the result's text is
  // (CommandPresenter::Actions::resultLinkActivated: "point:x,y,z" shows
  // that point, "box:x0,y0,z0,x1,y1,z1" that box).
  struct Value {
    QString name;
    QString value;
    bool main = false;
    QString tip;
    QJsonArray places;
    QColor swatch;
    QString link;
    // The row tells the session when the pointer is over it even without
    // places (a row of Measure's readout in the view, mitcad#3551, which
    // the view draws hovered then).
    bool hover = false;
    // Make Parameter… beside Copy in the row's context menu, in the panel
    // and in the view's readout (mitcad#4708, Measure on its own): the
    // measured_parameter definition the row's value makes, without its
    // `parameter`, with "name", the start of the name proposed
    // ("total_length"), and "measured", the value with its unit
    // ("389.149 mm"). Empty: the row offers none.
    QJsonObject parameter;
    // A part of the inspection's `shape` drawn stronger while the pointer
    // is over the row and while the row is chosen by a click, the rest of
    // the shape fainter meanwhile (OcctViewer::setPreviewEmphasis;
    // Interference's pair overlap, mitcad#5423; a Tolerance Stack's arrow,
    // drawn wider in the hover's colour, mitcad#7237); none when null.
    TopoDS_Shape emphasis;
    // Items drawn as the selection is while the row is chosen by a click
    // (Interference's two bodies, mitcad#5423); the inputs keep their
    // picks. A row with an emphasis or marks is chosen by a click and
    // unchosen by a second one; a new answer keeps the row of the same key
    // chosen. In an answer with row commands Ctrl or Shift with the click
    // chooses it beside the rows chosen before (mitcad#7242).
    Selection marks;
    // What choosing the row writes into a value input, as if typed
    // (mitcad#7238: the position where Interference's pair overlaps most,
    // which the view then shows); unchosen, the field is emptied. Another
    // text in that field unchooses the row. None when `sets` is empty.
    QString sets;
    QString setsTo;
    // A smaller line under the row, wrapped (mitcad#7242: an accepted
    // overlap's note and limits, what a grown one was); none when empty.
    QString detail;
    // The row commands (Inspection::rowCommands, by their ids) the row
    // offers, and what they are given of it.
    QStringList commands;
    QJsonObject subject;
  };
  struct Group {
    QString title;
    std::vector<Value> values;
    // Painted in the view while the pointer is over the group's header, as
    // a row's places (mitcad#3702: a chain's or a loop's curves, the whole
    // set); its key is "group <n>", n counted from 1. None: the header
    // paints nothing.
    QJsonArray places;
    // Folded until the user unfolds it (mitcad#7242: the accepted
    // overlaps).
    bool folded = false;
    // What the group is, so that it stays folded or unfolded as the user
    // left it while its title and its place among the groups change; its
    // place when empty.
    QString key{};
  };
  std::vector<Value> values;
  std::vector<Group> groups;
  // A line above the rows, for an answer whose rows alone would not say it
  // (mitcad#7242: "No interference. 3 overlaps accepted."); none when
  // empty.
  QString summary;
  // Titles of the rows' two columns, shown in a header line above
  // `values` (Interference: Pair, Volume, mitcad#5423); none when empty.
  // With `sortable` a click on the second title reverses the order of the
  // rows, kept for the next answers while the panel is open: `values` come
  // largest first, the reversed order is smallest first.
  QStringList columns;
  bool sortable = false;
  // Buttons under the rows (Interference's Isolate, mitcad#5423), each
  // isolating its items in the view as the Browser's Isolate does
  // (CommandHost::isolateFromCommand), outside the command's undo range;
  // none when empty.
  struct Action {
    QString label;
    QString tooltip;
    Selection isolates;
    // Instead of isolating: a model command the button runs, an undo step
    // of its own that stays when the panel is closed (mitcad#7238:
    // Interference's Keep Position); `ran` after it was done, then the
    // inspection is made again.
    QJsonObject command{};
    std::function<void(const CommandContext&)> ran{};
  };
  std::vector<Action> actions;
  // What can be done with rows (mitcad#7242: Accept Overlap…, Stop
  // Accepting): an entry of the context menu of the rows that offer it, and
  // a button, under the group whose rows offer it (`group`, from 0) or
  // beside the actions. It is done to the chosen rows that offer it; with
  // none chosen, to the only row that does. Run by CommandDef::rowCommand.
  struct RowCommand {
    QString id;
    QString label;
    QString tooltip;
    bool several = true; // else one row at a time
    int group = -1;
  };
  std::vector<RowCommand> rowCommands;
  // The whole answer as text, for Copy All in the rows' context menu
  // (mitcad#7242); not offered when empty.
  QString copyText;
  // Measure's live readout over the view (mitcad#3551,
  // framework/MeasureReadout.hpp): the components' lines, the marks and the
  // callouts, made from these rows' texts; none when empty.
  MeasureReadout readout;
};

// The rigid motion a command's handles drive (Move/Copy, mitcad#838;
// CommandDef::dragMotion): what it worked out of the model when an exact
// preview was asked for, so that a drag moves the preview's bodies without
// asking the model again.
struct DragMotion {
  // The motion the inputs give what the command moves, in the coordinates
  // `frame` puts into the design; none when the inputs give none (a value
  // that is not a number). It must not query the model.
  using Motion = std::function<std::optional<gp_Trsf>(const CommandState&)>;
  Motion of;
  // A motion that needs what the model worked it out from (a Rotate's
  // axis, the points of Point to Point and Point to Position: the preview
  // report's `motion`, mitcad#838) leaves `of` empty and gives this: `of`
  // from that basis, made when the exact preview is shown (it must not
  // query the model); empty when the basis does not fit the inputs.
  std::function<Motion(const QJsonObject& basis)> resolve;
  // Where those coordinates are in the design: the placement of the first
  // occurrence of the component the command works in (identity in the
  // root).
  gp_Trsf frame;
  // What moves, wherever the exact preview draws it: these bodies (uids),
  // the bodies the command makes (`made`: copies), and the bodies of these
  // occurrences (paths of uids from the root, "O1/O4") and of the
  // occurrences in them.
  QStringList bodies;
  bool made = false;
  QStringList occurrences;
};

// What started a command: its key, or anything else (a button, a menu, the
// command search, the application itself).
enum class CommandOrigin { Other, Key };

// A tab of a command's panel (CommandDef::tabs).
struct PanelTab {
  QString id;    // stable, not translated ("passes")
  QString label; // "Passes"
  QString icon;  // file name in app/icons without .svg
};

struct CommandDef {
  // The panel's tabs, down its side (PanelTabRail): the inputs of one tab
  // (InputDef::tab) shown at a time, those without a tab above them. Empty:
  // every input in one list. `tabsRemember`: a stable key under which the
  // tab last chosen is kept (the settings, panelTabs/<key>); an edit opens
  // on it, a new feature on the first tab. `tabStrip`: the few values shown
  // under every tab ("10 mm flat", "Load 4 mm").
  QVector<PanelTab> tabs;
  QString tabsRemember;
  std::function<QStringList(const CommandState&, const CommandContext&)> tabStrip;
  enum class Kind {
    Feature, // a panel with inputs that adds or edits a feature
    Action,  // runs at once (Create Sketch, Undo)
    Tool,    // an interactive tool in the view (sketch tools)
  };
  enum class Mode { Model, Sketch, Any }; // when it is available

  QString id;   // "solid.extrude"
  QString name; // "Extrude"
  QString icon; // file name in app/icons without .svg
  QString tooltip;
  QKeySequence shortcut;
  // Further keys of the same command (Delete's Backspace on macOS), active
  // while the shortcut is the default; not listed in the shortcut dialog.
  QList<QKeySequence> alternates;
  // The contexts where `alternates` work (ShortcutContext bits), 0: in all
  // of the command's. While `alternatesActive` says no, they are not
  // installed at all (read by CommandRegistry::updateEnabled; empty:
  // always). Recent Commands (mitcad#4127): Ctrl+R in every context, its R
  // in the 3D View and Command Panel contexts only and not while a sketch
  // is edited, where R is 2-Point Rectangle (also over a sketch command's
  // panel, which is the Command Panel context).
  unsigned alternateContexts = 0;
  std::function<bool()> alternatesActive;
  // The shortcut contexts its keys live in (ShortcutContext bits) when not
  // the ones its mode gives (CommandRegistry::shortcutContexts); 0: its
  // mode's. A 3D sketch drawing tool's placement keys (mitcad#1661) are
  // Sketch3dToolShortcutContext's.
  unsigned shortcutContexts = 0;
  // What its key does with a drawing open (mitcad#6800): Leaves, the command
  // leads back to the 3D view, so the drawing keeps its key from it; Works,
  // it runs beside the drawing (Undo, Save, Fit), so its keys live in the
  // Drawing context too; Only, it is a drawing's own (Dimension), whose keys
  // live in the Drawing context alone. The drawing's commands say Only where
  // they are made, MainWindow says Works for the others
  // (CommandRegistry::noteDrawingCommands).
  enum class InDrawing { Leaves, Works, Only };
  InDrawing inDrawing = InDrawing::Leaves;
  // The default key gives way to a key the user gave another command
  // (mitcad#3100: View › Full Screen's F11 for a user who had bound F11
  // already): while another command has the same key, or one that starts
  // it or that it starts, saved as its own in a context both share, this
  // command has no key there, and nothing clashes or is disabled
  // (CommandRegistry::defaultKeyTaken). Once that key is changed, the
  // default comes back.
  bool defaultKeyYields = false;
  // Where it sits (its toolbar tab and group, the group menu's section and
  // submenu, a button of its own, the menu bar's menus) is not here: it is
  // the command layout's (mitcad#1951, framework/CommandLayout.hpp,
  // app/resources/layout/default.json), by the command's id.
  QStringList keywords; // other words the command search finds it by
  // Not offered anywhere in the UI (mitcad#4451): no ribbon button, menu
  // row or pinned button, not in the command search or Recent Commands
  // (commandUnavailable), not in the view's context menus or the
  // selection card; its layout entry is in `unplaced`. It still runs by
  // its id: the UI test driver's `command`, live MCP's ui_command. For a
  // command that is not usable yet (Build's Mount Component was hidden so
  // for the 0.88.0 release); unset it to show the command again.
  bool hiddenInUi = false;
  // Not offered on this computer now (mitcad#7161: Piping while no piping
  // library for subscribers is at hand), set and unset while the program
  // runs (CommandRegistry::setOffered): hiddenInUi then, on no toolbar and in
  // no menu (CommandLayoutStore::setWithheld), and in no list of commands
  // (Keyboard Shortcuts, live MCP's).
  bool withheld = false;
  Kind kind = Kind::Feature;
  Mode mode = Mode::Model;
  // A Model action that also runs in an open 2D sketch, which stays open
  // (Edit Parameters from the Manage tab and Quick Access, mitcad#2951);
  // not in a 3D sketch unless inSketch3d says so. A panel command marked
  // so (Add Annotation…, mitcad#5780) runs over the sketch, as a sketch's
  // own panels do, instead of finishing it as a feature from a sketch
  // does. Its keys keep its mode's contexts: in a sketch its action has
  // none (CommandRegistry::applyShortcut).
  bool inSketch = false;
  // With inSketch, also in an open 3D sketch (Add Annotation…, mitcad#5780:
  // a note on the 3D sketch's curve or point).
  bool inSketch3d = false;
  // A Model feature whose inputs are no profiles that is offered in an open
  // 2D sketch all the same (Intersection Curve from Sketch › Create ›
  // Project / Intersect, mitcad#4713): starting it finishes the sketch
  // first, as Extrude from a sketch does (MainWindow::startFeatureCommand),
  // and the sketch stays open when finishing is cancelled. Not in a 3D
  // sketch.
  bool finishesSketch = false;
  // A Model action that opens a new sketch and starts this sketch tool in
  // it (mitcad#7918: the 3D Curves menus' Line starts "sketch.line"). It has
  // the tool's name and icon; the command search lists it after the tool
  // itself (search::Candidate::startsSketchTool).
  QString startsSketchTool;

  // Feature commands.
  QString featureType; // the type of definition it adds and edits
  QStringList editsAlso; // other types it edits (Move/Copy: moves of occurrences)
  // Features of any type that this command made, which it edits in its
  // panel before their own type's editor (CommandRegistry::editorOf): the
  // definition, with the feature's "uid" added, that it claims. Mount
  // Component (mitcad#4533): the joint, points and holes a mount made;
  // holes, points and joints made otherwise keep their own panels.
  std::function<bool(const QJsonObject&)> editsMade;
  // A feature's inputs "operation" and "objects" (operationInputs)
  // follow what the model chooses from each preview's tool until the user
  // changes either (mitcad#289: Extrude joins the bodies its tool touches
  // and cuts those it goes into). An edit opts in only when a separate
  // preview of its stored geometry matches its stored operation and targets.
  // Manual operation, objects or cut-target choices end automatic mode.
  bool autoOperation = false;
  // An automatic operation transition may initialize command-specific
  // state (Extrude's Cut scope), without recording a deliberate user choice.
  std::function<void(CommandState&, const CommandContext&)> autoOperationApplied;
  // A new feature's preview asks the model which operation suits its tool
  // though the panel has no Operation row (Press Pull on a profile): the
  // answer comes in the report's "auto_operation" (previewReported).
  std::function<bool(const CommandState&)> asksOperation;
  // The tool's direction (+1 or -1; 0 when it has none to flip, as a
  // two-sided extrusion): a change is a direction flip (Flip, or the arrow
  // dragged through the start to a negative distance). A new feature's flip
  // whose preview fails with an operation chosen by hand tries the model's
  // other one (mitcad#2216, AutoOperationPolicy).
  std::function<int(const CommandState&)> toolDirection;
  // The check input that turns the tool's direction (Extrude's Flip): a
  // new feature's Cut or Join chosen by hand whose preview fails while the
  // other direction works checks or unchecks it once (mitcad#2283,
  // AutoOperationPolicy). Empty: the command turns nothing.
  QString toolFlip;
  // Sketch commands (U2): `build` gives a `sketch.*` command (or
  // {"commands": [...]}) instead of a feature definition; the preview runs
  // it and takes it back, OK keeps it as one undo step.
  bool sketchCommand = false;
  // Sketch commands: the name of the one undo step OK keeps when the
  // preview made more than one ("Change Options of Shelf board",
  // mitcad#2778: Edit Options' card, whose commands are model commands of
  // no sketch); unset or empty: "<command> in <sketch>".
  std::function<QString(const CommandState&, const CommandContext&)> undoLabel;
  // Sketch commands that make parts (mitcad#656: Gear Pair, Belt Drive):
  // the preview applies the commands, keeps the bodies they make and takes
  // them back at once, then draws those bodies as a preview draws a new
  // body (see-through blue, not picked, not in the browser), the first
  // time framed in the view's free area; OK applies them again. The
  // AppKit frontend (asynchronous commands) shows them applied.
  bool previewAsNew = false;
  // Sketch commands: the preview's answer once it applied, and an empty
  // object when it is taken back or failed, e.g. to draw what the command
  // removes (Clean Up Stale Projections, mitcad#252).
  std::function<void(const QJsonObject&)> sketchPreviewShown;
  // Sketch commands: the preview's answer as the panel's message reads its
  // warnings and notes, without what the command shows at an input of its
  // own (Edit Options' threads that stay cosmetic, mitcad#7715); unset: the
  // answer itself.
  std::function<QJsonObject(const QJsonObject&)> messageAnswer;
  // Sketch commands: a handle sketch mode draws in the sketch and drags
  // (mitcad#1563: Move/Copy's arrow pair), while it is shown; none hides
  // it.
  std::function<std::optional<SketchHandle>(const CommandState&)> sketchHandle;
  // Sketch commands: the pointer in the sketch is the command's while
  // `takes` says so (mitcad#2674: Trace Image's clicks, drags and brush
  // strokes), and sketch mode draws its guides (SketchPointer).
  SketchPointer sketchPointer;
  // Model commands (U4: materials, New Component): `build` gives
  // {"commands": [...]}, run on OK as one undo step named after the
  // command; nothing is previewed.
  bool modelCommand = false;
  // A feature command that is a model command as above for some inputs
  // (mitcad#2604: Wood Joint's dado, rabbet and tongue and groove between
  // BUILD parts of two components, `build_panel_joint`): while this says
  // so, `build` gives {"commands": [...]} and nothing is previewed.
  std::function<bool(const CommandState&)> modelCommandWhen;
  // A model command (modelCommand, or modelCommandWhen while it says so)
  // that is previewed (mitcad#4606: a pattern of a mounted component, each
  // copy mounted where it lands): its commands are applied, the bodies they
  // make kept and the commands taken back at once, and those bodies drawn
  // as a new body's preview (see-through blue, not picked); the model's
  // refusal is the panel's error, OK disabled. OK runs the commands again.
  // Not with asynchronous commands (nothing previewed there).
  bool previewModelCommands = false;
  // With previewModelCommands: occurrence paths ("O1/O4") whose bodies the
  // commands change where they are (mitcad#5579: Profile Frame's profiles
  // made of another component): their bodies after the commands are drawn
  // as the preview too, beside the ones the commands make.
  std::function<QStringList(const CommandState&)> previewModelOccurrences;
  // With previewModelCommands: the `warnings` of the commands' answers
  // (in words) shown in the panel as a warning while the preview is shown,
  // and on the status line once OK applied them (mitcad#5983: the joints
  // Profile Frame's corners could not make, as Profile shows a placing's).
  bool previewModelWarnings = false;
  // `build` gives one model command that changes a feature of the design
  // (mitcad#7018: Drive Joint's `drive_joint`), and the model's `preview`
  // takes it (with `as_command`): it is previewed as a feature is, the
  // design as it is and no undo step made, and OK runs it once.
  bool previewedCommand = false;
  // With previewModelWarnings: what a command's answer says as a warning, in
  // the words shown, instead of its `warnings` (mitcad#7286: Weld's Whole
  // Frame, the joints left out with their reasons). Called for each answer
  // of the preview, before the rows' notes are read again.
  std::function<QStringList(const QJsonObject& answer)> modelAnswerWarnings;
  // Inspections (U4: Measure, Interference, Section Analysis): the panel
  // shows the answer while the inputs change, OK closes it.
  std::function<Inspection(const CommandState&, const CommandContext&)> inspect;
  // The panel shows this inspection now (mitcad#6920: Place Component's
  // options take the size the hole chose), on the UI thread. True when what
  // the inputs offer changed with it: the panel's rows are read again. It
  // asks for no other inspection.
  std::function<bool(const Inspection&)> inspected;
  // A command of the inspection's rows (Inspection::rowCommands,
  // mitcad#7242) on the UI thread: its id, the rows' subjects and `run`,
  // which runs model commands as one undo step of their own, outside the
  // panel's, kept when it is canceled. True when the design changed: the
  // panel inspects it again. The panel may be gone when `run` returns
  // false.
  using RunRowCommands = std::function<bool(const QJsonArray& commands, const QString& label)>;
  std::function<bool(const QString& id, const QJsonArray& rows, const CommandState& state, CommandHost& host,
                     const RunRowCommands& run)>
      rowCommand;
  // With `inspect` and `apply`: OK is off from each change of the inputs,
  // not only from the inspection that follows it, until one without
  // Inspection::waits (mitcad#6519: Print Appearance).
  bool okWaitsForInspection = false;
  // The command changes nothing in the design while its panel is open
  // (mitcad#2281): Measure, Interference, Section Analysis and Print
  // Analysis. Work that arrives meanwhile (a Component from Web download, a
  // file dropped on the window) comes in at once beside it, where it waits
  // for any other command to close (docs/ui-conventions.md, "Work that
  // arrives while a command is open"). Not `inspect`, which design-changing
  // commands set too for their panel's result, nor `closeOnly`.
  bool changesNoDesign = false;
  // A read-only inspection that opens over a modeling command's panel
  // (mitcad#2769, GitHub mitcad/Mitcad#823: Measure during Extrude): the
  // command is set aside with its inputs, picks and preview, this panel
  // takes picks of its own, and its Close (or Esc) brings the command's
  // panel back as it was (MainWindow::openOverCommand). Not over an
  // inspection, a command started from a sketch, or one set aside already.
  bool opensOverCommands = false;
  // The command works on the bodies where the 3D view shows them
  // (mitcad#2328): an explode view shown stays shown while its panel is
  // open (outside sketch mode), and its picks are measured there
  // (CommandContext::shownExplode). Measure. Other commands show the design
  // assembled, as they change it.
  bool keepsExplode = false;
  // Whether OK keeps an inspection's section shown (Section Analysis), or
  // its overlay (Print Analysis, mitcad#620). With
  // `build` it is kept in the document (mitcad#41): `build` gives the
  // analysis' definition, OK adds it (`add_analysis`) or changes the one
  // edited (`edit_analysis`), and `load` fills the inputs from an entry of
  // the `analyses` query to edit it.
  bool keepsSection = false;
  // Whether OK keeps the inspection in the document as an analysis that is
  // not drawn, run again whenever it is opened (Interference, mitcad#2664):
  // `build` gives its definition and `load` fills the inputs, as with
  // keepsSection, but the panel leaves the shown section and analysis as
  // they are and OK keeps nothing shown.
  bool keepsAnalysis = false;
  // With keepsAnalysis (mitcad#7237: Tolerance Stack, whose typed rows a
  // closing OK would lose): OK is off while an input is missing or the
  // inspection fails or asks, and the analysis is kept or the panel stays
  // open. Without it such an OK closes the panel and keeps nothing.
  bool okNeedsAnswer = false;
  // What `load` fills the inputs from when the panel edits an item kept in
  // the document that is not a feature (an analysis; an image reference,
  // mitcad#782), as the log names it: "Editing analysis Section1 with
  // Section Analysis".
  QString editedKind = QStringLiteral("analysis");
  // Application commands with a panel (3D Print, mitcad#234): the inputs
  // are picked and checked as a feature's are (`build` gives an empty
  // definition, or the failure the panel shows), nothing is previewed, and
  // OK calls `accept`, which does the work outside the model's history;
  // false keeps the panel open. Cancelling this application panel keeps
  // model changes independently committed by its choices or companion
  // editors; there is no provisional model preview to take back.
  std::function<bool(const CommandState&, const CommandContext&)> accept;
  // An application panel's own preview of what OK does (mitcad#1097: the
  // Annotate panels' annotation, drawn dimmed): called with `build`'s
  // definition once it is complete, while the model is idle, and with an
  // empty one when the inputs are not complete and when the panel ends, to
  // take it away. It returns why there is nothing to show (the panel then
  // shows it as its error, OK disabled), empty when the preview is shown.
  // Not with asynchronous commands (no preview there).
  std::function<QString(const QJsonObject& def)> acceptPreview;
  // After `acceptPreview` has shown its preview: a warning the panel shows
  // under its inputs with OK still enabled (mitcad#2837, New Setup and
  // Edit Setup: why the setup cannot be machined as it stands, such as a
  // bar shorter than the part; OK keeps it all the same); empty: none.
  std::function<QString()> acceptWarning;
  // An application panel whose `build` and inputs read nothing of the
  // model (Send to Slicer, mitcad#1121): its OK is ready also while a job
  // computes the model (the panel's bed plan in the background), and OK
  // or Enter pressed then waits for the job's end and runs `accept`.
  // Not with `acceptPreview` (that reads the model).
  bool okWhileBusy = false;
  // An application panel whose empty fields' placeholders follow its
  // inputs (mitcad#2782: Threading's X2 and depth, worked out from the
  // thread table): the inputs' autoText and rowNote are asked again
  // whenever the inputs change, as a model command's are. Their functions
  // must not read the design while a job computes it.
  bool autoTextsFollowInputs = false;
  // The OK button's text when it is not "OK" (3D Print: Send).
  QString okLabel;
  // An application panel whose work needs no panel when the selection made
  // before it completes it (mitcad#1963: Export Face as DXF… on a selected
  // planar face writes at once): called when the command is run, before
  // the panel opens; true when it did the work, and no panel opens.
  std::function<bool()> runsAtOnce;
  // A model command whose OK the host does for some of its inputs
  // (mitcad#6002: New Component's In Its Own File asks for the file and
  // runs its steps through the main window): called on OK before anything
  // else. None: the usual OK (the root-with-bodies question, then
  // `build`'s commands); true: done, the panel closes; false: nothing was
  // done (cancelled, or refused and said why), the panel stays open.
  std::function<std::optional<bool>(const CommandState&, CommandHost&)> okBy;
  // The type of the one timeline feature that a command with commands of its
  // own makes (`modelCommand`, `sketchCommand` outside a sketch, `accept`;
  // mitcad#6699: Flat Pack's `flat_pack`, Form's `form`): its panel then has
  // the name field that a feature command's has, and OK names the feature in
  // the same undo step. `makesOneFeature`: whether it makes just one as the
  // inputs are now (Mesh Section's one section); unset: always.
  QString makesFeature;
  std::function<bool(const CommandState&)> makesOneFeature;
  // The `default_feature_name` query's fields for the inputs as they are
  // (mitcad#6699), where the feature's type alone does not give its default
  // name before the picks are there: a joint's kind, named by its type as
  // add_feature is asked to (`name_by_kind`), an edit's `follow_kind`.
  // Empty: not known until the inputs make a definition. Unset: by type.
  std::function<QJsonObject(const CommandState&, bool editing)> nameQuery;
  // Commands that run model commands of their own (BUILD, mitcad#375),
  // with `inspect` as their preview: OK (Enter) calls `apply`, which runs
  // them through the main window (each its own undo step, or one step for
  // several) and may change the inputs; false when the model refused (the
  // panel shows the reason and stays). With `repeats` the panel then stays
  // open for the next one (BUILD's Place, the next profile), its Cancel
  // named Close: what was applied stays; else it closes.
  std::function<bool(CommandState&, const CommandContext&)> apply;
  bool repeats = false;
  // With `repeats`, whether what it applies now is one of several
  // (mitcad#6923: Place Component of a component without a mount frame goes
  // to the origin, where a second one would lie on the first: its panel
  // closes, with Cancel). None: always.
  std::function<bool()> repeatsNow;
  bool staysOpen() const { return repeats && (!repeatsNow || repeatsNow()); }
  // Sketch commands whose picks apply at once (mitcad#3836, GitHub
  // mitcad/Mitcad#1337: Project): each pick taken in the first selection
  // input runs the commands `build` gives for it alone (a state with only
  // that pick), as one undo step, and stays in the input; a second pick of
  // it in the same run takes back what it added with the commands
  // `takeBackPick` gives (one undo step). A pick the model refuses, or one
  // that adds nothing, is not taken and leaves the others as they are.
  // Nothing is previewed; OK, Esc, a plain right-click in the view and
  // another sketch command end it, keeping what was applied.
  bool appliesEachPick = false;
  // appliesEachPick: the commands that take back what one pick added, from
  // the answers its commands gave and those of the picks still applied
  // (what they reused stays); empty when it added nothing.
  std::function<QJsonArray(const QJsonArray& answers, const QVector<QJsonArray>& kept, const CommandContext&)>
      takeBackPick;
  // Editing a feature with `apply` (mitcad#1812: a derived part's panel,
  // whose edit is BUILD's or the component's own command): the timeline
  // stays where it is, the feature is not rolled back, and `apply` runs the
  // edit's commands on the design as it is (one undo step of their own).
  bool editInPlace = false;
  // Shift + click on OK starts the next one (mitcad#2670, GitHub
  // mitcad/Mitcad#726: the construction commands, mitcad#5784 every one
  // but Points from Coordinates;
  // Constraint, mitcad#3027, which has no Apply): OK
  // as a plain click does, and once the feature is added the same command
  // opens again as Repeat opens it, from the settings the OK left, its
  // picks empty. A new feature's only, not an edit's (but editCopy); Enter and a plain
  // click end the command as before. Cancel in the next one keeps what
  // the first added.
  bool okAgain = false;
  // With okAgain, a panel that applies (`apply`, not `repeats`) keeps its
  // panel after a Shift + click on OK instead of opening again: the inputs
  // as `apply` left them, as a repeating panel does (mitcad#4533: Mount
  // Component, whose next side click mounts the next one). A plain OK
  // closes it.
  bool okAgainKeepsPanel = false;
  // With okAgainKeepsPanel and editInPlace, what a Shift + click on OK does
  // in an edit (mitcad#7314: Mount Component): the edit ends with nothing
  // changed and its panel goes on as a new one, which makes a copy of what
  // was edited (CommandSession::copyEdited). Without `begin` an edit's
  // Shift + click is a plain OK.
  struct EditCopy {
    // Whether this edit offers it, by the inputs as loaded; always without.
    std::function<bool(const CommandState&)> offered;
    // Takes what binds the inputs to the edited feature out of them, the
    // pick the copy needs anew too; the other inputs stay as the panel has
    // them. Changes nothing in the design.
    std::function<void(CommandState&, const CommandContext&)> begin;
    // OK's tooltip in the edit, the plain click and the Shift-click in it.
    QString tooltip;
  };
  EditCopy editCopy;
  bool copiesEdit(const CommandState& state) const {
    return okAgain && okAgainKeepsPanel && editInPlace && editCopy.begin &&
           (!editCopy.offered || editCopy.offered(state));
  }
  // A third button beside OK and Cancel (mitcad#7113: Add Comment's OK and
  // Share with AI). It finishes the command exactly as OK does, one undo
  // step, and calls `done` once the panel has closed; nothing is called when
  // OK would be refused or the model refuses. Enabled when OK is; Enter
  // stays OK's. For the user alone: no agent's click or key reaches it, and
  // an agent's OK is the plain one (agent::markUserOnly); just after an
  // agent changed the panel a press only asks to look again. Only for a
  // `modelCommand` whose OK runs `build`'s commands, a new one, not an
  // edit; without a `label` there is no such button.
  struct OkThen {
    QString label;
    QString tooltip;
    // Its own keys, the first shown in the tooltip: the button never takes
    // the keyboard. Also in fixedShortcutBindings, so that no command of
    // the user's has them.
    QList<QKeySequence> keys;
    // What an agent that clicks it or types its keys is told, after
    // "<label> ".
    QString agentRefusal;
    // What the user is told whose press came just after an agent changed
    // the panel (CommandSession::noteAgentChange).
    QString changedHint;
    // The last of `build`'s commands as it ran, and the model's answer to
    // it (the id of what it made). Called after the panel has closed and
    // its "Done." is shown: a message of its own stays.
    std::function<void(const QJsonObject& command, const QJsonObject& answer)> done;
  };
  OkThen okThen;
  bool hasOkThen(bool editing) const { return !editing && !closeOnly && !okThen.label.isEmpty(); }
  // With `inspect` and `build` (mitcad#8108: Draft Analysis' option to open
  // Silhouette Curve): the command that follows an OK that kept the
  // analysis, asked with the inputs as OK left them; none when nothing
  // follows. It opens once the panel has closed and the model is idle, with
  // its own preview, OK and Cancel; what this command kept stays whatever
  // becomes of it.
  struct Next {
    QString command; // its id
    // A definition its `load` starts the panel from; the inputs it leaves
    // out keep their defaults. The panel makes a new feature all the same.
    QJsonObject definition;
    // The component its feature goes into, activated first as an undo step
    // of its own when another one is active; empty: the active one.
    QString component;
  };
  std::function<std::optional<Next>(const CommandState&)> opensNext;
  // The check input that suppresses the feature (mitcad#2293: Constraint's
  // Suppress): OK adds the feature and sets its suppression
  // (`suppress_feature`) in the same undo step; an edit starts from the
  // feature's suppression and OK sets it as checked. The preview shows the
  // feature as it holds when it is not suppressed.
  QString suppressInput;
  // A panel that only shows something (Measure, mitcad#1010): one Close
  // button in place of OK and Cancel; Enter and Esc close it too.
  bool closeOnly = false;
  QVector<InputDef> inputs;
  // The lists whose rows the panel edits one at a time in inputs of its own
  // (mitcad#7196, EditedRows.hpp: a wing's sections): the session evaluates
  // the values of the rows not shown, follows a renamed parameter in them
  // and shows the fields again when another row is chosen.
  std::vector<std::shared_ptr<const EditedRows>> editedRows;
  // Fills the inputs from the selection made before the command, instead
  // of each item going to the first input that takes it (3D Print: a face
  // stands for its body, an occurrence for the bodies shown in it, nothing
  // for every shown body).
  std::function<void(const Selection&, CommandState&, const CommandContext&)> preselect;
  // Called with the selection made before the command once its items went
  // to the inputs that take them (without `preselect`), before `init`
  // (Extrude: a face its Profiles did not take is refused there instead of
  // the newest unused profile standing in for it, mitcad#535).
  std::function<void(const Selection&, CommandState&, const CommandContext&)> preselected;
  // Editing: called once the timeline is rolled back to the edited feature.
  // `load` runs before that, on the model as it is at the marker, after the
  // feature: items that depend on the model are resolved again here
  // (Extrude's profile face, which its own extrusion took away after it,
  // mitcad#535).
  std::function<void(CommandState&, const CommandContext&)> rolledBack;
  // Defaults that depend on the model (the newest profile, ...), after the
  // inputs' own defaults and the selection made before the command.
  std::function<void(CommandState&, const CommandContext&)> init;
  // Called when the model changed outside the inputs while the panel is
  // open (a note row's button, a window beside the panel: mitcad#655, 3D
  // Print's Printer and Process follow the design's), before the panel
  // shows the inputs again: the inputs that show the model follow it.
  std::function<void(CommandState&, const CommandContext&)> modelChanged;
  // A light bulb or an eye changed while the panel is open (the Browser's,
  // a visibility command) counts as such a change: modelChanged is called
  // and the inputs are shown again (mitcad#2222: the Plates panel, where a
  // hidden body leaves the first plate).
  bool followsVisibility = false;
  // Called once when the command ends (OK, Cancel, Close or discarded),
  // with whether it was committed: what it opened beside its panel goes
  // with it (BUILD's part picker, mitcad#418).
  std::function<void(bool committed)> ended;
  // Called on the UI thread once the panel is open and after every change of
  // its inputs (a pick, a pick taken out, a choice, a value), with the inputs
  // as they then are: what the command shows beside its panel follows them
  // (mitcad#7326: the view that goes to a component while its mount face is
  // asked for). It changes no input, and it comes again for the same inputs.
  std::function<void(const CommandState&, const CommandContext&)> inputsFollowed;
  // The size a new feature's panel settings are kept with (mitcad#1298,
  // framework/RememberedValues.hpp, app/COMMANDS.md "Remembered values":
  // Thread's first cylindrical face, its diameter and side), none while it
  // is not known. When set, a new feature's OK keeps every value, choice
  // and check of the panel with it, and once a pick or the selection made
  // before the command makes the size known, a panel whose size matches the
  // kept one starts from those settings, but for the inputs the user
  // changed before. Editing a feature and Cancel keep nothing.
  std::function<std::optional<PanelSizeKey>(const CommandState&, const CommandContext&)> settingsKey;
  // The state beside the inputs that says which of them the user set by
  // hand (mitcad#1845), its objects' and checks' keys: Hole's typed size
  // fields and Depth, Thread's chosen size, BUILD's typed offsets. Repeat
  // (mitcad#1686) sets them as the last OK left them after the inputs and
  // their reactions, which take every restored value as set by hand: a
  // field that followed its driver follows it again, one typed stays typed.
  // A hidden text input's key is kept too (mitcad#3027: Constraint's
  // "holder", the component chosen to hold the picks, which Shift + click
  // on OK keeps for the next one).
  QStringList repeatState;
  // Items drawn in a colour of their own while the panel is open, besides
  // the inputs' picks (3D Print's print bed faces to choose from,
  // mitcad#857); a click on one picks it as on the item. Asked whenever
  // the highlights are drawn again (CommandSession::ask).
  std::function<std::vector<std::pair<SelectionItem, QColor>>(const CommandState&)> marks;
  // Whether the marks are drawn alone, with only the active input's picks
  // beside them (unset: always, mitcad#857 review). 3D Print's bed face in
  // use (mitcad#1109) is drawn beside the bodies' picks, alone only while
  // a face is asked for.
  std::function<bool(const CommandState&)> marksAlone;
  // Esc while the panel is open (mitcad#857: 3D Print's bed face choice,
  // where Esc ends the question, nothing sent): true when the command took
  // it (the inputs follow, as after a change); otherwise Esc cancels.
  std::function<bool(CommandState&, const CommandContext&)> escape;
  // A route laid by clicks (mitcad#1713: Flex). Backspace while the pointer
  // is over the view and no field is being typed in: true when the command
  // took it (its last node taken back; the inputs, the highlights and the
  // preview follow, as after a change).
  std::function<bool(CommandState&, const CommandContext&)> backspace;
  // An edit session with its own undo (mitcad#1713: a Flex item's, owner
  // 14.11.2026, as in sketch editing): Ctrl+Z (the Undo key) while the panel
  // is open and no field is being typed in takes the session's last change
  // back; true when the command took it (the inputs, the highlights and the
  // preview follow, as after Backspace). The model's history is not touched:
  // OK still makes the whole session one undo step.
  std::function<bool(CommandState&, const CommandContext&)> undo;
  // OK is coming (Enter, the button, a click that confirms): the command
  // drops what only follows the pointer; true when that changed the state,
  // so that the preview is computed again before OK adds what it shows.
  std::function<bool(CommandState&, const CommandContext&)> confirming;
  // Asked after each click the command took (a pick of an input with
  // onPick, a point on its cursor plane): true makes the click OK too, as
  // Enter would (a double click, an end on an end port).
  std::function<bool(CommandState&)> clickConfirms;
  // A cheap preview while the pointer moves (mitcad#1713: Flex's route
  // without its solid). When set, a hoverPreview or cursorPlaneMoved that
  // returns true does not ask for the feature's preview: the feature's
  // shown preview is taken away, this definition is previewed at once (as
  // the command's add_feature or edit_feature; nothing of it is drawn by
  // the session), `lightPreviewShown` is called while the model holds it
  // (`ok` false with the model's `error` when it was refused or the
  // definition is not complete), and the model's preview is dropped
  // again. The command reads what it draws there (the host's queries, its
  // viewer). The feature's own preview follows once the pointer has
  // rested, or at the next change of the inputs.
  std::function<Built(const CommandState&, const CommandContext&)> lightPreview;
  std::function<void(bool ok, const QString& error, CommandState&, CommandHost&)> lightPreviewShown;
  // With lightPreview, a preview of the pointer alone (mitcad#1713: Flex's
  // route follows the pointer over the places a node can take): a move
  // neither takes the feature's shown preview away nor asks for it again
  // (the feature's preview does not follow the pointer); `lightPreviewMoved`
  // is called (the command draws what costs no model call), and the light
  // preview runs at once when this returns true for the state after the
  // move (live), else once the pointer has rested 300 ms. It is computed on
  // the model's worker where the host can, the view going on, and what the
  // command drew stays until `lightPreviewShown` replaces it in place
  // (mitcad#1952). One at a time: moves meanwhile ask for one more once it
  // ends, of the pointer's last place; a click, a value and OK stop it.
  std::function<bool(const CommandState&, const CommandContext&)> lightPreviewLive;
  std::function<void(CommandState&, CommandHost&)> lightPreviewMoved;
  std::function<Built(const CommandState&, const CommandContext&)> build;
  // The preview of the value field that has the keyboard (mitcad#5096: a
  // joint's Minimum, Maximum or Rest Value shows the moving component
  // there): while a shown value field `input` (its InputDef id; `scope` is
  // its row's state in a list, CommandState::rowIndex, else the whole
  // state) has the keyboard (given by the user: a click, Tab, its step
  // buttons; a field the panel focused by itself once it is typed into),
  // the preview shows what this returns for
  // `build`'s definition; the definition unchanged when the field moves
  // nothing. Preview only: OK, Apply, the panel's Animate and every other
  // reader of `build` take `build`'s own definition. When the field loses
  // the keyboard, the preview of `build`'s definition comes back. Not with
  // a preview that leaves rows out (CommandDef::previewCompleteRows while a
  // row waits for its picks), whose rows are not the state's.
  std::function<QJsonObject(const QJsonObject& def, const QString& input, const CommandState& scope)> previewFocused;
  std::function<std::vector<PreviewMarker>(const QJsonObject&)> previewMarkers;
  // As previewMarkers, with the inputs' state (in its place when set): the
  // markers may follow the hover (BUILD's junctions of the profile under
  // the mouse, mitcad#375).
  std::function<std::vector<PreviewMarker>(const QJsonObject&, const CommandState&)> previewMarkersIn;
  // The markers of the picks themselves (mitcad#3467: Blend Curve's chosen
  // ends): from the inputs' state alone, drawn whatever the preview does,
  // from the first pick on (before the other inputs have theirs, while the
  // preview is computed or has failed), each in the colour of its
  // PreviewMarker::input. Called while the model is idle (it may query).
  std::function<std::vector<PreviewMarker>(const CommandState&, const CommandContext&)> pickMarkers;
  // The marker of what a click on `item` would give the active selection
  // input `input` (mitcad#3467: the end of the curve under the pointer a
  // Blend Curve would join), `item.at` where the pointer is on it in its
  // component's coordinates, as a click's: drawn as provisional while the
  // pointer is over an item the input takes, gone when the pointer leaves
  // it or the view, when the input refuses it and once a click picks it.
  // None: no marker. Called while the model is idle (it may query).
  std::function<std::optional<PreviewMarker>(const QString& input, const SelectionItem& item, const CommandState&,
                                             const CommandContext&)>
      hoverMarker;
  // hoverMarker's marker is of the item alone, not of where the pointer is
  // on it (mitcad#4350: a joint origin's frame): asked once as the pointer
  // comes onto an item, not at each move over it; asked again on another
  // item, for another active input and after the pointer left the items.
  // A marker with a direction is drawn as an arrow from it, with
  // PreviewMarker::captioned its caption beside it.
  bool hoverMarkerByItem = false;
  // The prompt for a selection input still to be picked (previewReady's)
  // under the panel's title instead of with the messages under the fields
  // (mitcad#3467, Blend Curve): in the window's text at body size in
  // DemiBold, so that what to pick next reads first.
  bool pickPromptAbove = false;
  // A feature preview's report came, before it is shown: the command may
  // add to the report what the panel shows of it, and returns true when it
  // changed the inputs, so that the preview is computed again instead
  // (mitcad#475: a new cut's hidden targets start unchecked); the handles
  // and toggles in the view follow those inputs at once (mitcad#3745). It
  // must not query the model: the preview may still be applied.
  std::function<bool(QJsonObject& report, CommandState&)> previewReported;
  // Where the shown preview moves a pick (mitcad#1745: Joint's origin on
  // the component its preview moves): the move of the pick's highlight
  // from where the design has it; none draws it there.
  std::function<std::optional<gp_Trsf>(const SelectionItem&, const CommandState&, const CommandContext&)>
      pickMoved;
  // Options of a new feature's add_feature command beside its definition,
  // in its preview and on OK (mitcad#1632: Thread's fit_faces and shared,
  // which fit the faces to the thread in the same undo step); not for an
  // edit.
  std::function<void(QJsonObject& command, const CommandState&)> addOptions;
  // Options of an edit's edit_feature command beside its definition, in
  // its preview and on OK (mitcad#4634: a construction plane's or axis's
  // display_size, set in the edit's undo step); none for a new feature.
  std::function<void(QJsonObject& command, const CommandState&)> editOptions;
  // A provisional presentation while a handle is dragged (mitcad#636,
  // framework/DragProxy.hpp): what dragging value input `key` to `value`
  // does to the tool of the exact preview computed from the inputs
  // `shown`, the inputs being `now` otherwise. None: no proxy, the exact
  // preview only (an unsupported case, or other inputs changed since).
  // It must not query the model: it runs while the model computes.
  std::function<std::optional<DragProxyRule>(const CommandState& shown, const CommandState& now,
                                             const QString& key, double value)>
      dragProxy;
  // A provisional motion while a handle is dragged (mitcad#838,
  // framework/CommandSessionProxy.cpp): asked with the inputs of each exact
  // preview while the model is idle (it may query), the motion they give.
  // While a handle is held, the bodies the exact preview moves or places
  // are drawn where the dragged value puts them (their meshes only moved,
  // no model preview), and the exact preview waits for the drag to pause
  // or end. None: the exact previews only.
  std::function<std::optional<DragMotion>(const CommandState&, const CommandContext&)> dragMotion;
  // The mouse moved onto another item of the view (an invalid one: off the
  // bodies); true when it changed the state, so that the markers are drawn
  // again (no preview is computed for it).
  std::function<bool(const SelectionItem&, CommandState&, const CommandContext&)> hover;
  // The mouse moved over an item of the view, `at` where it is now (in the
  // item's component's coordinates), or off the items (an invalid item:
  // off the bodies, out of the view): true when it changed the state so
  // that the preview is computed again (BUILD: an end click's part
  // straight or turned before the click, mitcad#417). Not while the model
  // computes or the view is navigated.
  std::function<bool(const SelectionItem&, CommandState&, const CommandContext&)> hoverPreview;
  // A left drag in the view that the command takes on a plane of its own
  // (mitcad#3997: Place Component's block of cells of a grid), instead of
  // the view's window selection. While `dragPlane` gives a plane (in the
  // design), a left press without keys in the view (not on the orientation
  // cube, a handle or a panel over it, not a press the navigation scheme
  // takes) asks `planeDragged` with Pressed and the point where the
  // pointer's ray meets the plane (from and to alike): true takes the
  // press. The view then draws no rubber band and picks nothing; each move
  // past the click distance gives Moved with the press's point and the
  // pointer's (true redraws `viewZones`; it must not query the model and
  // runs while the model computes); the release gives Finished (taken once
  // the model is idle; true: the state changed, the inputs are shown and the
  // preview computed again); Escape, the pointer cut off or a release
  // without a drag gives Cancelled (a release without a drag is then the
  // click it was, for the pick input). The navigation's drags (other
  // buttons, keys) stay the view's.
  std::function<std::optional<gp_Ax3>(const CommandState&)> dragPlane;
  std::function<bool(const gp_Pnt& from, const gp_Pnt& to, PlaneDragPhase, CommandState&, const CommandContext&)>
      planeDragged;
  // A left drag in the view over the bodies' items (mitcad#4145: Curve on
  // Face's fit points dragged along their face), taken as a drag on the
  // command's plane is (dragPlane) but told what a click would pick under
  // the pointer (OcctViewer::itemAt: the item, with `at` where the pointer
  // is on it in its component's coordinates; an invalid item off the
  // items). A left press without keys (as dragPlane's) asks `itemDragged`
  // with Pressed: true takes the press. Each move past the click distance
  // gives Moved (it must not query the model; true: the state changed, the
  // preview follows and the markers are drawn again once the model is
  // idle); the release Finished (taken once the model is idle; true: the
  // inputs are shown and the preview computed again); Escape, the pointer
  // cut off or a release without a drag Cancelled (such a release is then
  // the click it was, for the pick input). Not with dragPlane.
  std::function<bool(const SelectionItem& under, PlaneDragPhase, CommandState&, const CommandContext&)> itemDragged;
  // What an item drag also picks under the pointer besides the active
  // input's kinds (mitcad#4413: Curve on Face's first or last point let go
  // on the end of a curve, an edge, a sketch point or a vertex snaps onto
  // it): asked at the drag's first move; from then until the drag ends the
  // view also picks these kinds, those `itemDragTakes` takes (none: all of
  // them), and `itemDragged` is given whichever a click there would pick
  // first. Empty: the input's kinds alone, as before. Neither may query
  // the model.
  std::function<SelectFilter(const CommandState&)> itemDragKinds;
  std::function<bool(const SelectionItem&, const CommandState&)> itemDragTakes;
  // Lines the command draws over the view in colours of their own
  // (mitcad#3997: the cells of a grid under the pointer and under a drag),
  // in the design, without a preview: asked again with the handles, after
  // each move `cursorPlaneMoved` takes and each step of a drag on the
  // command's plane. It must not query the model.
  std::function<std::vector<ViewZone>(const CommandState&, const CommandContext&)> viewZones;
  // A point on a plane wherever the mouse is in the view (mitcad#1196:
  // BUILD's first part on a chosen origin or construction plane). While
  // `cursorPlane` gives a plane (in the design's coordinates), each move of
  // the mouse over the view gives `cursorPlaneMoved` the point where the
  // pointer's ray meets the plane (none when the mouse left the view or the
  // ray misses the plane), and each click in the view (not a window, not on
  // the orientation cube or a panel over the view) gives `cursorPlaneClicked`
  // that point; a Shift + click is then also OK. Both return true when they
  // changed the state, so that the preview is computed again. The command's
  // pick input should take nothing from the view meanwhile: the click
  // still reaches it. Without `cursorPlaneClicked` the clicks stay the pick
  // input's as without a plane (mitcad#3997: Place Component follows the
  // pointer over a grid's plane between the faces under it). Not while the
  // model computes or the view is navigated (a move then is taken once the
  // model is idle).
  std::function<std::optional<gp_Ax3>(const CommandState&)> cursorPlane;
  std::function<bool(const std::optional<gp_Pnt>&, CommandState&, const CommandContext&)> cursorPlaneMoved;
  std::function<bool(const gp_Pnt&, CommandState&, const CommandContext&)> cursorPlaneClicked;
  // Fills the inputs from a definition to edit: the `feature` query's def,
  // with the feature's "uid" added (see CommandContext::valueText).
  std::function<void(const QJsonObject&, CommandState&, const CommandContext&)> load;
  // Whether the feature's hover text and selection card read its key
  // value and sizes through `load` (featurePresentation); false for a load
  // that asks the model much (mitcad#1812: Derived Component's four
  // queries), whose features keep the plain hover text.
  bool loadForHover = true;
  // Fills the inputs for the feature's hover text and selection card only
  // (featurePresentation), in place of `load`, for a command whose `load`
  // reads the model into state that its panel keeps beside the inputs: a
  // hover text is built also while the panel runs (Flex, mitcad#1971: its
  // library's types and end ports, its edit session's Undo). Unset: `load`.
  std::function<void(const QJsonObject&, CommandState&, const CommandContext&)> hoverLoad;
  // Whether the inputs can hold all of a definition of `featureType`, so
  // that editing loses nothing (every definition when unset).
  std::function<bool(const QJsonObject&)> canEdit;
  // Why canEdit refuses a definition, in words for the person who wanted to
  // edit it (mitcad#1885): what the panel does not hold, such as "An origin
  // is geometry the panel cannot show, …"; empty or unset: the plain notice
  // that the feature has no edit panel.
  std::function<QString(const QJsonObject&)> editRefusal;
  // A log line after OK, such as "Added fillet on 4 edge(s)".
  std::function<QString(const CommandState&, const CommandContext&)> describe;
  // The feature's key value (mitcad#1235), which the timeline's and the
  // Browser's hover text and the selection card show on a line of their
  // own before its sizes (`featurePresentation`): the choices named by
  // `keyInputs`, each shown as "Label: Option" while it is visible (a
  // pattern's Pattern Type), or the text of `keyText` when that is set
  // and gives one (a thread's size, `M76x2 6H, internal, modelled`).
  QStringList keyInputs;
  std::function<QString(const CommandState&, const CommandContext&)> keyText;
  // What the panel shows under the inputs after a successful preview, not
  // as an error, before the feature's warnings (Gear, mitcad#472: the
  // derived diameters and the centre distance of a mesh); none when empty.
  std::function<QString(const CommandState&, const CommandContext&)> note;
  // Lines drawn over the view while the panel is open, in design
  // coordinates (mitcad#656: the belt's pitch line of a Pulley's Check
  // Belt); asked again with the handles, when the model is idle.
  std::function<std::vector<std::vector<gp_Pnt>>(const CommandState&, const CommandContext&)> viewLines;
  // Whether describe reads the model as it was before OK (edges a fillet
  // rounds are gone after it), not after (the datum a feature added).
  bool describeBefore = false;
  // The preview's tool is the splitting or trimming tool as the feature
  // extends it (mitcad#712: Split Body, Split Face, Trim; the model gives
  // one while Extend is checked and the tool is a plane or a face): drawn
  // see-through orange, in the tool input's colour, instead of blue.
  bool extendedToolPreview = false;
  // The preview's tool always removes material, whatever the definition's
  // `operation` says (Hole, mitcad#1743: a hole cuts; Cell Grid, Dogbone,
  // Kerf Cuts and Router Edge, mitcad#4891): what it removes is
  // drawn see-through red over the result as a cut's is, not blue
  // (mitcad#6251, CommandSessionCut.cpp).
  bool cutPreview = false;
  // The bodies the preview makes told apart (mitcad#2691: Split for Print
  // Bed's pieces and pins), by a made body's uid: a piece is drawn in one
  // of two alternating tones, so that pieces side by side differ (the
  // tones as on a chessboard, by the places of the pieces' boxes along
  // each axis), and a part that joins them in a contrasting tone. Unset:
  // every made body in the preview's one blue.
  enum class PreviewTone { Plain, Piece, Part };
  std::function<PreviewTone(const QString& uid)> previewTone;
  // How the preview's bodies are shown while the panel is open, by the
  // inputs (mitcad#7196: Wing Structure's View, the ribs alone or inside a
  // see-through wing): `name` tells one look from another, in the log too
  // ("Preview Wing Structure shows: Ribs Only"), and `of` gives a body's by
  // its uid, `made` for one the command makes. A changed name draws the
  // same preview again, nothing is computed and the camera stays; the
  // definition, what OK makes and the light bulbs know nothing of it, and
  // it is gone with the panel. It must not query the model. Unset: every
  // body as the design and the preview draw it. `beside`: bodies of the
  // design that the look speaks of also while they are hidden (the source
  // wing, which a finished structure hides): each is drawn as `of` says
  // where the view does not show it already.
  enum class PreviewLook { Shown, SeeThrough, Hidden };
  struct PreviewBeside {
    QString uid;
    QString occurrence; // the one that places it, as SelectionItem::occurrence
    std::shared_ptr<geometry::Shape> shape;
    gp_Trsf at; // where that puts it in the design
  };
  struct PreviewLooks {
    QString name;
    std::function<PreviewLook(const QString& uid, bool made)> of;
    std::vector<PreviewBeside> beside{};
  };
  std::function<PreviewLooks(const CommandState&)> previewLooks;
  // A feature preview is shown, or there is none of these inputs, and the
  // model is idle again (mitcad#7196): the command may ask the model about
  // the definition (Wing Structure's findings, the ribs' outlines).
  // `failure`: why nothing is previewed, as the panel's message says it;
  // empty for a preview shown. True when what the inputs, `viewZones`,
  // `viewLines` or `previewLooks` give changed with it: they are shown
  // again, no preview is computed. It may choose another row of `editedRows`.
  std::function<bool(CommandState&, const CommandContext&, const QString& failure)> previewSettled;
  // Model commands that OK runs after the feature's own, in the same undo
  // step (mitcad#7196: Wing Structure's Show Wing, a visibility); none:
  // empty. Asked at OK, also of an edit, once the feature is there; one the
  // model refuses leaves the feature as added. As suppressInput, not in the
  // asynchronous commit.
  std::function<QJsonArray(const CommandState&, const CommandContext&)> alsoOnOk;
  // The panel's title row has Edit Parameters… (CommandPanel::
  // addHeaderAction, mitcad#564) also without a value field, for a command
  // that reads what that window edits (mitcad#2691: Table Pattern's
  // tables).
  bool parametersButton = false;
  // The settings its card's title row settings button opens (mitcad#5827:
  // a PreferenceLink's id, framework/PreferenceLinks.hpp), between Edit
  // Parameters and Help. Empty: derived from the inputs (settingsLinkOf:
  // `autoOperation`, an input's `preferenceLink`, a `defaultDistance`
  // length, a choice shown as icon buttons), so that most commands need none.
  QString settingsLink;
  // Its selection rows go beside their labels where they fit there whole
  // (mitcad#6089: Extrude's card): their small buttons (▸, ✕) stand 4 px
  // from the field, as the buttons beside a choice do, and a row counts the
  // form's spacing between a label and its field in its minimum
  // (ReadableFieldBox::setSpacingCounted), so that beside its label it
  // always has the room "Selecting…" needs and goes under it otherwise. An
  // empty row that stands for something (`emptyShows`: Along's Sketch
  // normal) says "Selecting…" alone where both do not fit.
  bool compactSelectionRows = false;
  // Where the handles (the value inputs' manipulators) and `viewLines`,
  // worked out in the part's own coordinates (its feature's component's),
  // are seen in the design: the occurrence its placement was picked in
  // (mitcad#1743: a hole on a face of a component placed elsewhere drew
  // its handles where the component's coordinates put them, away from the
  // hole). Called with the handle's state (a list row's for a row's
  // input); none: drawn as they are (the root).
  std::function<std::optional<gp_Trsf>(const CommandState&, const CommandContext&)> handlesSeenAt;

  // Actions and tools.
  std::function<void()> run;
  std::function<bool()> enabled; // besides the mode; always when unset
  // Why `enabled` says no, for a disabled button's tooltip (the quick-access
  // group, mitcad#1090: Save's "no unsaved changes"); a generic reason when
  // unset.
  std::function<QString()> disabledReason;
  // Also while a command's panel is open (U5: the view's commands, which
  // change no model: Fit, standard views, styles, ...).
  bool duringCommands = false;
  // Its key pressed where its toolbar button is out of sight shows its place
  // first (mitcad#7828: Fixed from the Design workspace shows its study's tab
  // in Simulate). Asked before anything changes, so that what the command is
  // for (the study) is settled as the user sees it; the step it returns runs
  // right before the command starts, which it does not when that is false. No
  // step: nothing to show. Set by a command that knows its place itself, and
  // never asked for a click, a menu or the command search (CommandOrigin).
  std::function<std::function<bool()>()> placeForKey;
  // An action that reads nothing of the document runs also while a job
  // computes it, instead of waiting until the model is idle (mitcad#4673:
  // Send Feedback during a preview that did not end; what it would read of
  // the design it says it cannot take then). It runs without a look at
  // `enabled`: Cancel Solve with nothing to cancel does nothing (mitcad#6426).
  bool whileModelBusy = false;

  // The view's context menu (mitcad#494; app/COMMANDS.md, "The view's
  // context menu") offers a feature command whose first selection input
  // takes everything selected, in the submenu of its kind: first when the
  // selection alone completes it (completedBy), else under More. What the
  // inputs cannot say is said here: a command that works on surface bodies
  // only is offered for their items only; `offeredFor`, when set, must also
  // hold for the command to be offered; `completes`, when set, says whether
  // a selection its inputs would complete does, in place of the rule for
  // creation commands. An action (no inputs) with `offeredFor` is offered
  // where that holds, first in the submenu of its kind.
  bool surfaceBodiesOnly = false;
  std::function<bool(const Selection&)> offeredFor;
  std::function<bool(const Selection&)> completes;
  // When set and it holds, the command takes the whole selection although
  // its first selection input does not: the items go to the inputs that
  // take them, as a selection made before a command does, and complete it
  // (unless `completes` says otherwise). Plane Perpendicular to Face at
  // Point for a face with a point (mitcad#2111).
  std::function<bool(const Selection&)> takesSpread;
  // When set and it holds for the selection, the view's context menu
  // offers the command at its top level instead of in its kind's submenu,
  // and the browser's rows offer it for the rows selected
  // (MainWindow::offersCommand; mitcad#735: Move/Copy for bodies and
  // placed components, takenWholeByOneOf). It says on its own which items
  // the command takes.
  std::function<bool(const Selection&)> offeredAtTop;
  // The ribbon's label under the command's button where its name is long
  // (Preferences › Display › Toolbar labels, mitcad#1936): "Sketch" for
  // Create Sketch, translated in the context RibbonLabel
  // (QCoreApplication::translate); empty, the button shows the name.
  QString shortLabel;
  // Its toolbar button is kept apart from the buttons beside it on the
  // row by kKeptApartGap (12 px, mitcad#4622: Cancel Sketch beside Finish
  // Sketch), in every order the user gives the group's buttons
  // (Ribbon::spaceApart).
  bool spacedApart = false;
  // Its toolbar buttons stand in for another command while this says so
  // (mitcad#6426: Solve is Cancel Solve while the study is solved): the id
  // of the command they show and run then, with its icon, label, tooltip
  // and enabled state; empty, the command's own. Its menu rows, its search
  // entry and its id stay as they are. `standIns` lists every command it
  // may give: the button keeps the widest of their labels and its own, so
  // that nothing on the row moves when it changes (Ribbon::applyStandIns),
  // and the second click of a double-click on it does not reach the
  // command it has just become.
  std::function<QString()> standIn;
  QStringList standIns;
  // The word under the icon while a stand-in is shown, for one short enough
  // to keep the button's width ("Cancel" for Cancel Solve, whose tooltip
  // says the whole name; translated in the context RibbonLabel); empty, the
  // stand-in's own label.
  QString standInLabel;
  // A plain left click on empty space clears the picks (mitcad#5069:
  // Measure, for an easy reset): a click (not a window selection, no Ctrl,
  // Shift, Alt or Meta held) in the 3D view where it picks nothing and
  // nothing the view can pick lies under it (OcctViewer::emptySpaceAt)
  // empties every shown selection input but a standing reference
  // (InputDef::standingReference), and the first of them takes the
  // next click. Off: a click on nothing changes nothing in the command.
  bool emptyClickClears = false;
  // The command reads Alt with the pointer itself (Flex: a node free in
  // space): Alt and Alt+Shift pick no whole body or component in it
  // (mitcad#8142, CommandSession::wholePickOffered).
  bool readsAlt = false;
  // Pairs of selection inputs (first, second) that a Ctrl + click (Cmd +
  // click on macOS) chains (mitcad#5069: Measure's Selection 1 and 2): while
  // both are shown and the second holds a pick, a Ctrl + click on an item
  // the second takes (not the item it holds, unless its picks stand for
  // clicked points, InputDef::clickPoints) moves the second's picks into
  // the first and puts the clicked item in the second, which takes the
  // picks then. It comes before InputDef::ctrlAddsKinds; with the second
  // empty or hidden, Ctrl + click is what it was. A window selection and
  // Ctrl + Shift are not chained.
  std::vector<std::pair<QString, QString>> ctrlClickChains;

  int inputIndex(const QString& inputId) const;
  // The first selection input, which the context menu matches.
  const InputDef* primarySelection() const;
  // The inputs' state as the command starts, before any pick: every
  // input's default, a list's first rows.
  CommandState initialState() const;
  // Whether the selection alone completes the command (mitcad#494): spread
  // over its inputs (`takesSpread`), or the first selection input takes all
  // of it and as many as it needs, every
  // other selection input shown at the start can stay empty, and, unless
  // `completes` decides, it is no creation command (`creation`: its home is
  // a CREATE group of the layout, mitcad#1951) given a face or a plane, or
  // anything its first input takes only as where the part goes
  // (InputDef::places), which would only be where it goes.
  bool completedBy(const Selection& selection, bool creation = false) const;
};

// An option of an icon choice (InputDef::iconChoice) in the drop-down list
// that stands in for its icon buttons (ChoiceDropDowns.hpp, mitcad#7660):
// the name the list shows (InputDef::choiceListNames, else its label) and
// its label, both English source texts of the context Choice, and why it
// cannot be chosen now (InputDef::choiceRefused; empty: it can).
struct ChoiceListEntry {
  QString value;
  QString name;
  QString label;
  QString refused;
};
// The list's entries in a state, in the icon buttons' order: those the state
// offers (choicesFor, choiceOffered), the chosen one kept where only
// choiceOffered leaves it out.
QVector<ChoiceListEntry> choiceListEntries(const InputDef& input, const CommandState& state);
// The entry the list shows: the chosen one; the first where the options
// follow other inputs (choicesFor) and leave the chosen one out, as the icon
// row presses its first; -1, nothing shown, for a choice with none chosen
// (Edit Frame's Corners while they differ).
int choiceListIndex(const InputDef& input, const QVector<ChoiceListEntry>& entries, const CommandState& state);

} // namespace mitcad
