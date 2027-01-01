// SPDX-License-Identifier: MIT
#pragma once

// Sketch mode (U2): the sketch being edited, its drawing tools, snapping,
// the constraints and dimensions drawn over the view, dragging with the
// solver, and the values typed in the view. The model does the geometry
// (`sketch.*` commands); this class turns mouse and keyboard input into
// those commands, one undo step per user action.

#include <array>
#include <functional>
#include <limits>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QHash>
#include <QJsonObject>
#include <QJsonValue>
#include <QLineF>
#include <QMouseEvent>
#include <QObject>
#include <QPointF>
#include <QPointer>
#include <QPolygonF>
#include <QRectF>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QVector>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../commands/CurvatureComb.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/ValueStep.hpp"
#include "AutoConstraint.hpp"
#include "CurveContact.hpp"
#include "HoverReveal.hpp"
#include "SketchConflict.hpp"
#include "SketchLengthText.hpp"
#include "SketchModel.hpp"
#include "SketchSnap.hpp"
#include "SketchView.hpp"
#include "SnapChoices.hpp"
#include "SymbolFilter.hpp"
#include "TextCommands.hpp"
#include "ToolTurn.hpp"
#include "WaitingPresses.hpp"

class QAction;
class QLabel;
class QLineEdit;
class QToolButton;
class QWidget;

namespace mitcad {

class OcctViewer;
class CommandRegistry;
class PickList;

// What sketch mode needs from the main window besides a command host.
class SketchHost : public CommandHost {
public:
  virtual const Selection& selection() const = 0;
  virtual void setSelection(const Selection& items) = 0;
  // A click on items, with the selection rules (Ctrl and Shift add or
  // remove).
  virtual void pick(const Selection& items, Qt::KeyboardModifiers modifiers) = 0;
  virtual void showError(const QString& message) = 0;
  // A notice (notice(), and the prompt that follows it at its level): what
  // an action did, which the message band shows at a Hint level too while
  // Preferences › Display › Show hints in the message band is off
  // (mitcad#4535; MessageCenter::post's `notice`). Otherwise as showStatus.
  virtual void showNotice(const QString& message, NoticeLevel level) { showStatus(message, level); }
  // An error raised by a source that lasts only while it is open
  // (mitcad#1621, MessageEntry::source): `sketch/editor` (a value editor's
  // own check), `sketch/tool` (the running tool), `sketch` (sketch mode).
  // closeMessageSource takes it from the status line and the message band
  // when that source closes; the history keeps it.
  virtual void showSourceError(const QString& message, const QString& /*source*/) { showError(message); }
  virtual void closeMessageSource(const QString& /*source*/) {}
  // A message of a source with one button (mitcad#2090: a refusal for a
  // conflict with Replace): `action` its label, `tooltip` the button's,
  // `run` what it does. It goes with its source as showSourceError's error
  // does. Without a message band the message alone, as an error.
  virtual void showSourceAction(const QString& message, NoticeLevel level, const QString& source,
                                const QString& /*action*/, const QString& /*tooltip*/,
                                std::function<void()> /*run*/) {
    if (level == NoticeLevel::Error) {
      showSourceError(message, source);
    } else {
      showStatus(message, level);
    }
  }
  // Starts a command of the registry (an edit panel opened by a
  // double-click).
  virtual void trigger(const QString& id) = 0;
  // The running sketch tool's own panel (mitcad#6990: the Text tool's
  // settings): starts the registry's panel command `id` over the sketch with
  // the tool kept, paused, until the panel ends, and calls `finished` once
  // the window is back in the sketch. False when no panel opened (another is
  // open, or a host without one): the tool then goes on without it.
  virtual bool openToolPanel(const QString& /*id*/, std::function<void(bool committed)> /*finished*/) {
    return false;
  }
  // Sets a value or a text of that panel as if typed into it.
  virtual void setToolPanelInput(const QString& /*input*/, const QString& /*text*/) {}
  // Whether sketch mode's selection filter (mitcad#217) lets a click take
  // an item of the edited sketch that sketch mode itself picks: its
  // dimensions and constraints, and its curves and points a press would
  // drag. `expanded`: Shift is held.
  virtual bool sketchClickable(const SelectionItem& /*item*/, bool /*expanded*/) const { return true; }
  // Whether the input a command's panel picks for now takes the sketch's
  // x and y axes (InputDef::sketchAxes, mitcad#876: Mirror's line), and
  // the axes it holds (their axisPick() ids), which the overlay draws as
  // selected: the view does not show the axes.
  virtual bool sketchAxesPickable() const { return false; }
  virtual QStringList sketchAxisPicks() const { return {}; }
  // Whether the input a command's panel picks for now takes points with
  // the sketch's snaps (InputDef::sketchSnaps, mitcad#1563: Move/Copy's
  // Origin and Target Point), and the picks those inputs hold (point ids
  // and placePick ids), in the inputs' order.
  virtual bool sketchSnapsPickable() const { return false; }
  virtual QStringList sketchSnapPicks() const { return {}; }
  // Whether the input a command's panel picks for now takes the edited
  // sketch's dimensions (mitcad#3525: Rectangular Pattern's Size
  // Dimension), which the sketch picks by their values: the view does not.
  virtual bool sketchDimensionsPickable() const { return false; }
  // The running command's handle in the sketch (CommandDef::sketchHandle,
  // mitcad#1563), and a drag of it setting its value inputs (mm).
  virtual std::optional<SketchHandle> sketchHandle() const { return std::nullopt; }
  virtual void dragSketchHandle(const SketchHandle& /*handle*/, double /*x*/, double /*y*/) {}
  // The running command's own use of the pointer in the sketch
  // (CommandDef::sketchPointer, mitcad#2674: Trace Image): whether it takes
  // the pointer now, an event given to it (Finish: the host presses OK),
  // and the guides sketch mode draws for it.
  virtual bool sketchPointerTaken() const { return false; }
  virtual SketchPointerAnswer sketchPointerEvent(const SketchPointerEvent& /*event*/) {
    return SketchPointerAnswer::Ignored;
  }
  virtual std::vector<SketchGuide> sketchGuides() const { return {}; }
  // Handles the picks of the view that were handed over by a queued call
  // and not delivered yet, so that the selection and a command that starts
  // next are in the order of the clicks (mitcad#488).
  virtual void deliverPendingPicks() {}
  // Where the view shows the sketch's component (mitcad#505): the
  // placement of the occurrence sketch mode edits the sketch at. The
  // `sketch` query's frame is in the component's coordinates, the view's
  // in the design's; sketch mode applies this once to the frame.
  virtual gp_Trsf sketchPlacement(const QString& /*uid*/) const { return gp_Trsf(); }
  // The occurrence whose placement sketch mode edits; own-component body
  // preselection must come from this occurrence as well.
  virtual QString sketchOccurrence(const QString& /*uid*/) const { return QString(); }
  // While the design is edited in place (mitcad#2321): the occurrence that
  // shows the assembly around it, whose picks Project can link to the
  // assembly's file (Link to Assembly, mitcad#3496); empty otherwise.
  virtual QString inPlaceOccurrence() const { return QString(); }
  // A query that may take long read off the UI thread (mitcad#1656: the
  // Dimension tool's body geometry out of the plane in a large assembly):
  // `read` gets the answer (on the model's worker), then `done` runs on
  // this thread with whether it was read, or the query's error; neither
  // runs once `context` is gone. Not read (false, no error): the read gave
  // way to the user's next action and is asked for again later. False when
  // it cannot start now (the model computes). The default reads it at once.
  // Whether the model can be read now, a read in the background giving way
  // for it (the default: when the model computes nothing).
  virtual bool modelReadableNow() { return !modelBusy(); }
  using BackgroundRead = std::function<void(const QJsonValue& answer)>;
  using BackgroundDone = std::function<void(bool read, const QString& error)>;
  virtual bool queryInBackground(const QJsonObject& query, const BackgroundRead& read, QObject* context,
                                 const BackgroundDone& done) {
    Q_UNUSED(context);
    QString error;
    try {
      read(this->query(query));
    } catch (const std::exception& failure) {
      error = QString::fromUtf8(failure.what());
    }
    done(error.isEmpty(), error);
    return true;
  }
  // A query the caller waits for and that may take long (mitcad#7744: the
  // body edges in the sketch plane): off the UI thread as the job `label`,
  // the window drawing and answering the system meanwhile, with a progress
  // dialog that says `stage` after a moment and whose Cancel stops it.
  // `read` gets the answer on the model's worker. False when the user
  // cancelled it; throws as query() does, and ModelBusy when the model
  // computes. The default reads in place.
  virtual bool queryKeepingWindow(const QString& label, const QString& stage, const QJsonObject& query,
                                  const BackgroundRead& read) {
    Q_UNUSED(label);
    Q_UNUSED(stage);
    read(this->query(query));
    return true;
  }
  // A click on a dimension of the edited sketch while a value field of a
  // command's panel has the keyboard (mitcad#5999): whether such a field
  // takes a parameter name now (the rule of the labels over other
  // sketches, mitcad#250; not while the active input takes the sketch's
  // dimensions itself, sketchDimensionsPickable), and the insertion of
  // `parameter`, the parameter of the dimension `dimension`, at the
  // field's cursor (true when it went in).
  virtual bool sketchDimensionsInsertable() const { return false; }
  virtual bool insertSketchDimension(const QString& /*dimension*/, const QString& /*parameter*/) { return false; }
  // Whether the edited sketch's item `id` is one that the applied preview
  // of the running command made (CommandSession::previewMade, mitcad#6690):
  // drawn as not yet made, and nothing the command's points snap to.
  virtual bool sketchItemPreviewed(const QString& /*id*/) const { return false; }
  // A click for the panel's value field on a dimension that preview made
  // (mitcad#6714): nothing is inserted, as the next preview takes the
  // dimension and its parameter back, and the status line says why.
  virtual void refusePreviewedDimension(const QString& /*dimension*/) {}
};

namespace sketch {

class SketchOverlay;
class SketchTool;
struct FieldRoom;
struct AlignmentCues;
struct ToolMenuEntry;

// A value typed in the view while drawing (heads-up input).
struct FieldSpec {
  // Ratio: a number without a unit that is no count (a conic's Rho,
  // mitcad#2236).
  enum class Kind { Length, Angle, Count, Text, Ratio };
  FieldSpec() = default;
  // A constructor, not an aggregate: the tools' brace lists leave the step
  // minimum out without a missing-initializer warning.
  FieldSpec(QString fieldId, QString fieldLabel, Kind fieldKind = Kind::Length,
            double minimum = -std::numeric_limits<double>::infinity(), bool aboveMinimum = false)
      : id(std::move(fieldId)), label(std::move(fieldLabel)), kind(fieldKind), stepMinimum(minimum),
        stepAboveMinimum(aboveMinimum), placesPoint(fieldKind == Kind::Length || fieldKind == Kind::Angle) {}
  // The same for a length or an angle that places nothing (Insert Block's
  // Rotate).
  FieldSpec placingNothing() const {
    FieldSpec spec = *this;
    spec.placesPoint = false;
    return spec;
  }
  QString id;
  QString label;
  Kind kind = Kind::Length;
  // The smallest value Up, Down and the wheel step it to (mitcad#1254,
  // framework/ValueStep.hpp), in mm (a length): above it with
  // stepAboveMinimum (a circle's diameter above 0).
  double stepMinimum = -std::numeric_limits<double>::infinity();
  bool stepAboveMinimum = false;
  // What is typed says where the next point goes (X, a line's Length): From's
  // place replaces it (W-996). The others stay in view and count while From
  // asks for its offset.
  bool placesPoint = true;
};

// A press that moves further than this many pixels starts a drag; a
// shorter one is a click (the sketch's drags, Trim's sweep, mitcad#2524).
inline constexpr double kClickPixels = 4.0;

// Entities that a picking tool or a drag accepts.
enum EntityFilter : unsigned {
  PickPoints = 1u << 0,
  PickCurves = 1u << 1,
  PickAll = PickPoints | PickCurves,
  // Also the body edges and vertices in the sketch plane (mitcad#256), by
  // their BodyGeometry ids; the sketch's own entities win ties.
  PickBody = 1u << 2,
  // Also the sketch's origin and its x and y axes (mitcad#500): the origin
  // point or an axis line where the sketch has it, else its pick id
  // (originPick(), axisPick()); everything else wins ties.
  PickAxes = 1u << 3,
  // Also the midpoints of lines and arcs (mitcad#3356), by their midpoint
  // ids (SketchModel::midpointId), as close as the snaps take a midpoint;
  // a point at the same place wins.
  PickMidpoints = 1u << 4,
  // Not a point an offset computes where a point of the sketch is held on it
  // (mitcad#6424, OffsetPoints.hpp): the sketch's own point there instead.
  PickOwnPoints = 1u << 5,
  // Not the points a derived offset computes: what lies at their place
  // instead (mitcad#6428).
  PickNoOffsetPoints = 1u << 6,
};

class SketchController;

// One user action: several model commands that undo as one step, with
// the constraints that keep new points where they snapped.
class SketchOp {
public:
  explicit SketchOp(SketchController& controller);
  ~SketchOp();
  SketchOp(const SketchOp&) = delete;
  SketchOp& operator=(const SketchOp&) = delete;

  // A `sketch.*` command of the edited sketch.
  QJsonObject command(const QString& name) const;
  // Runs a command; false, keeping the model's reason, when it is refused.
  bool run(const QJsonObject& command, QJsonObject* result = nullptr);
  // A command that may be refused, such as a constraint a snap or an
  // inference adds: the action goes on without it, and the reason is shown
  // as a warning when the action ends (mitcad#287, mitcad#6322).
  bool attempt(const QJsonObject& command);
  // Whether attempt() was refused in this action (mitcad#6365).
  bool leftOut() const { return m_leftOut; }
  // An existing point where the cursor snapped to one (made at the origin
  // when it snapped there), else the position: at a body vertex too, where
  // constrain then holds the new point on the projected vertex. While
  // Add constraints while drawing is off (mitcad#4341), a snap to the
  // origin, or to the sketch's fixed origin point, is the position (0, 0):
  // the new curve gets a free point there.
  QJsonValue pointInput(const Snap& snap);
  // Whether the action adds the constraints of snaps and inferences:
  // Preferences › Sketch › Add constraints while drawing (mitcad#4341,
  // DrawingConstraints.hpp), read when the action began. While it is off,
  // constrain(), addAuto() and addTangents() add nothing (each logged
  // "… skipped: add constraints while drawing is off"), and the tools
  // leave out their other holds through snapped points.
  bool addsDrawingConstraints() const { return m_drawingConstraints; }
  // Logs a snap's or an inference's constraint left out because the
  // preference is off, for UI tests ("Snap constraint skipped: p4 at the
  // origin: add constraints while drawing is off").
  static void logDrawingConstraintSkipped(const QString& point, const QString& what);
  // The constraints that keep `point` where it snapped (on a body vertex,
  // at a body edge's middle or along a body edge: on the projected vertex
  // or edge, projected first, mitcad#258, mitcad#1967; logged "Held p9
  // coincident with p8, the projected corner V{…}"). A point level or
  // plumb with an acquired point (mitcad#4282, Snap::level and plumb) also
  // gets Horizontal or Vertical with it, only when safe (addAuto), which
  // commit() highlights.
  // `point` is taken by value (mitcad#3053, GitHub #1060): projecting the
  // body item reloads the sketch, which frees the model's strings that a
  // caller may pass, such as a curve's centre (QString shares its data, so
  // the copy is cheap).
  void constrain(QString point, const Snap& snap);
  void addConstraint(const QJsonObject& constraint);
  // A constraint the drawn geometry already satisfies (mitcad#1024), added
  // only when safe (`sketch.add_constraint` with `auto`: the others do not
  // imply it, the sketch solves and nothing moves); otherwise skipped
  // without a hint. Logged either way ("Constraint added automatically:
  // coincident p7 on c2 (quadrant)", "Auto constraint skipped: tangent c3
  // c5: redundant"); `why` names the source in parentheses. The same
  // constraint is tried once per action. `made`, when given, gets the
  // added constraint's id.
  bool addAuto(const QJsonObject& constraint, const QString& why = QString(), QString* made = nullptr);
  // The tangents the new line or arc `curve` already satisfies at its ends
  // on circles and arcs (tangentCandidates), each added by addAuto.
  void addTangents(const QString& curve);
  // A dimension with a typed value; refused ones are left out.
  void addDimension(const QJsonObject& dimension, const QString& value);
  // A body edge or vertex in the sketch plane projected into the sketch,
  // linked, for the dimension, constraint or point the action makes from
  // it; or the entities of an existing projection of the same source that
  // still match it, and within one action the projection made before
  // (mitcad#256, mitcad#258). Empty when the model refused the projection
  // (error()).
  ProjectedItem projectBody(const BodyItem& item);
  // The sketch entity a pick of a body item stands for, projected now
  // (projectBody): a vertex's point, an edge's curve, and with `part` (start,
  // end or center, BodyGeometry::item) the projected curve's end where the
  // edge's is or its centre. Empty when the projection was refused or gave
  // nothing to take.
  QString bodyInput(const BodyItem& item, const QString& part = QString());
  // The picks with those of body edges and vertices (BodyGeometry ids of
  // the controller's bodyGeometryShown()) replaced by their projected
  // entities (bodyInput), as a dimension's and a constraint's picks
  // (mitcad#256, mitcad#1782); false when one could not be projected.
  bool bodyInputs(QStringList& picks);
  // The entity of a pick of the sketch's origin or an axis (mitcad#500),
  // made now when the sketch lacks it (`sketch.axis`); any other id as it
  // is. Empty when the model refused (error()).
  QString axisInput(const QString& pick);
  // The picks with those of the axes and origin made (axisInput); false
  // when one was refused.
  bool axisInputs(QStringList& picks);
  // The sketch after the commands so far.
  const SketchModel& model();
  // The model's reason for the last refusal, in words: a refusal for
  // conflicting constraints without its ids line (mitcad#1566), whose
  // blocking items the view paints until the next action.
  const QString& error() const { return m_error; }
  // Whether the last refusal was for conflicting constraints.
  bool conflicted() const { return m_conflicted; }
  // The last refusal as read (mitcad#2090): its message, its blocking
  // items and their words.
  const ConflictText& conflict() const { return m_conflict; }
  // Names the undo step in place of its first command's label ("Cut in
  // Sketch1", mitcad#788): commit() then relabels even a single step.
  void setLabel(const QString& label) {
    m_label = label;
    m_relabel = true;
  }
  // Goes on with the action of the last undo step, whose name it keeps
  // (mitcad#6990: what OK in a tool's panel added); commit() then makes the
  // two one step.
  void continueLast();
  // Ends the action as one undo step and shows the result; or takes it
  // all back.
  bool commit();
  void rollback();
  // A place in the action to take back to (mitcad#5277): its undo depth
  // now. rollbackTo() takes back the commands run after it and keeps those
  // before, as when a step of two commands is refused at the second.
  int mark();
  void rollbackTo(int mark);

private:
  // Keeps a notice for the action's end, where commit() shows them all as
  // one message at the worst of their levels (mitcad#6322): Warning for
  // what was left out, Information for what the action did besides.
  void tell(const QString& notice, NoticeLevel level);
  // Logs the constraints a new one replaced (mitcad#287) and keeps them
  // for the notice at the end.
  void noteImplied(const QJsonObject& command, const QJsonObject& answer);
  // Logs a scale of the sketch to its first dimension (mitcad#860) and
  // keeps it for the notice at the end.
  void noteScaled(const QJsonObject& answer);
  // Where the geometry a dimension command measures is in the sketch
  // (mitcad#1948): the mean of the anchors (SketchModel::anchorAt) of its
  // entities other than the sketch's axes and origin, which a scale does
  // not move; none when `model` has no such entity.
  static std::optional<V2> dimensionAnchor(const SketchModel& model, const QJsonObject& command);
  // After a dimension scaled the sketch by `factor` about its origin
  // (mitcad#1948): moves the view with the dimensioned geometry from
  // `anchor` (dimensionAnchor before the command), so that it keeps its
  // place on the screen; the zoom stays.
  void followScale(const V2& anchor, double factor);

  SketchController& m_c;
  int m_depth = 0;
  // A job computed the model when the action began (mitcad#2500, GitHub
  // mitcad/Mitcad#706): its undo depth could not be read, so every command
  // is refused with the busy reason and commit() and rollback() leave the
  // model alone. ModelBusy never leaves a SketchOp: on macOS a throw out of
  // a menu's or a key's handler ends the application (mitcad#1382).
  bool m_busy = false;
  QString m_label;
  bool m_relabel = false; // setLabel() named the step
  QString m_error;
  bool m_leftOut = false; // an attempt() was refused
  // The steps after `depth` taken back, kept for no Redo (mitcad#6469).
  void takeBackTo(int depth);
  bool m_conflicted = false;
  ConflictText m_conflict;
  // What the action is to tell when it ends: refused attempts, constraints
  // a new one replaced (mitcad#287), projections made without a link
  // (mitcad#6140); and the worst of their levels (tell()).
  QStringList m_notices;
  NoticeLevel m_noticeLevel = NoticeLevel::Information;
  bool m_finished = false;
  bool m_stale = false;
  QHash<QString, ProjectedItem> m_projected; // by source, body and occurrence
  QSet<QString> m_autoTried; // addAuto's constraints so far (constraintText)
  // The alignments constrain() added (mitcad#4282), highlighted by commit().
  QStringList m_aligned;
  // Preferences › Sketch › Add constraints while drawing (mitcad#4341) as
  // it was when the action began.
  bool m_drawingConstraints = true;
  // Project body references as construction (mitcad#5897) as it was when
  // the action began: projectBody's new curves are construction geometry.
  bool m_bodyConstruction = false;
  // How far followScale moved the view in this action (design mm), moved
  // back by rollback() with the scale it followed.
  gp_Vec m_viewShift{0.0, 0.0, 0.0};
};

class SketchController : public QObject {
  Q_OBJECT

public:
  SketchController(SketchHost& host, SketchView& viewer, CommandRegistry& registry, QObject* parent = nullptr);
  ~SketchController() override;

  // --- Sketch mode
  // `loaded`: the sketch as its query answers it now, loaded already (off
  // the window's thread, mitcad#6364): taken by the entry's reload in place
  // of a load of its own.
  void enter(const QString& uid, std::optional<LoadedSketch> loaded = std::nullopt);
  void leave();
  // The window closes (mitcad#6331): the view's events and signals no longer
  // reach the controller. The view is the window's first child and goes
  // before the controller; the Enter, Leave and move it sent to the filter
  // on its way out set a hover on the overlay, already freed with it.
  void detachFromView();
  bool isActive() const { return !m_uid.isEmpty(); }
  // A drawing sketch (mitcad#5845, drawings/DrawingSketchEditor.hpp): the
  // sketch of a drawing's view, edited on the sheet. `address` is the
  // model's `{"drawing", "view", "sketch"}`; `uid` names it as the owner of
  // its selection items. Its query is `drawing_sketch` with `"form":
  // "sketch"`, and every `sketch.*` command the editor runs names it by
  // `drawing_sketch` in place of `sketch` (runModel). It lies on no body:
  // nothing of the bodies is offered to pick or snap to.
  void enterDrawing(const QJsonObject& address, const QString& uid);
  bool isDrawingSketch() const { return !m_drawingSketch.isEmpty(); }
  // The open drawing sketch's address, a command's `drawing_sketch`
  // (mitcad#6318); empty for a sketch of the design.
  const QJsonObject& drawingSketch() const { return m_drawingSketch; }
  // A `sketch.*` command of the open sketch: its uid in `sketch`, a drawing
  // sketch's address in `drawing_sketch` (mitcad#6318).
  QJsonObject sketchCommand(const char* command) const;
  // The query that reads the open sketch: `sketch` with its uid, or a
  // drawing sketch's `drawing_sketch` in the sketch query's form.
  QJsonObject sketchQuery() const;
  // Where the registry's sketch commands go (mitcad#5845): the controller
  // routed to while it edits a sketch (the sheet's, while a drawing sketch
  // is open), else this one. The commands are registered once, with the
  // window's controller (registerSketchCommands).
  void routeCommandsTo(SketchController* other) { m_routeTo = other; }
  SketchController& commandTarget();
  // Whether the places logged last ("Sketch view …", "Dimension … text at")
  // are behind the view (mitcad#3510): the view navigates, a wheel's zoom
  // glide included (they are logged once it ends), or a frame changed what
  // they are worked out from and they are not logged yet. UI tests that
  // click at sketch points wait for them.
  bool viewPlacesPending() const;
  const QString& uid() const { return m_uid; }
  const SketchModel& model() const { return m_model; }
  // Where the view shows the sketch's component, as the model's frame was
  // last placed with it.
  const gp_Trsf& designPlacement() const { return m_placement; }
  // Reads the sketch again after the model changed.
  void reload();
  // While a command's panel runs in the sketch, its picks are the view's:
  // no tools, drags or picking of constraints and dimensions; only the
  // sketch's axes for an input that takes them (mitcad#876).
  void setPaused(bool paused);
  // Turns the view to look at the sketch plane.
  void lookAt();
  // The palette's Flip Sketch (mitcad#6971): turns the open sketch over on
  // its plane, one undo step, as Redefine Sketch Plane's Flip with nothing
  // else changed, and looks at it from its new side. The running tool ends,
  // as that command ends it. Not for a sketch on a curved face, whose side
  // the face gives, nor for a drawing sketch.
  void flipSketch();
  // Logs where the sketch origin and axes are in the window, when that
  // changed ("Sketch view x,y x,y x,y" for (0, 0), (100, 0) and (0, 100)).
  void logView();
  // Logs where each inactive constraint's symbols are in the window, a line
  // for each ("Constraint k1 glyph at x,y (horizontal by c2)"), when the
  // view or the sketch moved them (mitcad#721, mitcad#723, mitcad#1578,
  // mitcad#1594).
  void logGlyphs();

  // The selection the last constraint kept (mitcad#3232, sketch/EditTools.cpp)
  // and that constraint's type. The same constraint chosen again while the
  // selection is still exactly that starts its tool with no picks, as it did
  // when a constraint cleared the selection; another constraint or
  // Construction takes the kept selection. Any other selection forgets it
  // (refreshView), so the same items selected again are taken as a selection
  // made before the command (mitcad#6369).
  void keepConstraintSelection(const QString& type, const Selection& items) {
    m_keptConstraintType = type;
    m_keptConstraintSelection = items;
  }
  bool isKeptConstraintSelection(const QString& type, const Selection& items) const {
    return !items.isEmpty() && type == m_keptConstraintType && items == m_keptConstraintSelection;
  }

  // --- Tools
  void startTool(std::unique_ptr<SketchTool> tool);
  // Ends the running tool. Also without one (another tool or a command
  // starts, the sketch finishes), a refused action's painted blocking items
  // ("action", setConflict) go (mitcad#1761): the overlay shows the
  // committed sketch again.
  void stopTool();
  // The icon of the tool command named `toolName` (as its tool names
  // itself), which the tool's cursor shows (mitcad#3).
  void setToolIcon(const QString& toolName, const QString& icon) { m_toolIcons.insert(toolName, icon); }
  // Every tool's icon, for another controller of the same commands (the
  // sheet's, mitcad#5845).
  const QHash<QString, QString>& toolIcons() const { return m_toolIcons; }
  void setToolIcons(const QHash<QString, QString>& icons) { m_toolIcons = icons; }
  SketchTool* tool() const { return m_tool.get(); }
  // A tutorial's guide step's say over a drawing tool's input (mitcad#2440,
  // TutorialGuide::drawingInput): before a tool that snaps takes a click
  // (`snap`: where it snapped) or Enter (`snap` null), the check may hold
  // it back (false); the tool then keeps its state, and the click's release
  // and double-click are held back with it. Unset: all input goes through.
  using GuideCheck = std::function<bool(const Snap* snap)>;
  void setGuideCheck(GuideCheck check) { m_guideCheck = std::move(check); }
  // Whether the running tool shows the value box `id` now (mitcad#2440).
  bool hasField(const QString& id) const { return fieldIndex(id) >= 0; }
  // Opens the running tool's own panel, the registry's command `command`
  // (mitcad#6990: the Text tool's settings), once the tool's handler has
  // returned and the model is idle. The tool stays, paused, and hears of the
  // panel (SketchTool::panelOpened, panelEdited, panelEnded). Nothing when
  // the tool has gone on meanwhile (no new text waits).
  void openToolPanel(const QString& command);
  // An input of that panel changed: told by its command.
  void toolPanelEdited(const QString& input, const QString& text, double value);
  // The text the Text tool placed and has not added yet (mitcad#6990), which
  // its panel's command reads and whose preview's answer it leaves here;
  // null without one.
  const NewText* newText() const { return m_newText ? &*m_newText : nullptr; }
  void setNewText(NewText text) { m_newText = std::move(text); }
  void setNewTextAnswer(const QJsonObject& answer) {
    if (m_newText) {
      m_newText->answer = answer;
    }
  }
  std::optional<NewText> takeNewText() { return std::exchange(m_newText, std::nullopt); }
  // Enter and Esc; false when sketch mode had nothing to do with them.
  bool confirm();
  bool cancel();
  // Takes back what the tool has half done (before an undo); the tool
  // stays.
  void resetTool();
  // Commands on the selection. Delete asked for while a job computes the
  // model waits for the job and deletes what is selected then only when
  // that is still what was selected (mitcad#2500, waitForModel).
  void deleteSelection();
  void toggleConstruction();
  // What X converts (mitcad#2040): the selected curves of this sketch,
  // axes left out, while no tool runs, and their construction state.
  // NoCurves when there are none: X and the palette's Construction (X) box
  // then set the mode for new geometry instead.
  enum class SelectedConstruction { NoCurves, None, All, Mixed };
  SelectedConstruction selectedConstruction() const;
  void toggleCenterline();
  // Convert to Unlinked Sketch Geometry (mitcad#257, #2689): the selected
  // projected curves and points into ordinary free sketch geometry that no
  // longer follows its source; whether the selection
  // holds any (the command is enabled only then).
  void convertProjected();
  bool selectionHasProjected() const;
  void updateConvertAction();
  // Profile Boundary (mitcad#2551): the selected curves of the face's
  // outline the sketch got when it was made bound profiles as drawn curves
  // do, or no longer when all of them did; whether the selection holds
  // any (the command is enabled only then).
  void toggleProfileBoundary();
  bool selectionHasAutomatic() const;
  // Freeze Projection (mitcad#3496): the linked projections and assembly
  // projections of the selected curves and points no longer follow their
  // sources; their geometry stays where it is, fixed, as one undo step.
  // Whether the selection holds geometry that follows a source, and
  // geometry of an assembly projection (Update Assembly Projections).
  void freezeProjection();
  bool selectionHasLinked() const;
  bool selectionHasAssemblyLinked() const;
  // Projection Link (mitcad#3836, GitHub mitcad/Mitcad#1337): the selected
  // Project results follow their sources again or keep their place, their
  // sources remembered, as one undo step; the model refuses geometry
  // without a recorded source or whose source is gone, in words. Whether
  // the selection holds projected geometry it is offered for (not
  // geometry linked to an assembly's file), and whether that follows its
  // source now (the context menu's check).
  void toggleProjectionLink();
  bool selectionHasProjectionLink() const;
  bool selectionProjectionLinked() const;
  // Projection Position (mitcad#3705): the indices in the `sketch` query's
  // `projections` of the selected geometry's projections that can be seen
  // in a saved Position (linked projections of another component's body
  // edges, faces and vertices), each once, in order; whether there is any.
  QVector<int> selectedPositionProjections() const;
  // The same for given items (a panel's input), and the index of one
  // item's projection (-1 when it has none that can be seen in a Position).
  QVector<int> positionProjections(const Selection& items) const;
  int positionProjectionOf(const SelectionItem& item) const;
  bool selectionHasPositionProjection() const { return !selectedPositionProjections().isEmpty(); }
  void toggleFixed();
  void editDimension(const QString& id);
  // Make Driven / Make Driving (mitcad#2055): dimension `id` made driven,
  // only measuring, or driving at its measured value (`sketch.set_driven`),
  // one undo step; a refusal is shown in words. Asked for while a job
  // computes the model (a menu open as it began), it waits for the job
  // and checks the sketch and the dimension again (mitcad#2500,
  // waitForModel).
  void setDimensionDriven(const QString& id, bool driven);
  // Make Diameter / Make Radius (mitcad#3213, GitHub mitcad/Mitcad#792):
  // radius or diameter dimension `id` switched in place
  // (`sketch.set_diameter`), driving or driven as it is, one undo step; what
  // uses its parameter keeps its value. Edit Dimension's R/Ø switch does the
  // same when its value is taken.
  void setDimensionDiameter(const QString& id, bool diameter);
  // Tolerance… of a placed dimension (mitcad#8219): the annotations'
  // tolerance dialog in the design's length unit, one undo step.
  void editDimensionTolerance(const QString& id);
  // "Dimension k5 made diameter: …", for UI tests.
  void logSizeSwitch(const QString& id, bool diameter) const;
  // The parameter of dimension `id` when it is the sketch's own (a driving
  // dimension's, owned by the sketch, used by no other of its dimensions):
  // what Move to User Parameters moves (mitcad#1535); empty otherwise.
  QString ownParameter(const QString& id) const;
  // Move BuckleDiameter to User Parameters (mitcad#1535): the dimension's
  // own parameter becomes a user parameter, which the dimension uses at the
  // same value (`sketch.set_dimension` with its bare name), one undo step.
  void keepAsUserParameter(const QString& id);
  // The parameter of driving dimension `id` when the sketch owns it and it
  // has a name given to it (not an automatic `d<n>`): its value editor shows
  // `width = 20 mm` as text, whose `width = ` can be deleted, and Remove
  // Name offers to give it its automatic name back (mitcad#1577); empty
  // otherwise.
  QString namedParameter(const QString& id) const;
  // Remove Name (mitcad#1577): dimension `id`'s parameter gets its automatic
  // name back (`remove_parameter_name`), one undo step; the uses follow.
  void removeDimensionName(const QString& id);
  // Activates or deactivates constraints and dimensions (`sketch.set_active`,
  // mitcad#721). An activation the sketch does not solve with is refused
  // with the model's reason; nothing changes then.
  void setItemsActive(const QStringList& ids, bool on);
  // Free Pattern (mitcad#2007): pattern `id` goes (`sketch.remove` of it),
  // its originals and copies stay where they are as plain sketch geometry,
  // one undo step. Logged "Freed pattern k5".
  void freePattern(const QString& id);
  // Acknowledge Warning and Show Warning Again from the Sketch Palette
  // (mitcad#3956): the sketch's own warnings acknowledged together
  // (`acknowledge_warnings` with its uid), or shown again, one undo step
  // that Finish Sketch merges into the edit and Cancel Sketch takes back.
  // Refused with the model's reason (an error, no warning, a read-only
  // window). Logged "Acknowledged warning of Sketch3 from the Sketch
  // Palette", "Showing warning again of Sketch3 from the Sketch Palette" or
  // "Acknowledge refused: <why>".
  void acknowledgeWarnings(bool acknowledged);
  // Explode Text (mitcad#2163): the selected text or QR code, or the one a
  // selected region's contours bound, becomes plain lines and splines in
  // its place (`sketch.explode_text`), one undo step; what the model could
  // not carry over to later features is shown in words. Logged "Exploded
  // text t2 in Sketch1: 46 curves".
  void explodeText();
  // The text the single selection of this sketch stands for: a picked text
  // or QR code, or the one a picked region's contours bound; null
  // otherwise.
  const TextData* selectedText() const;
  // The selected constraints and dimensions of this sketch that are
  // inactive (`active` false) or active.
  QStringList selectedItems(bool active) const;
  // Copy, Cut and Paste of sketch geometry (mitcad#788, SketchClipboard.cpp):
  // the selected points, curves and texts with the constraints and
  // dimensions that reference only them or the origin and axes go to the
  // clipboard as a sketch fragment (the model's `sketch_fragment`); Cut then
  // deletes them. Paste is a tool that puts the fragment's base point where
  // a click or typed X and Y say (`sketch.paste`); Esc cancels it.
  void copySelection();
  void cutSelection();
  void paste();
  // Whether the clipboard holds a sketch fragment.
  bool canPaste() const;
  // Sketch blocks (mitcad#2110, SketchBlocks.cpp): Create Block on the
  // selected points and curves (the base point clicked or typed); Insert
  // Block (the design's blocks listed with a preview, one placed and
  // turned); Explode Block and Edit Block (in place) on the selected
  // instance; Finish Block takes the edit, `cancel` leaves the block as it
  // was. A block edited in a sketch of its own ends with that sketch.
  void createBlock();
  void insertBlock();
  // Symbols of the Symbol Library (mitcad#6225, SketchSymbols.cpp): the
  // symbol `key` (`mitcad:el-lamp`, shown as `shown`) on the pointer, one
  // placed with every click until Esc; the selection's items Export as
  // Symbol takes; its base point clicked with the tools' snaps (`ended`:
  // the tool is gone, by Esc or another tool); the library symbol the
  // selected block instance was placed from (the `symbol_origin` query's;
  // empty for none) and Update from Library. Logs
  // "Placed symbol mitcad:el-lamp in Sketch1 as instance k3 at (10, 0),
  // turned 90°", "Add Symbol turned to 90°", "Update from Library in
  // Sketch1: updated".
  void addSymbol(const QString& key, const QString& shown);
  QStringList symbolItems() const;
  // `accepted`: Enter in the view, the card's OK.
  void pickSymbolBase(QPointF base, std::function<void(QPointF)> picked, std::function<void()> accepted,
                      std::function<void()> ended);
  void endSymbolBase();
  QJsonObject selectedSymbol() const;
  void updateSymbol();
  void explodeBlock();
  void editBlock();
  void finishBlock(bool cancel);
  // The selected instance of a block, the one open for an edit here.
  const BlockInstanceData* selectedInstance() const;
  const BlockInstanceData* openInstance() const;
  // Whether the block open here is in a sketch made for its edit, and
  // whether its Finish asked to leave the block as it was (read once by
  // MainWindow::finishSketch).
  bool openBlockIsTemporary() const;
  // "Editing block Slot: …" while a block is edited in place here, for the
  // view's banner, which no tool's prompt replaces (mitcad#6569); empty
  // otherwise, also in a sketch made for a block's edit.
  QString blockInPlaceText() const;
  static QString editingBlockText(const QString& block);
  bool takeBlockCancel() {
    const bool cancel = m_cancelBlock;
    m_cancelBlock = false;
    return cancel;
  }
  // Every point and curve of the closed instance `entity` is part of
  // (empty for none), and as selection items: an instance is picked and
  // hovered as one.
  QStringList instanceMembers(const QString& entity) const;
  Selection instanceSelection(const SelectionItem& item) const;
  // Logs each instance of `block` here with its extent along its direction
  // ("Block instance k2 of Slot: 30.000 mm along its direction").
  void logBlockInstances(const QString& what, const QString& block) const;
  // Insert Point (mitcad#836, `sketch.insert_spline_point`): a point on the
  // spline `curve` where it is nearest to the view position `screen` (the
  // context menu's right click, a double-click on the curve). A fitted
  // spline gets a fit point between its neighbours, a spline by control
  // points a control point by knot insertion that keeps its shape. One
  // undo step; false, with the model's reason shown, when refused.
  bool insertSplinePoint(const QString& curve, const QPointF& screen);
  // The spline of this sketch, not projected, under a view position;
  // empty when there is none (Insert Point is offered only there).
  QString splineAt(const QPointF& screen) const;
  // Remove Point (mitcad#2326, `sketch.remove_spline_point`), the pair of
  // Insert Point: the point `point` leaves the spline `curve`, which stays
  // (fitted again through the rest, or one control point and one knot
  // fewer). One undo step. A refusal shows `Remove Point: <reason>` when
  // `showRefusal`, else it is only logged (Delete then deletes as before);
  // false when refused.
  bool removeSplinePoint(const QString& curve, const QString& point, bool showRefusal = true);
  // The spline of this sketch that lists `point` (the first such; not an
  // equation curve, whose points are its formulas'); empty when none does.
  // `only`: empty too when any other curve uses the point.
  QString splineOfPoint(const QString& point, bool only = false) const;

  // --- The Object snap menu at a point prompt (mitcad#8194,
  // SketchSnapChoices.cpp, MainWindowSketchSnapMenu.cpp)
  // What the menu shows at the prompt now: a drawing tool's, or a command
  // input's that picks points with the sketch's snaps. None without one (a
  // tool that picks geometry, a value editor or a drag, a sketch of the
  // Drawing Workspace, which has its own menu).
  std::optional<SnapPrompt> snapPrompt() const;
  // The snap `kind` ("midpoint") checked or not, until this edit of the
  // sketch ends; nothing of the design or of Preferences changes.
  void setObjectSnap(const QString& kind, bool on);
  // Whether the snap runs for the next point: checked, and no None chosen.
  // The tools ask it for the directions they infer ("tangent").
  bool objectSnapRuns(const QString& kind) const;
  // The action for the next point: it ends once the tool took a point; Esc
  // drops it.
  void startSnapOnce(SnapOnce action);
  // The snap, the preview and the value fields as the choices give them for
  // the pointer's place now, after the menu closed.
  void resnap();
  // What the action picked so far, for the overlay's markers: its first
  // point, then what the pointer is on for the second.
  std::vector<Snap> snapOnceMarks() const;

  // --- Options of the sketch palette
  bool construction() const { return m_construction; }
  void setConstruction(bool on);
  bool gridSnap() const { return m_gridSnap; }
  void setGridSnap(bool on);
  // Snap to line extensions (mitcad#2035): a drawing tool acquires a line
  // the pointer rests on and snaps onto its extension. Off, nothing is
  // acquired (and what was is released).
  bool extensionSnap() const { return m_extensionSnap; }
  void setExtensionSnap(bool on);
  // The lines acquired by resting the pointer on them, oldest first (at
  // most two).
  const QStringList& acquiredLines() const { return m_acquired; }
  // Snap to point alignment (mitcad#4282, GitHub mitcad/Mitcad#1438): a
  // drawing tool acquires a point the pointer rests on and snaps level or
  // plumb with it; a point placed so gets Horizontal or Vertical with it.
  // On by default (mitcad#8066), kept per user (`sketch/pointAlignment`).
  // Off, nothing is acquired (and what was is released).
  bool pointAlignment() const { return m_pointAlignment; }
  void setPointAlignment(bool on);
  // The points acquired by resting the pointer on them, oldest first (at
  // most two; originPick() for an origin the sketch has no point for; the
  // midpoint id, SketchModel::midpointId, for the midpoint of a line or an
  // arc, mitcad#5755).
  const QStringList& alignPoints() const { return m_alignPoints; }
  // Where the cursor would have snapped onto an acquired point's guide
  // while Preferences › Sketch › Snap to alignment guides is off
  // (mitcad#5755): the overlay draws its dashed guides, and the tool gets
  // snapped() without them (no position, no marker, no constraint from
  // the guide). Kind None when no guide is near or the setting is on.
  const Snap& guideOnlySnap() const { return m_guideOnlySnap; }
  // Point Alignment's cues as the view shows them now (view pixels,
  // mitcad#7600): the acquired points' marks while a tool runs, and the
  // dashed guides, of a snap or only shown (guideOnlySnap), while the
  // pointer is in the view. The overlay draws them and placeFields keeps
  // the value fields off them (FieldClearance.hpp).
  AlignmentCues alignmentCues() const;
  // A sketch action ended with a change in the undo history
  // (SketchOp::commit): a point a click placed counts as accepted for the
  // release of the acquired points (mitcad#5755).
  void noteActionCommitted() { ++m_actionsCommitted; }
  // Constraints a click added level or plumb with an acquired point
  // (mitcad#4282), drawn highlighted for 500 ms (SketchOp::commit).
  void flashConstraints(const QStringList& ids);
  bool constraintFlashed(const QString& id) const { return m_flashed.contains(id); }
  bool flashing() const { return !m_flashed.isEmpty(); }
  const QStringList& flashedConstraints() const { return m_flashed; }
  // The grid's fixed spacing (mm), or 0: snap steps follow the zoom (U5).
  void setGridStep(double step) { m_gridStep = step; }
  // Show dimensions and Show constraints: not in the design; saved in the
  // settings (showSketchDimensions, showSketchConstraints,
  // SketchPreferences.hpp, on when nothing is saved, mitcad#5365), and a
  // change holds at once in every document window and at the next start.
  bool showDimensions() const { return m_showDimensions; }
  void setShowDimensions(bool on);
  bool showConstraints() const { return m_showConstraints; }
  void setShowConstraints(bool on);
  // Show points (mitcad#1705): off, the end, centre and lone points of the
  // edited sketch and of every finished sketch shown (mitcad#1764) are
  // drawn without markers; the point under the pointer and selected ones
  // still are, and snaps, drags and picks of points work as before; 3D
  // sketches' points too (mitcad#3625). Not in the design: it starts from
  // Preferences › Sketch › Show sketch points (off by default), and a
  // change here holds for the rest of the session, in every document
  // window (sessionShowPoints, SketchPreferences.hpp).
  bool showPoints() const { return m_showPoints; }
  void setShowPoints(bool on);
  // Show axes (mitcad#4352, GitHub mitcad/Mitcad#1503): off, the overlay
  // leaves out the sketch's x and y lines across the view and their labels
  // (SketchOverlay::paintAxes); the origin's ring and dot, the "Sketch
  // origin at" text and the design origin mark stay. The axes still snap
  // and are still picked; one under the pointer, snapped onto, selected or
  // held by a tool is drawn while it is. Not in the design: saved in the
  // settings (showSketchAxes, SketchPreferences.hpp, on when nothing is
  // saved, mitcad#4630), and a change holds at once in every document
  // window and at the next start.
  bool showAxes() const { return m_showAxes; }
  void setShowAxes(bool on);
  // Curvature comb (mitcad#2520; since mitcad#5804 no palette option, it
  // comes from Inspect › Curvature Comb): the combs of a shown Curvature
  // Comb analysis' curves of this sketch (MainWindow sets them from the
  // shown analysis, sketchCurvatureCombOf), drawn over the sketch with
  // their inflection points and the portions under the analysis' Radius
  // Limit, with its own Density and Scale, and read again as the curves
  // change, at each step of a drag (at the scale the drag started with).
  // Empty: none. Logged "Sketch kept curvature comb CurvatureComb2: c5"
  // ("Sketch kept curvature comb: none") when it changes.
  void setKeptCurvatureComb(const SketchCurvatureComb& kept);
  // The combs read again at their own scale and drawn at once.
  void refreshCurvatureComb();
  // The combs as last read, in sketch coordinates (z = 0); empty while
  // none is shown.
  const CurvatureCombDrawing& curvatureComb() const { return m_comb; }
  // A command's preview combs these curves, before a kept analysis' combs
  // (mitcad#4133: Convert to Curve's Show Curvature on the previewed
  // splines, with the Density and Scale last used); empty: the kept
  // analysis' combs again.
  void setPreviewCurvatureComb(const QStringList& curves);
  // Whether combs are drawn: a command's preview combs, or a kept
  // analysis' on this sketch.
  bool curvatureCombShown() const {
    return !m_previewComb.isEmpty() || (!m_keptComb.empty() && m_keptComb.sketch == m_uid);
  }
  // Filled regions are rebuilt after a geometry drag, while curves stay live.
  bool draggingGeometry() const { return m_dragging && m_dragDimension.isEmpty(); }
  // Where the dragged circle or arc touches another one (mitcad#8098), for
  // the overlay's Tangent symbol; none elsewhere.
  const std::optional<CurveContact>& dragContactShown() const { return m_dragContact; }
  // The button is down on this sketch's geometry: before such a drag starts
  // (or none does) too.
  bool holdingGeometry() const { return m_pressed || draggingGeometry(); }
  // The scene is refreshed for a step of such a drag, which changed this
  // sketch only (applyDrag, mitcad#6624): not a refresh after another
  // command that came while the button is held (an agent's).
  bool refreshingHeldDrag() const { return m_refreshingDrag && draggingGeometry(); }
  // A tip of a fit point spline's tangent handle (mitcad#2627): the
  // spline, its fit point, whether the tip is after the point (else before
  // it), where the tip and the point are, whether the point has a tangent
  // of its own, and whether a drag changes only the tangent's length (a
  // tangency holds its direction).
  struct HandleTip {
    QString curve;
    QString point;
    bool after = true;
    V2 tip;
    V2 at;
    bool own = false;
    bool lengthOnly = false;
  };
  // The radius of the round grip drawn at a tip.
  static constexpr double kHandleGripPixels = 3.5;
  // The handle tips of the selected fit point splines of this sketch,
  // shown and dragged when no tool runs; a smooth join's end has none.
  std::vector<HandleTip> splineHandleTips() const;
  // The tips of every Fit Point Spline of the sketch whose tangents can
  // be held (mitcad#3619), and the handle pick (`c4:p3:after`) whose tip
  // is under a screen position, within a point's pick distance; empty
  // for none. A tool that picks handles takes them (SketchTool::picksHandles).
  std::vector<HandleTip> toolHandleTips() const;
  QString handleAt(const QPointF& screen) const;
  // The control polygon segment (`c7:p3-p4`, mitcad#4706) of an editable
  // Control Point Spline nearest a screen position within a curve's pick
  // distance, empty for none; `pixels` gets its distance.
  QString segmentAt(const QPointF& screen, double* pixels = nullptr) const;
  // What a tool that picks segments (SketchTool::picksSegments) takes at
  // `screen` where `entity` is the pick without segments: a point, a
  // midpoint or a handle stays; a segment nearer than the curve, or one
  // lying on its own spline (Degree 1, a straight stretch) where the tool
  // does not take the spline (`takesCurve` false), is the segment; else
  // the curve. A second click on the spline where they lie on each other
  // takes the segment instead (overlappingSegment).
  QString segmentOr(const QPointF& screen, const QString& entity, bool takesCurve) const;
  // The segment of the spline `curve` that lies on it under `screen`
  // (within a pixel of the curve there), empty for none.
  QString overlappingSegment(const QPointF& screen, const QString& curve) const;
  bool showProfiles() const { return m_showProfiles; }
  void setShowProfiles(bool on);
  // Show Open Ends (mitcad#5753, GitHub mitcad/Mitcad#1810): the profile
  // curves' open ends (the model's `open_ends`) marked in the view and
  // counted in the palette, whatever Show points and Show profiles say. Not
  // in the design: saved in the settings (showSketchOpenEnds,
  // SketchPreferences.hpp, off when nothing is saved, mitcad#6296), read as
  // each 2D sketch edit starts; a change holds at once in every document
  // window and at the next start.
  bool showOpenEnds() const { return m_showOpenEnds; }
  void setShowOpenEnds(bool on);
  // The Sketch Palette's Show › Unconstrained (mitcad#5804): while it is on,
  // the curves and points that are not fully constrained
  // (unconstrainedEntities; the points only while Show points is on) stay
  // highlighted in the SketchUnconstrained role, following each solve,
  // without being selected. Off as each 2D sketch edit starts.
  bool showUnconstrained() const { return m_showUnconstrained; }
  void setShowUnconstrained(bool on);
  // The bodies shown cut at the sketch plane, without what is in front of
  // it (on its normal's side), so that the sketch is not hidden.
  bool hideAbove() const { return m_hideAbove; }
  void setHideAbove(bool on);
  // How the bodies show while this 2D sketch is edited (mitcad#3236, GitHub
  // mitcad/Mitcad#970): as usual, hidden (Hide/Show Bodies, its key and the
  // palette's Hide Bodies) or faded (Fade Bodies of the sketch's menu, by
  // Preferences › Sketch's Fade bodies). One choice for the edit, which
  // starts and ends as usual: entering and leaving a sketch reset it. Hidden
  // bodies give the sketch no picks or snaps (entityAt, updateCursor); the
  // window leaves them out of the view (MainWindow::displayBodies).
  enum class BodyLook { Usual, Hidden, Faded };
  BodyLook bodyLook() const { return m_bodyLook; }
  void setBodyLook(BodyLook look);
  bool bodiesHidden() const { return m_bodyLook == BodyLook::Hidden; }
  // Hidden, or as usual again when hidden; faded, or as usual again when
  // faded. Nothing while no 2D sketch is edited.
  void toggleBodiesHidden();
  void toggleBodiesFaded();
  // What a dimension shows (mitcad#231): its value, its parameter's name or
  // both; Preferences › Sketch › Dimension text (mitcad#5804, settings
  // sketch/dimensionText), not in the design. In the order of
  // DimensionTextChoice (SketchPreferences.hpp).
  enum class DimensionText { Value, Name, NameValue };
  DimensionText dimensionTextMode() const { return m_dimensionText; }
  // Saves the preference; every open sketch follows.
  void setDimensionTextMode(DimensionText mode);
  // Takes the saved preference (a change in Preferences, an import).
  void followDimensionText();

  // --- Auto constraints while drawing (mitcad#189): the session of the
  // active drawing tool, which the palette's Auto constraint section shows.
  const AutoConstraintSession& autoConstraints() const { return m_auto; }
  void setAutoLink(AutoConstraintSession::Link link);
  void setAutoConstraint(const QString& type, bool on);
  // The session's reference among the entities that still exist; empty
  // before the first entity (or when undo took them all back).
  QString autoReference() const;
  // Whether the palette shows the Auto constraint section: a tool that
  // takes auto constraints has drawn an entity that still exists.
  bool autoConstraintsShown() const;
  // The reference and the checked types, when the next entity gets any.
  std::optional<AutoPlan> autoPlan() const;
  // The pointer is over the palette's section: the reference is
  // highlighted.
  void setAutoHover(bool on);
  bool autoHover() const { return m_autoHover; }
  // Adds the checked constraints between the reference and the entity
  // `made` in `op`. When some are refused, asks whether to keep the entity
  // with the others: false when the user cancels (the caller then rolls
  // back `op`).
  bool applyAutoConstraints(SketchOp& op, const QString& made, const QString& what);
  // A drawing tool made `made` (after its op's commit): the session's new
  // last entity.
  void recordAutoEntity(const QString& made);

  // --- For tools and the overlay
  SketchHost& host() { return m_host; }
  const SketchHost& host() const { return m_host; }
  SketchView& viewer() { return m_viewer; }
  const SketchOverlay& overlay() const { return *m_overlay; }
  QPointF toScreen(const V2& p) const;
  // A point `height` above the sketch plane (along its normal; negative
  // below), and the path of a body item out of the plane (mitcad#866), in
  // the view.
  QPointF toScreen(const V2& p, double height) const;
  QPolygonF bodyPath(const BodyItem& item) const;
  // A polyline of sketch points in the view (`closed`: back to the first);
  // on a sketch's curved face (mitcad#1768) with points put between them,
  // so that it bends with the face.
  QPolygonF screenPath(const std::vector<V2>& points, bool closed = false) const;
  // The same as the view draws it where it leaves parts out (a drawing
  // view's breaks, mitcad#6318): cut there, one polyline for each piece
  // shown; the one path where nothing is left out.
  std::vector<QPolygonF> screenPieces(const std::vector<V2>& points, bool closed = false) const;
  // Whether the view leaves a place of the sketch out (mitcad#6318): it is
  // neither drawn nor hit.
  bool leftOut(const V2& p) const;
  // Whether nothing of a point or a curve is shown, by its id.
  bool entityLeftOut(const QString& id) const;
  // The sketch's axis `x` or `y` across the view, in the pieces the view
  // shows, from its negative to its positive end; only in a view that
  // leaves parts out.
  std::vector<QLineF> axisPieces(const QString& axis) const;
  // Where a snap measures from: the place in the view; one that is left
  // out is nowhere near the pointer.
  std::function<QPointF(const V2&)> snapPlaces() const;
  // The longest piece of a line the view draws straight on a sketch's
  // curved face (SketchSurface::step: the dimensions' Projection::bend,
  // mitcad#1853); 0 on a plane.
  double faceBend() const;
  // How far `length` mm from the sketch's origin along `direction` goes in
  // the view: on a sketch's curved face (mitcad#1768) along the plane the
  // face touches at the origin (the axes drawn across the view), so that a
  // long step does not wrap round a small cylinder.
  QPointF screenAlong(const V2& direction, double length) const;
  // The sketch plane point under a view position. On a sketch's curved
  // face (mitcad#1768) where the pointer's ray meets the face (the model's
  // `sketch_surface` rays); none where it misses it.
  std::optional<V2> sketchAt(const QPointF& screen) const;
  // The unrounded inverse of toScreen, for dimension/editor layout.
  std::optional<V2> sketchAtF(const QPointF& screen) const;
  // Whether the value fields over the view are dark now (mitcad#5162), and
  // the dimensions' labels with them (mitcad#6956): Preferences › Sketch ›
  // Dark value fields on a dark view is on and the view's background is
  // dark (OcctViewer::backgroundDark).
  bool darkFields() const;
  // Millimetres per pixel near the sketch origin.
  double pixel() const;
  // Where the pointer clicked `curve` on the sketch plane (Blend Curve's
  // ends, mitcad#2107): of the recent clicks on it, the one nearest `pickedAt`
  // (the view's pick place, which is off by up to its pick tolerance)
  // within that tolerance at the click's zoom; none without one.
  std::optional<V2> clickPlace(const QString& curve, const V2& pickedAt) const;
  const Snap& snapped() const { return m_snap; }
  // snapped(), and on an acquired point's guide where the running tool puts
  // its point (SketchTool::placedSnap, mitcad#7599), which the overlay marks.
  Snap placedSnap() const;
  // Whether the snap is a command input's (mitcad#1563: Point to Point's
  // points, the drag of Move/Copy's handle), which the overlay marks as a
  // tool's.
  bool commandSnapping() const { return m_snapPicking || m_handleDrag.has_value(); }
  // The constraints that hold Move/Copy's moved geometry where it was
  // dropped on a point or a curve (mitcad#1645, `sketch.move`'s `hold`),
  // empty when it was not: for its handle (Translate), the point of the
  // `objects` at the handle's place, while X and Y Distance are still the
  // drop's `dx` and `dy` (mm); for Point to Point, the Origin Point `from`
  // (a point of the objects) where the Target Point pick `to` snapped, not
  // on the objects themselves.
  std::vector<QJsonObject> handleHold(const QStringList& objects, double dx, double dy) const;
  std::vector<QJsonObject> pickHold(const QStringList& objects, const QString& from, const QString& to) const;
  // A running command's handle in the sketch (CommandDef::sketchHandle,
  // mitcad#1563) as the view shows it: its square and the tips of its
  // arrows along the sketch's x and y axes (or along a pattern's two
  // directions from their own starts, without a square, mitcad#1640), the
  // arrows not shown (SketchHandle::hidden, mitcad#3895), and the part
  // dragged ('x', 'y', 'b' for the square, else 0).
  struct HandleShape {
    QPointF center;
    QPointF xFrom;
    QPointF yFrom;
    QPointF xTip;
    QPointF yTip;
    bool square = true;
    std::array<bool, 2> hidden{};
    char dragged = 0;
  };
  std::optional<HandleShape> handleShape() const;
  // The running command's guides (CommandDef::sketchPointer, mitcad#2674)
  // changed outside a pointer event (a live path read in the background):
  // drawn again.
  void commandGuidesChanged();
  const QPointF& cursor() const { return m_cursor; }
  bool cursorInView() const { return m_cursorValid; }
  // The pointer's place in sketch coordinates and the document's length
  // unit ("x 12.00, y -29.00 mm"; where a tool snaps it), while the pointer
  // is over the sketch plane; empty otherwise (mitcad#254).
  const QString& pointerText() const { return m_pointerText; }
  // The point or curve under a view position.
  QString entityAt(const QPointF& screen, unsigned filter = PickAll) const;
  // How far a view position is from a curve as the view draws it where it
  // leaves parts out (screenPieces), in pixels.
  double drawnDistance(const Curve2& curve, const QPointF& screen) const;
  // Highlights for picking tools.
  void setHover(const QString& entity);
  const QString& hover() const { return m_hover; }
  // How a picking tool's accepted picks are painted (mitcad#3648, GitHub
  // mitcad/Mitcad#1243): in the command input's own colour (Sketch
  // Dimension, the tangent circles), or in Preferences › Display ›
  // Selection color (the geometric constraints, whose picks are the
  // geometry they take, as a selection is).
  enum class PickedLook { CommandInput, Selection };
  void setPicked(const QStringList& entities, PickedLook look = PickedLook::CommandInput);
  const QStringList& picked() const { return m_picked; }
  PickedLook pickedLook() const { return m_pickedLook; }
  QString hoverAnnotation() const { return m_hoverAnnotation; }
  // Whether a command's panel takes the view's input now (setPaused): the
  // hovered symbol's geometry is not previewed then (mitcad#5820).
  bool paused() const { return m_paused; }
  // The constraints and dimensions of the curve or point the pointer rests
  // on (mitcad#3205, GitHub mitcad/Mitcad#782, HoverReveal.hpp): after
  // kRevealDelayMs over the same curve or point with no tool, they are
  // highlighted, and those Show dimensions or Show constraints hides are
  // drawn and picked as if shown, until the pointer has left both the
  // curve or point and them for kRevealLingerMs (not while a value of
  // theirs is edited), another curve or point takes over, a drag of
  // geometry, a tool or a command starts, or the sketch ends. The two
  // settings stay as they are. Empty when nothing is shown so.
  const QString& revealedEntity() const { return m_revealed; }
  // Whether the constraint or dimension `id`, or a fixed point's or
  // curve's Fix symbol by the entity's id, is among them.
  bool annotationRevealed(const QString& id) const { return !id.isEmpty() && m_revealedIds.contains(id); }
  const QSet<QString>& revealedIds() const { return m_revealedIds; }
  // The step list's reveal of a hidden constraint (mitcad#3647, GitHub
  // mitcad/Mitcad#1241, StepReveal in HoverReveal.hpp): while Show
  // constraints hides the constraints, the symbol of the constraint the
  // pointer is on in the list of work steps (a step of that one
  // constraint, or the constraint's row in a step's hover list) is drawn
  // and picked as if shown, at its usual place, with the usual hover and
  // selection look. setStepHover names that constraint (empty: the
  // pointer left it); its symbol stays for kRevealLingerMs after that, and
  // while the pointer is on the symbol, so that the pointer can go on to
  // it. A constraint selected while it is so revealed (a click on its
  // step, its row or its symbol) stays drawn until it leaves the
  // selection. Its deletion, a reload without it and the sketch ending end
  // both. Show constraints itself stays as it is. Logged for UI tests:
  // "Sketch step reveal: k9 (hover, selection)", "Sketch step reveal:
  // none".
  void setStepHover(const QString& constraint);
  bool stepRevealed(const QString& id) const { return m_stepReveal.shows(id); }
  bool stepRevealing() const { return !m_stepReveal.empty(); }
  const StepReveal& stepReveal() const { return m_stepReveal; }
  // The constraint `id` alone deleted with the sketch's Delete
  // (sketch.delete), whatever else was selected: the step list's Delete
  // on a step of one constraint or on a constraint's row (mitcad#3647).
  void deleteStepConstraint(const QString& id);
  // Show dimensions and Show constraints together (mitcad#3205, the
  // command sketch.toggle_annotations), one step on from what they are now
  // (toggledAnnotations, mitcad#6970); the Sketch Palette's boxes follow.
  void toggleAnnotations();
  // The constraints and dimensions that block a refused edit (mitcad#1566,
  // SketchConflict.hpp), painted in the view while its message shows:
  // their symbols and values and the curves and points they are on, in the
  // error's colour; in the hover's while the pointer is over the message
  // (`hovered`). `source` keeps the command panel's ("panel") apart from a
  // sketch action's ("action"), which the next action clears, and Esc, the
  // tool ending or another starting (mitcad#1761). A sketch that
  // does not solve paints its own conflicts as well (the Sketch Palette's
  // status, conflicts()). Logged when what is painted changes ("Sketch
  // conflict painted: k5 on c3, c6", "Sketch conflict painted: none").
  void setConflict(const QString& source, const QStringList& items);
  // A refusal for a conflict with Replace (mitcad#2090, GitHub
  // mitcad/Mitcad#475): `message` shown at `level` as the running tool's
  // (else sketch mode's) with the button, the one blocking item `blocker`
  // painted meanwhile. Pressed, it first checks that the blocker is still
  // there and the sketch unchanged since (its undo depth and revision);
  // else it replaces nothing and says so (a hint); then `replace` swaps it
  // out in an undo step of its own. The offer goes with the refusal's
  // painting (the action's conflict): the next pick, Esc, another tool,
  // Finish Sketch. Logged `Sketch conflict replace offered: k5`.
  void offerReplace(const QString& message, NoticeLevel level, const QString& blocker,
                    std::function<void()> replace);
  // Whether the value editor's text was accepted with Shift held
  // (Shift+Return or Shift+Enter, mitcad#2090), while its accept runs.
  bool editorAcceptedWithShift() const { return m_editorShift; }
  void setConflictHovered(const QString& source, bool hovered);
  QStringList conflictItems(const QString& source) const { return m_conflicts.value(source); }
  // Every item painted, each once: the sources' and the sketch's own
  // (SketchModel::conflicts, its constraints and dimensions).
  QStringList conflicts() const;
  bool conflictHovered() const { return !m_conflictHovered.isEmpty(); }
  // The curves and points the painted items are on.
  QStringList conflictEntities() const;
  // Selects the painted constraints and dimensions (the Sketch Palette's
  // status link), as clicks on them would; how many it selected.
  int selectConflicts();
  // The dimensions and constraints a window holds (view pixels; with
  // `crossing` also those it touches), as selection items (mitcad#217).
  Selection annotationsIn(const QRectF& area, bool crossing) const;
  // Whether a dimension or a constraint's symbol is at a place in the view
  // (view pixels): a right click there is for it, not for the geometry
  // under it.
  bool annotationAt(const QPointF& position) const;
  // That dimension or constraint as a selection item (mitcad#5781: the
  // context menu of a placed dimension right-clicked); invalid where there
  // is none.
  SelectionItem annotationItemAt(const QPointF& position) const;
  // The running tool's own right-click menu at a place in the view (view
  // pixels), mitcad#1540; empty when it has none, and the right-click is
  // then the tool's Esc. Each entry runs on the tool only while it is
  // still the running one, and shows its change in the view.
  std::vector<ToolMenuEntry> toolMenu(const QPointF& position);
  // A dimension's text being dragged.
  std::optional<std::pair<QString, V2>> textOverride() const { return m_textOverride; }
  void refreshView();
  void hint(const QString& message);
  // A hint about what an action did (a constraint refused or replaced,
  // mitcad#287), logged, and kept in front of the next prompt hint so a
  // tool's prompt does not hide it at once. At a level of its own
  // (mitcad#1051): a warning (a dimension added as driven instead of
  // over-constraining the sketch) stays a warning with the prompt after it.
  // An error (a selection or a click a constraint does not take,
  // mitcad#6428) goes with the tool, as error()'s does.
  void notice(const QString& message, NoticeLevel level = NoticeLevel::Hint);
  // An error of the running tool, or of sketch mode without one: it goes
  // from the status line and the message band when the tool ends or the
  // sketch finishes (mitcad#1621, SketchHost::showSourceError).
  void error(const QString& message);
  // The running tool's error is over (mitcad#6428: a pick the tool took
  // after one it refused): it goes from the status line and the message
  // band as when the tool ends.
  void clearToolError();

  // Values typed in the view.
  void setFields(const QVector<FieldSpec>& fields);
  void clearFields();
  bool typed(const QString& id) const;
  // The typed value (mm, radians, a count) when it is valid.
  std::optional<double> fieldValue(const QString& id) const;
  // The typed expression as the model takes it ("20" gives "20 mm").
  QString fieldExpression(const QString& id) const;
  QString fieldText(const QString& id) const;
  QRectF fieldRect(const QString& id) const;
  // Where the value a field sets is drawn when the field was moved off it
  // (view pixels, mitcad#4283): clear of the tool's preview, of another
  // field or of the pointer. Its dimension is drawn there and a leader
  // joins the field to it. None for a field on its value's place (its
  // dimension drawn through the field's middle) or without a dimension.
  std::optional<QPointF> fieldValuePlace(const QString& id) const;
  // For UI tests (mitcad#6950): where a value field (its id) or the open
  // value editor ("editor") lies, with its label when it shows one; where
  // it would lie on its value or beside the pointer, before it kept off
  // the view's edges and the cards; and whether its whole text shows. View
  // pixels; empty without that field.
  struct ValueBox {
    QRectF field;
    QRectF label;
    QRectF asked;
    bool wholeText = false;
  };
  ValueBox valueBox(const QString& id) const;
  // Shows what the cursor gives, while nothing is typed.
  void setLive(const QString& id, double value);
  // The field's text set by the tool's panel, as if typed into the field;
  // the tool is not told (mitcad#6990).
  void setFieldText(const QString& id, const QString& text);
  // The first field takes the keyboard, its text left as it is.
  void focusFields();
  // A value editor at a view position (a dimension's value); Up, Down and
  // the wheel step its value down to `stepLimit` (mitcad#1254). `name` is
  // the parameter's, shown before the text; with `nameInText` the text
  // starts with it (`width = 20 mm`), to be edited or deleted, and Remove
  // Name is offered (mitcad#1577).
  void openValueEditor(const QPointF& at, const QString& text, FieldSpec::Kind kind,
                       std::function<void(const QString&)> accept,
                       const QString& name = QString(), const ValueStepLimit& stepLimit = {},
                       bool nameInText = false);
  // Inserts a parameter's name at the open value editor's cursor.
  void insertIntoEditor(const QString& name);
  bool valueEditorOpen() const { return m_editor != nullptr; }
  // The R/Ø switch of the open value editor of a circle's or arc's
  // dimension (mitcad#3213): two buttons at its left, R and Ø, `diameter`
  // the one on; Ctrl+D (Cmd+D on macOS) switches from the keyboard.
  // `toggled` is told each switch and returns the text the field shows then
  // (empty: as it is); a text typed since the last switch stays.
  void addEditorSizeSwitch(bool diameter, std::function<QString(bool diameter)> toggled);
  // Whether the open value editor's R/Ø switch is on Ø; none without one.
  std::optional<bool> editorSizeSwitch() const;

  // Evaluates an expression; the expression the model takes ("20 mm") and
  // its value, or the reason it is invalid.
  bool evaluate(const QString& text, FieldSpec::Kind kind, QString& expression, double& value,
                QString& problem) const;
  // A length or angle as the sketch's readouts show it (mitcad#3401,
  // mitcad#3618): in the design's unit with its decimal places, in degrees
  // with the design's angle places, each fixed or without trailing zeros.
  QString formatLength(double mm) const;
  QString formatAngle(double radians) const;
  // How lengths in the design's unit are shown (the Units dialog's Sketch
  // length decimal places and Trim trailing zeros from sketch lengths).
  NumberStyle lengthStyle() const { return m_lengthStyle; }
  // How angles are shown (the Units dialog's Sketch angle decimal places
  // and Trim trailing zeros from sketch angles, mitcad#3618).
  NumberStyle angleStyle() const { return m_angleStyle; }
  // The open value editor shows `rounded` for `exact` (mitcad#3401): the
  // value it opened with, or the one an R/Ø switch showed. Accepted with
  // that text unchanged (after a `name = ` it shows), it sends `exact`, the
  // number with every digit or the expression it stood for.
  void setEditorExact(const QString& rounded, const QString& exact);
  const QString& lengthUnit() const { return m_unit; }
  // How the design shows lengths (mitcad#3252): the dimensions' values in
  // fractional inches or decimals of the unit.
  LengthDisplay lengthDisplay() const { return m_lengthDisplay; }
  // Millimetres per document length unit.
  double lengthScale() const { return m_unitScale; }
  // Millimetres per length unit of this symbol (mm, cm, m, in, ft, um),
  // for a sketch that is not edited (mitcad#1772).
  static double lengthScaleOf(const QString& unit);

  // Model access for SketchOp: throws the model's error (ModelBusy while
  // a job computes the model).
  QJsonObject runModel(const QJsonObject& command);
  int undoDepth() const;
  QString undoLabel() const;
  // Whether a user's edit of the sketch (`action`: "Delete", "Make
  // Driven") can run now: the model computes nothing, or a read in the
  // background gives way (mitcad#2500, GitHub mitcad/Mitcad#706). If not,
  // it is logged ("Sketch Delete waits until the model is idle"), the
  // status line says so, and `again` runs once the job has ended, unless
  // sketch mode has left this sketch by then ("Sketch Delete not done: the
  // sketch was closed while the model computed"); `again` checks what the
  // edit works on once more and asks again itself.
  bool waitForModel(const QString& action, std::function<void()> again);

  // Equal spacing (mitcad#221): the objects an Equal Spacing panel has
  // (its preview's chain is drawn numbered, in the order the model keeps).
  void setSpacingPreview(const QStringList& anchors);
  const QStringList& spacingPreview() const { return m_spacingPreview; }

  // Clean Up Stale Projections (mitcad#252): what its preview removes and
  // trims, from the command's answer (an empty object: nothing). The
  // overlay draws the removed curves as they were and the pieces cut off in
  // the remove colour, and highlights the trimmed lines, until the panel
  // ends.
  struct StalePreview {
    std::vector<Curve2> removed;
    QStringList trimmed;
    std::vector<std::pair<V2, V2>> cut;
    bool empty() const { return removed.empty() && trimmed.isEmpty() && cut.empty(); }
  };
  void setStalePreview(const QJsonObject& answer);
  const StalePreview& stalePreview() const { return m_stalePreview; }

  // Simplify Spline (mitcad#5550): the spline as it was before the
  // previewed change, drawn dashed in the guide color behind the preview
  // until the panel ends; `curve` names it in the log ("Preview original:
  // c12", "Preview original: none" for UI tests).
  void setPreviewOriginal(const std::optional<Curve2>& original, const QString& curve);
  const std::optional<Curve2>& previewOriginal() const { return m_previewOriginal; }

  // Selects curves and points of the edited sketch by id, in place of the
  // selection, as clicks would (Delete and the other selection commands
  // take them); ids the sketch lacks are left out. With `reveal` the view
  // pans to them when none is in sight, its zoom kept unless they do not
  // fit; `fit` zooms to them anyway (SketchReveal.cpp: the Sketch Palette's
  // warnings, mitcad#264; live MCP's ui_select, mitcad#265). Returns how
  // many it selected.
  int selectEntities(const QStringList& ids, bool reveal, bool fit = false);
  // A double-click on a curve of this sketch with no tool running
  // (mitcad#1541, SketchReveal.cpp): selects the smallest closed loop of
  // curves of its construction kind it bounds (the model's `sketch_loop`
  // query), else its open chain through points where exactly two curves
  // meet; Ctrl or Shift adds them to the selection. False, selecting
  // nothing, for no curve there, a text, a pattern's or an offset's curve
  // or a spline (their double-click is their own) and the axes.
  bool selectChainAt(const QPointF& screen, Qt::KeyboardModifiers modifiers);
  // A row of the item list in the timeline's place clicked (mitcad#1492):
  // the point, curve, constraint or dimension `id` of this sketch selected
  // in the view in place of the selection, or with Ctrl or Shift added to
  // it or taken out of it; false for an id the sketch lacks.
  bool selectItem(const QString& id, Qt::KeyboardModifiers modifiers);
  // A step of the step list clicked (mitcad#1750): its items selected in
  // the view in place of the selection; with Ctrl or Shift added to it,
  // or taken out of it when all of them are in it. Ids the sketch lacks
  // are left out; false when none is left.
  bool selectItems(const QStringList& ids, Qt::KeyboardModifiers modifiers);
  // Show Unconstrained (mitcad#2026, SketchReveal.cpp; the Sketch
  // Palette's button, the sketch's context menu and a click on the degrees
  // of freedom badge): the curves and points that are not fully
  // constrained, construction and projected geometry included, selected in
  // place of the selection; the sketch's axes and origin left out. The
  // status bar says how many; returns how many it selected.
  int selectUnconstrained();
  // The ids selectUnconstrained selects: the curves first, then the
  // points, each in the sketch's order.
  QStringList unconstrainedEntities() const;
  // Show Unconstrained Profile Curves (mitcad#3859, SketchReveal.cpp): of
  // the curves Show Unconstrained would select, only the profile curves
  // (not construction, not the axes; open curves too), from the same solve
  // of the whole sketch, so that a profile curve a free construction curve
  // moves is selected. The status bar says how many, that every profile
  // curve is fully constrained, that there are none, or that a conflict
  // or a failed solve leaves it unknown; returns how many it selected.
  int selectUnconstrainedProfileCurves();
  // The sketch's profile curves (curves that are not construction, the
  // axes left out), in the sketch's order.
  QStringList profileCurves() const;
  // The pattern a step of the step list made (mitcad#2089): a step of
  // kind `rectangular_pattern`, `circular_pattern` or `edit_pattern` holds
  // a pattern's copies (never its originals), and its pattern is the one
  // those copies belong to; null for any other step and when its copies
  // are gone.
  const PatternData* patternOfStep(const QString& kind, const QStringList& items) const;
  // One copy of that pattern selected alone (a curve when it has one), as
  // the view's click on it selects it; false for no pattern.
  bool selectStepPattern(const QString& kind, const QStringList& items);
  // A double-click on that step: the copy selected and the edit panel the
  // view's double-click on it opens (Edit Pattern); false for no pattern.
  bool editStepPattern(const QString& kind, const QStringList& items);
  // The edit panel a double-click on one selected item of this sketch
  // opens, shared by the view and the step list (mitcad#2089):
  // `sketch.edit_code`, `sketch.edit_text`, `sketch.edit_equation_curve`
  // (mitcad#2237), `sketch.edit_offset` or `sketch.edit_pattern`; empty for
  // none.
  QString editCommandOf(const SelectionItem& item) const;
  // The edit panel a double-click on constraint `id`'s glyph opens, shared
  // by the view and the step list (mitcad#2099): `sketch.edit_equal_spacing`
  // for an equal spacing; empty for none.
  QString constraintEditCommandOf(const QString& id) const;
  // The equal spacing an Equal Spacing step of the step list holds
  // (mitcad#2099): a step of kind `add_equal_spacing` or
  // `edit_equal_spacing` holds its `equal_spacing` constraint (and its
  // Common Spacing Dimension when it has one); empty for any other step
  // and when the constraint is gone.
  QString spacingOfStep(const QString& kind, const QStringList& items) const;
  // That constraint's glyph selected alone, as the view's click on it
  // selects it; false for none.
  bool selectStepSpacing(const QString& kind, const QStringList& items);
  // A double-click on that step: the glyph selected and Edit Equal
  // Spacing opened, as the view's double-click on it does; false for none.
  bool editStepSpacing(const QString& kind, const QStringList& items);
  // The registry's action of command `id` (the step list's menu).
  QAction* commandAction(const QString& id) const;
  // A constraint or dimension highlighted in the view as the pointer over
  // it does (mitcad#1750: a row of the step list's hover list); empty for
  // none.
  void setHoverAnnotation(const QString& id);
  // Body edges and vertices in the sketch plane (mitcad#256, mitcad#258), for
  // the tool that picks or snaps to them: the model's plane_geometry query,
  // read once while the bodies it reads stay (the model's
  // plane_geometry_key, mitcad#1646), with the window's events running
  // while it is waited for (mitcad#7744). With `outOfPlane` (the
  // Dimension tool, mitcad#866) also the others, as what they project to:
  // read once while that key stays, not after each dimension added.
  // With `outOfPlane` the items out of the plane are read off the UI thread
  // (mitcad#1656): until they are there, the tool has those in the plane,
  // and once they are, it is told again where the pointer is. `wait` reads
  // them now (a selection the tool takes as it starts).
  const BodyGeometry& bodyGeometry(bool outOfPlane = false, bool wait = false);
  // As last read, for drawing (no query).
  const BodyGeometry& bodyGeometryShown() const { return m_body; }
  // Changes whenever the sketch is read again (a tool's view of it is
  // stale then).
  int modelRevision() const { return m_modelRevision; }

signals:
  // The sketch or its status changed (the palette shows the DOF).
  void changed();
  // The option toggles changed.
  void optionsChanged();
  // The keyboard's menu key in a value field of a point prompt with nothing
  // typed in it: the Object snap menu is asked for at `global` (mitcad#8194).
  void snapMenuAsked(const QPoint& global);
  // The Construction (X) mode for new geometry changed (after
  // optionsChanged): a running Project previews again (mitcad#2786).
  void constructionModeChanged();
  // The bodies' look of the edit changed (setBodyLook, after
  // optionsChanged): the window shows the bodies again (mitcad#3236).
  void bodyLookChanged();
  void toolChanged(const QString& name);
  void geometryDragStarted();
  // The auto constraint session changed: a new tool, a choice, an entity.
  void autoConstraintsChanged();
  // The view was drawn again for a new selection or new conflicts
  // (refreshView, setConflict): the item list marks its rows (mitcad#1492).
  void viewRefreshed();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // Show points as another window's palette (or this one's) or the
  // preference set it, without logging it again: this window's view and
  // palette follow (mitcad#1764, mitcad#3625).
  void applyShowPoints(bool on);
  // Point Alignment as the palette, an import or the settings sync set it,
  // without storing it (mitcad#8066).
  void followPointAlignment(bool on);
  // Show axes as another window's palette (or this one's) set it, without
  // logging it again (mitcad#4352).
  void applyShowAxes(bool on);
  // Show dimensions and Show constraints as another window's controller
  // (or this one's) set them, without saving or logging them again: this
  // window's overlay and palette follow (mitcad#5365).
  void applyShowDimensions(bool on);
  void applyShowConstraints(bool on);
  // Show open ends as another window's palette (or this one's) set it,
  // without saving or logging it again (mitcad#6296).
  void applyShowOpenEnds(bool on);
  // A value field's style sheet, light or dark as darkFields says.
  QString fieldStyle(bool invalid) const;
  // Every open value field, its name label, the value editor with its name
  // and R/Ø switch styled again, and the dimensions' labels drawn again:
  // the preference, the view's background or the theme changed
  // (mitcad#5162, mitcad#6956).
  void restyleFields();
  // The combs read again for the curves a preview or the kept analysis
  // combs, from the sketch query's answer last read (mitcad#2520); logged
  // when they change.
  void updateCurvatureComb();
  // The selection item of a point, curve, constraint or dimension of this
  // sketch (selectItems); false for an id the sketch lacks.
  bool selectionItemOf(const QString& id, SelectionItem& item) const;
  struct Field {
    FieldSpec spec;
    QPointer<QLineEdit> edit;
    QPointer<QLabel> label;
    bool typed = false;
    bool valid = false;
    double value = 0.0;
    QString expression;
    // The user types into this one: typed into it or moved to it with Tab.
    // Until then the mouse passes it to the view (mitcad#671).
    bool engaged = false;
    // Its width before its text grows it (mitcad#1724).
    int baseWidth = 0;
    // Its value's place when it was moved off it (fieldValuePlace).
    std::optional<QPointF> valuePlace;
    // Where it would lie, its label with it, before it kept off anything
    // (valueBox).
    QRectF asked;
  };

  // While one lives, a handler of the tool runs (mitcad#6161): the left
  // button and Esc wait for its end (`press`: its release is still to come).
  class ToolHandler {
  public:
    explicit ToolHandler(SketchController& controller, bool press = false);
    ~ToolHandler();
    ToolHandler(const ToolHandler&) = delete;
    ToolHandler& operator=(const ToolHandler&) = delete;

  private:
    SketchController& m_c;
  };
  // The tool's move to where the cursor snapped.
  void moveTool();
  // Whether an input waits for the tool's handler: `again` is then called
  // after it, once the model is idle, while the same sketch is edited.
  // `what` for the log (none for a move).
  bool waitsForTool(ToolTurn::Input input, const QString& what, std::function<void()> again);
  bool buttonWaitsForTool(const QEvent& event);

  bool viewerEvent(QEvent* event);
  bool fieldEvent(QLineEdit* edit, QEvent* event);
  // Whether `key` in the tool's value field `edit` is the window's while
  // nothing is typed into the field: Hide/Show Bodies' or Construction's
  // key, which runs instead of a letter in the field (mitcad#3236,
  // mitcad#3691), and the Undo and Redo keys (mitcad#7294).
  bool liveValueShortcut(const QLineEdit* edit, const QKeyEvent* key) const;
  // The mouse on a field the user does not type into (`source`: the field
  // or its fx button) goes to the view while a tool waits for a point.
  bool fieldMouse(QLineEdit* edit, QWidget* source, QEvent* event);
  // For UI tests: where the fields are, once the pointer rests.
  void logFieldPlaces();
  void updateCursor(const QPointF& position);
  void placeFields();
  void fieldEdited(int index);
  // Reads a field's text: whether something is typed and what it gives.
  void readField(Field& field);
  // A drawing tool's field as wide as its text, from its own width up to
  // grownFieldLimit (mitcad#1724); true when its width changed.
  bool fitField(Field& field);
  // The value editor likewise, kept inside the view and off the cards.
  void fitEditor();
  // Where the fields and the value editor may lie: the view below the rows
  // of cards at its top, off the cards over it (mitcad#6950).
  FieldRoom fieldRoom() const;
  // The place of the value editor `edit` nearest `box` in that room.
  QPoint editorPlace(const QLineEdit& edit, const QRectF& box) const;
  // Moves the open value editor there when it no longer is: it grew, or a
  // card or the view's edge moved over it.
  void keepEditorClear();
  void acceptEditor();
  void closeEditor();
  // An error of `source` (mitcad#1621): error() and the value editor's own.
  void sourceError(const QString& message, const QString& source);
  // A notice or the prompt after it (notice(), hint()) at its level; an
  // error with its source (mitcad#6428).
  void showNotice(const QString& message, NoticeLevel level);
  // A `sketch.set_dimension` result's own parameters kept as user
  // parameters (mitcad#1535): logged, and the model's notes shown.
  void noteKeptParameters(const QJsonObject& result);
  void selectAnnotation(const QString& kind, const QString& id, Qt::KeyboardModifiers modifiers);
  void startDrag();
  void applyDrag();
  bool holdsMove(const QMouseEvent& move);
  void giveHeldMove();
  // The waiting move and drag step, worked out right before the window paints.
  void watchFrames();
  void stopWatchingFrames();
  void beforeFrame();
  // The view has shown its last frame (SketchViewSignals::framePresented).
  void framePresented();
  void endDrag();
  // The selected points and curves of this sketch when `entity` is one of
  // several of them (mitcad#837): a press on it drags them together.
  // Empty otherwise.
  QStringList selectionDraggedWith(const QString& entity) const;
  // A selected text of this sketch under the press (mitcad#1911): the box
  // round its outline, a pick margin round it; a press there drags it.
  // Not a text on a path, which follows its curve. Empty when none.
  QString selectedTextAt(const QPointF& screen) const;
  // A single point dragged (mitcad#1538): where the pointer at `position`
  // snaps it to, as the Line tool snaps (points, curve ends, centres,
  // midpoints, quadrants, intersections, curves and the origin; not to the
  // grid or onto the axes across the view), and to the bodies' geometry in
  // the plane (m_dragBody), into m_snap; with Shift or Alt
  // held, where the pointer is. Its own curves and what holds it already
  // are left out.
  void snapDrag(const QPointF& position, Qt::KeyboardModifiers modifiers);
  // The body corners, edges and round edges' centers in the sketch plane
  // that a dragged single point snaps to (mitcad#6365), into m_dragBody as
  // the drag starts, whose steps change only this sketch; without those the
  // sketch has projected already.
  void takeDragBodies();
  // The dropped point held where it snapped (SketchOp::constrain: point
  // on point, on curve, on a body's edge projected for it, ...), in an undo
  // step of its own that endDrag merges into the drag's; false when the
  // model refused it (the action's notice says why), with nothing projected.
  bool holdAtDrop(const QString& point, const Snap& snap);
  // A circle's rim or an arc dragged (mitcad#8098): the circle or arc that
  // `drawn`, the dragged curve as the pointer (none: the model) puts it, comes
  // to touch, of `only` when given. None with Shift or Alt held and with Add
  // constraints while drawing off.
  std::optional<CurveContact> dragContact(const Curve2& drawn, const V2* pointer,
                                          const QString& only = QString()) const;
  // The dragged curve brought to touch `other` exactly, where its
  // constraints took it off the place asked for; into m_dragContact. False
  // when they keep it from touching.
  bool settleDragContact(const QString& other);
  // The dropped curve's Tangent where the drag showed it, when it is safe
  // (SketchOp::addAuto), in an undo step that endDrag merges into the drag's.
  bool holdDragContact(const QString& curve, const CurveContact& contact);
  // A modal dialog took the input mid-drag (a long computation's progress,
  // P7), and with it the release: the drag ends when the model is free.
  void interruptDrag();
  void forwardClick(const QMouseEvent* release);
  // The clicks and the hover on the sketch's axes and origin, which the
  // view does not show: while a command's panel runs (paused), on the axes
  // for an input that takes them (mitcad#876); with no tool running
  // (`selecting`), on the axes and the origin, which a click selects like
  // construction geometry and a drag never moves (mitcad#899). True when
  // the event was taken. `annotationThere`: whether a dimension's value or
  // a symbol lies at the event's place, where the caller has asked the
  // overlay already (a pointer move asks once, mitcad#6625); none: asked
  // here.
  bool axisPickEvent(QEvent* event, bool selecting, std::optional<bool> annotationThere = std::nullopt);
  // A click on a dimension's value while a command's panel runs, for an
  // input that takes dimensions (mitcad#3525): the press picks it, and
  // the press and the release are not the view's. True when the event was
  // taken.
  bool dimensionPickEvent(QEvent* event);
  // A click on a dimension while a value field of a command's panel has
  // the keyboard (mitcad#5999, SketchCommandPicks.cpp): the press puts its
  // parameter's name into the field (a driven dimension without one puts
  // nothing), never selects it nor starts a drag of the view; the pointer
  // over one is highlighted as a hover and shows its tooltip. True when
  // the event was taken. endDimensionInsert() takes the hover back.
  bool dimensionInsertEvent(QEvent* event);
  void setDimensionInsertHover(const QString& dimension);
  void endDimensionInsert();
  QString m_insertHover;        // the dimension highlighted for the field
  bool m_insertTooltip = false; // its tooltip shown by dimensionInsertEvent
  bool m_insertPressed = false; // the press was a dimension's insertion
  // The axis under a view position, as its axisPick() id, when no entity
  // of the sketch is nearer; empty otherwise.
  QString axisAt(const QPointF& screen) const;
  // What a click with no tool running selects there of the axes and the
  // origin (their pick ids, SketchModel::axisSelectionPick), when no
  // dimension, constraint symbol or sketch entity wins it, nor anything
  // precise the view picks itself (OcctViewer::claimsClick: a text, a body
  // edge or vertex in sight or behind faces) (mitcad#899); empty
  // otherwise. `annotationThere` as axisPickEvent's.
  QString axisSelectionAt(const QPointF& screen, std::optional<bool> annotationThere = std::nullopt);
  // Whether the hover is an axis or the origin's pick.
  bool axisHovered() const;
  // While a command's panel runs (SketchCommandPicks.cpp, mitcad#1563):
  // the input that picks points with the sketch's snaps (the pointer snaps
  // as the drawing tools' does, a click picks the point or place it
  // snapped to) and the command's handle (a press on it drags its values).
  // True when the event was taken.
  bool snapPickEvent(QEvent* event);
  bool handleEvent(QEvent* event);
  // The running command's own use of the pointer (CommandDef::sketchPointer,
  // mitcad#2674, SketchCommandPicks.cpp): its mouse events and keys in the
  // view go to it while it takes the pointer; true when it took the event.
  bool commandPointerEvent(QEvent* event);
  // The snap for a command at the view position `screen` (`raw` its place
  // on the sketch plane), as the drawing tools snap, away from `moves`
  // (entities and their points). `prompt`: for a point the command asks for,
  // which the Object snap menu's checks apply to (mitcad#8194).
  Snap commandSnap(const V2& raw, const QPointF& screen, const QStringList& moves, bool prompt = false);
  // The handle's part under a view position: 'x', 'y', 'b' or 0.
  char handlePartAt(const QPointF& screen) const;
  // The handle dragged to the view position `screen` with `modifiers`
  // held: its values set by how far it went, snapped.
  void dragHandle(const QPointF& screen, Qt::KeyboardModifiers modifiers);
  // Ends what the command's picks and handle hold (a panel closed).
  void endCommandPicks();
  // For UI tests: where the command's handle is, when that changes.
  void logHandle();
  int fieldIndex(const QString& id) const;
  QString describeStatus() const;
  // Logs what setConflict() paints when it changed, and draws it.
  void conflictChanged();

  CommandRegistry& m_registry;
  SketchHost& m_host;
  SketchView& m_viewer;
  // The view's widget and whether the view still is (mitcad#5845): the
  // event filter compares the widget without asking the view, and asks
  // nothing of a view being destroyed (SketchView::lifeToken).
  QPointer<QWidget> m_viewWidget;
  std::weak_ptr<const bool> m_viewerLife;
  QString m_uid;
  // The open drawing sketch's address (enterDrawing, mitcad#5845); empty
  // for a design sketch.
  QJsonObject m_drawingSketch;
  // routeCommandsTo (mitcad#5845).
  QPointer<SketchController> m_routeTo;
  // keepConstraintSelection (mitcad#3232).
  QString m_keptConstraintType;
  Selection m_keptConstraintSelection;
  SketchModel m_model;
  std::optional<LoadedSketch> m_loaded; // enter's, until its reload takes it
  QString m_unit = QStringLiteral("mm");
  double m_unitScale = 1.0; // mm per unit
  NumberStyle m_lengthStyle{kDefaultLengthDecimals}; // the unit's places (mitcad#3401, mitcad#3618)
  NumberStyle m_angleStyle{kAngleDecimals};          // the angles' places (mitcad#3618)
  // The open editor's rounded text and what it stands for (setEditorExact).
  QString m_editorRounded;
  QString m_editorExact;
  LengthDisplay m_lengthDisplay = LengthDisplay::Decimal;
  QString m_status;         // last logged status
  QString m_loggedProjections; // the linked projections last logged
  QString m_loggedView;     // last logged view placement
  // What logView's places were last worked out for (viewLogInputs,
  // mitcad#2997): a frame after which it is the same (a tool's preview
  // following the pointer, the pointer's place, a hover) lays out no
  // dimension or symbol for them.
  QString m_viewLogFor;
  QString viewLogInputs() const;
  QString m_loggedGlyphs;   // the inactive constraints' symbol places last logged
  // The blocking items of refused edits by source (setConflict), the
  // sources whose message the pointer is over, and the line last logged.
  QHash<QString, QStringList> m_conflicts;
  QSet<QString> m_conflictHovered;
  QString m_loggedConflict;
  SketchOverlay* m_overlay = nullptr;
  std::unique_ptr<SketchTool> m_tool;
  QHash<QString, QString> m_toolIcons; // by tool name
  // A guide step's check of the tool's input (mitcad#2440), and whether it
  // held back the last press (its release goes with it).
  GuideCheck m_guideCheck;
  bool m_guideHeldPress = false;
  ToolTurn m_toolTurn; // what came while a handler of the tool ran (mitcad#6161)

  bool m_paused = false;
  // A command input's snaps and handle (mitcad#1563): whether m_snap is a
  // snap input's, a press for it, the handle as its drag started with the
  // part dragged and the sketch place pressed, the values last sent, and
  // the handle's place last logged.
  bool m_snapPicking = false;
  bool m_snapPressed = false;
  QPointF m_snapPress;
  // A left press the command's own pointer took (mitcad#2674), until its
  // release, and the pointer's last place on the sketch plane.
  bool m_pointerPressed = false;
  std::array<double, 2> m_pointerAt{};
  std::optional<SketchHandle> m_handleDrag;
  char m_handlePart = 0;
  V2 m_handlePress;
  QPointF m_handlePressScreen;
  bool m_handleMoved = false; // further than a click from the press
  std::array<double, 2> m_handleSent{};
  // Where a drop holds the moved geometry (mitcad#1645): the point of the
  // objects at the handle's place as its drag started, where the handle
  // went last, the last drop on a point or a curve (that point, the snap
  // and the values it set), and where each snap input's pick snapped.
  QString m_handleBase;
  V2 m_handlePlace;
  struct HandleDrop {
    QString point;
    Snap snap;
    std::array<double, 2> values{};
  };
  std::optional<HandleDrop> m_handleDrop;
  QHash<QString, Snap> m_pickSnaps;
  QString m_loggedHandle;
  bool m_construction = false;
  bool m_gridSnap = true;
  double m_gridStep = 0.0;
  bool m_showDimensions = true;
  bool m_showConstraints = true;
  bool m_showPoints = false;
  bool m_showAxes = true; // mitcad#4352
  bool m_showProfiles = true;
  bool m_showOpenEnds = false; // mitcad#5753, read in enter()
  bool m_showUnconstrained = false; // mitcad#5804
  bool m_hideAbove = false;
  BodyLook m_bodyLook = BodyLook::Usual; // mitcad#3236
  // Curvature comb (mitcad#2520): the kept analysis' curves (mitcad#5804),
  // the sketch query's answer the combs are read from, the combs, the
  // scale kept through a drag and the line last logged.
  SketchCurvatureComb m_keptComb;
  // The curves a command's preview combs (mitcad#4133).
  QStringList m_previewComb;
  QJsonObject m_combSketch;
  CurvatureCombDrawing m_comb;
  double m_combScale = 0.0;
  QString m_combLogged;

  AutoConstraintSession m_auto;
  bool m_autoHover = false;
  mutable QString m_autoTarget; // the reference last logged as a target

  Snap m_snap;
  QPointF m_cursor;
  bool m_cursorValid = false;
  // The last notice(), until the next prompt hint has shown it, and its
  // level (mitcad#1051).
  QString m_notice;
  NoticeLevel m_noticeLevel = NoticeLevel::Hint;
  // The pointer's place (pointerText()), the last one shown, and the one
  // last logged ("Sketch pointer x 12.00, y -29.00 mm", once the pointer
  // rests: logPointer()).
  QString m_pointerText;
  QString m_movedPointer;
  QString m_loggedPointer;
  QString m_loggedFieldPlaces;
  // A left press on a field the view took (fieldMouse()), until its release.
  QPointer<QWidget> m_fieldPress;
  QTimer m_pointerTimer;
  // "x 1.0000, y -2.5000 mm": with the unit's decimal places, or with
  // `decimals` places when given (a log line's fixed ones).
  QString pointerTextAt(const V2& at, int decimals = -1) const;
  void setPointerText(const QString& text);
  // The pointer's place as the tool puts it on a guide (placedSnap()).
  void showPlacedSnap();
  void logPointer();
  // Lines acquired for their extensions (mitcad#2035): resting the pointer
  // on a line for the dwell (about 0.4 s; MITCAD_TEST_DWELL_MS for UI tests)
  // without moving more than a few pixels acquires it, at most two.
  bool m_extensionSnap = true;
  QStringList m_acquired;
  QTimer m_dwellTimer;
  QPointF m_dwellAt; // where the pointer came to rest
  // A drawing tool's pointer moved to `position`: the dwell starts again
  // when it went further than a few pixels from where it rested.
  void restartDwell(const QPointF& position, Qt::KeyboardModifiers modifiers);
  // The dwell is over: the line the pointer rests on is acquired, or
  // released when it was acquired already.
  void acquireAtDwell();
  // Every acquired line released, for `why` (the log's reason).
  void releaseAcquired(const QString& why);
  // Points acquired for their alignment guides (mitcad#4282), by the same
  // dwell, at most two.
  bool m_pointAlignment = true;
  QStringList m_alignPoints;
  // Every acquired point released, for `why` (the log's reason).
  void releaseAlignPoints(const QString& why);
  // A guide shown without snapping (guideOnlySnap(), mitcad#5755), and
  // what the log said of it last (for UI tests, when it changes).
  Snap m_guideOnlySnap;
  QString m_loggedGuideOnly;
  // How far the running tool had got before an input that may place a
  // point (mitcad#5755): the points of its shape in progress
  // (SketchTool::pointsHeld) and the actions committed so far.
  struct ToolProgress {
    int held = 0;
    int committed = 0;
  };
  int m_actionsCommitted = 0;
  ToolProgress toolProgress() const;
  // Whether the tool took a point since `before`: one more held, or an
  // action committed (the shape's last point, the Point tool's, a line of a
  // chain). A shape given up at its last click (the model refused it) holds
  // fewer and committed nothing.
  bool pointTaken(const ToolProgress& before) const;
  // After a click or Enter: when the tool took a point (it holds more
  // points of its shape, or an action was committed), the acquired points
  // are released, `onGuide` saying whether the point went onto one of
  // their guides; a click the tool refused keeps them.
  void releaseAlignPointsAfter(const ToolProgress& before, bool onGuide);
  // The acquired points whose source the sketch no longer has (a deleted
  // point or curve, an undo) released after a reload.
  void releaseGoneAlignPoints();

  // The Object snap menu at a point prompt (mitcad#8194,
  // SketchSnapChoices.cpp, SnapChoices.hpp). The kinds checked until this
  // edit of the sketch ends: what of the sketch they do not name (the grid,
  // the alignment guides) stays as its own switch has it.
  SnapChoices m_snapChoices;
  // The action for the next point: the place picked first (Temporary Track
  // Point's, From's base, Mid Between 2 Points' first) and what the pointer
  // is on for the second; the place they give, From's offset, and the tool's
  // value fields while From's two offsets take their place.
  struct Once {
    SnapOnce action = SnapOnce::Off;
    std::optional<Snap> first;
    std::optional<Snap> pick;
    V2 place;
    V2 offset;
    bool ownFields = false;
    QVector<FieldSpec> fields;
    QHash<QString, QString> typed; // what was typed in those that place its point, by field
    bool hinted = false;           // its prompt stands in the hint line
  };
  Once m_once;
  QString m_toolPrompt; // the tool's last hint(), shown again after an action
  // Whether the menu shows `kind` checked (objectSnapRuns without None).
  bool objectSnapChecked(const QString& kind) const;
  // Whether the next click picks the action's first point.
  bool snapOncePicks() const;
  void showSnapOnceHint();
  // The track point as the snapper takes it.
  void trackSnapOnce(SnapSettings& settings) const;
  // m_snap as the action puts it (Placed) for the pointer's place `raw`.
  void applySnapOnce(const V2& raw, double gridStep);
  // From's place from its offset, the typed values first.
  void placeSnapOnceOffset();
  // A press that picks the action's first point; false: the tool's press.
  bool takeSnapOncePick();
  // Whether a typed offset that is no length holds the click back (said).
  bool snapOnceRefused();
  // From's two offsets in place of the tool's fields that place its point;
  // those that place nothing (FieldSpec::placesPoint) stay behind them.
  void showSnapOnceFields();
  // The texts of the fields that place nothing, as they are in `before`, into
  // the same fields of m_fields.
  void keepFields(const QVector<Field>& before);
  // The tool's own fields again. What was typed in those that place its point
  // comes back `withTyped` only, in the others always.
  void restoreToolFields(bool withTyped);
  // Enter while From asks for its offset: the point placed there.
  bool confirmSnapOnce();
  // After a click or Enter: the action ends when the tool took a point.
  void settleSnapOnce(const ToolProgress& before);
  // The action given up, for `why` (the log's reason, the program's own
  // fixed words); false without one.
  bool dropSnapOnce(QLatin1String why);
  void endSnapOnce();

  // The place of a press that the action worked out (a Placed snap), until its
  // release, and where the pointer was: the action has ended by then, and the
  // pointer lies on the second pick (W-996).
  std::optional<Snap> m_placedPress;
  QPointF m_placedPressAt;
  // m_snap at that place again, unless the pointer at `position` was dragged
  // away from the press.
  void holdPlacedPress(const QPointF& position);

  // The constraints drawn highlighted after a click aligned a point, until
  // m_flashTimer (500 ms) ends it.
  QStringList m_flashed;
  QTimer m_flashTimer;
  QString m_hover;
  // Finish Block's cancel of a block edited in a sketch of its own
  // (finishBlock, MainWindow::finishSketch).
  bool m_cancelBlock = false;
  QStringList m_picked;
  PickedLook m_pickedLook = PickedLook::CommandInput;
  QString m_hoverAnnotation;
  // The hover's reveal (mitcad#3205): the curve or point resting under the
  // pointer (m_revealTimer runs for it), the one whose constraints and
  // dimensions are shown and their ids (relatedAnnotations), the
  // annotation under the pointer (any kind the overlay draws, whatever the
  // selection filter), whether the pointer left the view, and the linger
  // that ends the reveal once the pointer is on neither.
  QString m_revealCandidate;
  QString m_revealed;
  QSet<QString> m_revealedIds;
  QString m_pointerAnnotation;
  bool m_pointerOut = false;
  // A crowded row's compact mark under the pointer (mitcad#4575): its row's
  // point or curve and its symbols' ids (SketchOverlay::Hit's row and
  // members), and those of the mark the rest is running for (empty while
  // it runs for a curve or point).
  QString m_pointerRow;
  QStringList m_pointerRowMembers;
  QStringList m_revealCandidateMembers;
  QTimer m_revealTimer;
  QTimer m_revealLinger;
  // The step list's reveal (mitcad#3647), its linger and its last log line.
  StepReveal m_stepReveal;
  QTimer m_stepRevealLinger;
  QString m_loggedStepReveal;
  // The linger is over: the hover's part ends unless the pointer is on
  // the symbol.
  void endStepHover();
  // The selection now: what was selected while revealed stays revealed.
  void followStepSelection();
  // The constraints the model has now, after a reload.
  void keepStepReveal();
  void logStepReveal();
  // Starts or stops the timers from the hover, the annotation under the
  // pointer and the state of tools and drags.
  void followReveal();
  // The rest is over: the candidate's annotations shown.
  void revealAtRest();
  // Whether the pointer still holds the reveal: in the view, over its
  // curve or point or one of its annotations.
  bool revealHeld() const;
  // Whether the pointer is in the view on a revealed symbol or value
  // (mitcad#3707): it holds the reveal, and the curve or point the symbol
  // or value lies over starts no rest.
  bool onRevealedAnnotation() const;
  // The reveal ended, for `why` (the log's reason).
  void clearReveal(const QString& why);

  // A press on geometry: a click (selection) or the start of a drag.
  bool m_pressed = false;
  // A press on the degrees of freedom badge (mitcad#2026): its release
  // selects what is not fully constrained; a drag from it is handed to the
  // view, pressed where it began.
  bool m_badgePressed = false;
  bool m_dragging = false;
  bool m_refreshingDrag = false; // refreshingHeldDrag
  bool m_forwarding = false;
  QPointF m_pressPosition;
  QPointF m_rightPressPosition;
  Qt::KeyboardModifiers m_pressModifiers;
  QString m_dragEntity;
  // The places on the sketch plane of the last clicks on curves, newest
  // last, each with the click's millimetres per pixel (clickPlace).
  struct ClickPlace {
    QString curve;
    V2 at;
    double pixel = 1.0;
  };
  QVector<ClickPlace> m_clickPlaces;
  // The selection dragged together with m_dragEntity (mitcad#837); empty
  // when only m_dragEntity is dragged.
  QStringList m_dragSelection;
  QString m_dragDimension; // a dimension's text
  // A fit point spline's tangent handle dragged (mitcad#2627): its fit
  // point and side; m_dragEntity is the spline.
  QString m_dragHandlePoint;
  bool m_dragHandleAfter = true;
  // Why the model refused the handle drag's first refused step (its
  // dimensions hold it, mitcad#4728): the status line says it when the
  // drag changed nothing. Empty for none.
  QString m_dragHandleRefusal;
  // A left press on an axis a command's input takes, or on an axis or the
  // origin a click selects (axisPickEvent()): its pick id, until the
  // release picks it or a drag hands the press on to the view.
  QString m_axisPress;
  V2 m_dragStart;
  V2 m_dragLast;
  V2 m_dragTarget;
  int m_dragDepth = 0;
  int m_dragSteps = 0;
  bool m_dragPending = false;
  // A single point dragged snaps (snapDrag, mitcad#1538): the points and
  // curves it does not snap to, the snap at the release (none when the
  // drag ended otherwise) and the snap last logged.
  bool m_dragSnaps = false;
  QSet<QString> m_dragSkipPoints;
  QSet<QString> m_dragSkipCurves;
  BodyGeometry m_dragBody; // takeDragBodies()
  Snap m_dropSnap;
  // A circle's rim or an arc dragged against another (mitcad#8098): the
  // contact shown, the curves left out (those related to it already and those
  // it could not be brought to touch), whether Shift or Alt is held, whether
  // the drag was released, and the contact last logged.
  std::optional<CurveContact> m_dragContact;
  // How far the contact holds a dragged arc's center from where the pointer
  // alone would have it (W-484): the next step starts without it.
  V2 m_dragContactShift;
  QSet<QString> m_dragContactSkip;
  bool m_dragFreely = false;
  bool m_dropContact = false;
  QString m_loggedDragContact;
  QString m_loggedDragSnap;
  // A text dragged (mitcad#1911): its anchor at the press and where the
  // last step put it; the anchor snaps as a dragged point does, and each
  // step moves the text by the model's sketch.move.
  bool m_dragText = false;
  V2 m_dragAnchor;
  V2 m_dragAnchorLast;
  std::optional<std::pair<QString, V2>> m_textOverride;
  QTimer m_dragTimer;
  // The sketch work of pointer moves goes no faster than the view shows it
  // (mitcad#8159): a drag's step whose picture no frame has shown yet keeps
  // the next one waiting, and once the moves since the last frame took longer
  // than kMoveBudgetMs, of the moves waiting in the queue only the newest is
  // worked out. Any other input, and the window's next paint, takes a waiting
  // move first.
  bool m_dragStepUnshown = false;
  double m_moveMs = 0.0;
  std::unique_ptr<QMouseEvent> m_heldMove;
  QTimer m_moveTimer;
  QPointer<QWidget> m_frameWindow; // whose paints beforeFrame precedes
  // The edits waiting for a job to end (waitForModel, mitcad#2500).
  QSet<QString> m_waitingEdits;
  // The presses waiting for one (mitcad#6114).
  WaitingPresses m_waitingPresses;

  QVector<Field> m_fields;
  QPointer<QLineEdit> m_editor;
  FieldSpec::Kind m_editorKind = FieldSpec::Kind::Length;
  std::function<void(const QString&)> m_editorAccept;
  bool m_editorShift = false; // accepted with Shift (mitcad#2090)
  // The refusal's Replace offered (mitcad#2090, offerReplace): the item it
  // swaps out, the message's source, the sketch's undo depth and revision
  // then, and the swap.
  struct ReplaceOffer {
    QString blocker;
    QString source;
    int depth = -1;
    QString revision;
    std::function<void()> replace;
  };
  std::optional<ReplaceOffer> m_replaceOffer;
  int m_replaceOffers = 0; // which offer a button belongs to
  void dropReplaceOffer();
  void pressReplace(int offer);
  std::optional<int> m_editorToolSession; // a callback belonging to this tool session
  QPointer<QLabel> m_editorLabel; // "d3 =" before the editor (mitcad#231)
  QRectF m_editorAsked;            // where it was asked to open, on its value (valueBox)
  int m_editorBaseWidth = 0;       // its width before its text grows it (mitcad#1724)
  QString m_editorDimension;       // the dimension it edits
  QString m_editorText;            // the text it opened with
  QString m_editorName;            // the name its text opened with (mitcad#1577)
  // Its R/Ø switch (mitcad#3213): the Ø button, the text the last switch
  // showed (a text that differs was typed), and whether a placed
  // dimension's switch was applied when its value was taken.
  QPointer<QWidget> m_editorSize;
  QPointer<QToolButton> m_editorDiameter;
  // Its ± button, a placed dimension's Tolerance… (mitcad#8219).
  QPointer<QToolButton> m_editorTolerance;
  void addEditorTolerance();
  void editorTolerance();
  QString m_editorSizeText;
  bool m_editorSizeApplied = false;
  QString m_tooltipDimension;      // the dimension or constraint whose tooltip is shown
  // Logs what each dimension shows ("Dimension texts: k5 d1 = 60.00, ...").
  void logDimensionTexts() const;
  // Shows the tooltip of the dimension under the pointer, or of an inactive
  // constraint (mitcad#721; empty: none), kept while the pointer stays in
  // `area`, the text's or the symbol's place (view pixels, mitcad#4105).
  void showDimensionTooltip(const QString& dimension, const QPointF& at, const QRectF& area = QRectF());
  DimensionText m_dimensionText = DimensionText::Value;

  // Equal spacing (mitcad#221): a running panel's objects, and the chains
  // last logged (by constraint).
  QStringList m_spacingPreview;
  QHash<QString, QString> m_loggedSpacings;
  void logSpacings();

  // Clean Up Stale Projections' preview (mitcad#252).
  StalePreview m_stalePreview;
  // Simplify Spline's original behind its preview (mitcad#5550).
  std::optional<Curve2> m_previewOriginal;

  // Body edges and vertices in the sketch plane (mitcad#256): what the tools
  // have, and the sketch, geometry key and tool session they last looked for.
  BodyGeometry m_body;
  QString m_bodyKey;
  // The model's plane_geometry_key (mitcad#1646), read once per document
  // revision (m_geometryRevision): it stays while an edit of the sketch
  // itself leaves the bodies before it as they are.
  QString geometryKey();
  QString m_geometryRevision;
  QString m_geometryKey;
  // The items in the plane, the sketch and geometry key they were read for
  // (none: not read, or cancelled) and the log's line of them; reads them
  // for `key` unless they are those already (mitcad#7744). False when the
  // sketch was left meanwhile or the model computes.
  std::vector<BodyItem> m_inPlaneItems;
  QString m_inPlaneKey;
  QString m_inPlaneText;
  bool readInPlane(const QString& key);
  // Those out of it (mitcad#866: per geometry key), and whether m_body has
  // them.
  std::vector<BodyItem> m_outOfPlaneItems;
  QString m_outOfPlaneKey;
  bool m_bodyOutOfPlane = false;
  // The key whose items out of the plane are being read off the UI thread
  // (mitcad#1656), and what makes the read and takes its answer.
  QString m_outOfPlaneReading;
  QJsonObject outOfPlaneQuery() const;
  void readOutOfPlaneLater(const QString& key);
  // `later`: read off the UI thread after the tool looked, which is then
  // told again where the pointer is.
  void takeOutOfPlane(const QString& key, std::vector<BodyItem> items, const QString& error, bool later);
  void setBodyItems();
  // Where the sketch plane cuts the visible bodies (mitcad#2324, the
  // `plane_geometry` query's `section` form), for the drawing tools' section
  // snaps: read off the UI thread when the sketch opens and whenever the
  // geometry key changes (the bodies before the sketch changed), never per
  // pointer move; empty until read. `m_sectionKey` is the key read,
  // `m_sectionReading` the one being read.
  const BodyGeometry& sectionGeometry();
  BodyGeometry m_section;
  QString m_sectionKey;
  QString m_sectionReading;
  void readSectionLater(const QString& key);
  void takeSection(const QString& key, std::vector<BodyItem> items, const QString& error, bool later);
  // Where the items out of the plane are in the view (mitcad#866), made
  // again only when the items or the camera change.
  struct BodyScreen {
    QPolygonF line;
    QRectF box;
    QPointF center;
  };
  mutable std::vector<BodyScreen> m_bodyScreen;
  mutable std::array<QPointF, 4> m_bodyScreenView{};
  mutable int m_bodyScreenRevision = -1;
  const std::vector<BodyScreen>& bodyScreens() const;
  // entityAt()'s items out of the plane (mitcad#866): the points (vertices,
  // edges seen end on, centres) or the edges within `reach` pixels where
  // the view shows them that would beat `bestDistance` counted `tie`
  // further, nearest first, the first in sight (OcctViewer::inSight).
  void outOfPlaneAt(const QPointF& screen, bool points, double reach, double tie, QString& best,
                    double& bestDistance) const;
  QString m_revision; // the document's, when the sketch was read
  int m_toolSession = 0;
  std::optional<NewText> m_newText; // mitcad#6990
  // The view takes a tool's clicks (its cursor, its hint keys), or not while
  // the tool's panel has the view.
  void setToolInput(bool on);
  int m_modelRevision = 0;
  // A sketch on a cylindrical or conical face (mitcad#1768): the placement
  // of its component in the view (the pointer's rays go back by it), the
  // sketch point of the last hit (the turn of the face the next ray is met
  // on) and the hits asked for, by place, camera and sketch revision.
  std::optional<V2> surfaceAt(const QPointF& screen) const;
  gp_Trsf m_placement;
  mutable std::optional<V2> m_surfaceAround;
  mutable QHash<QString, std::optional<V2>> m_surfaceHits;

  // The pick list of sketch editing (mitcad#2957, GitHub mitcad/Mitcad#966,
  // SketchPickListView.cpp, app/COMMANDS.md "Selection"): a press on a
  // curve with no tool running arms it (armPickList), a move past the drag
  // distance, the release or another press disarms it; held still for the
  // view's pick list time, it opens beside the pointer with the sketch's
  // curves under the press the selection filter takes (sketch/SketchPickList),
  // when there are two or more, in the step list's words. The press is the
  // list's then: its moves drag nothing and its release clicks nothing. The
  // pointer over a row highlights its curve (setHover), a click on a row
  // picks that curve as a click on it would (OcctViewer::clickItem) with
  // the keys held then. Esc, a press elsewhere, a tool, a command's panel,
  // leaving the sketch or a listed curve gone close it. Logged as "Sketch
  // pick list at x,y: n curves: <id> [<words>]; ...", one "Sketch pick list
  // row <n> <id> [<words>] at x,y" a row (window pixels), "Sketch pick list
  // hover <id>", "Sketch pick list chose <id> [<words>]" and "Sketch pick
  // list closed: <why>". A press on a point (mitcad#3182) opens it when two
  // or more points lie there (a line's end held on a projected point),
  // listing the points first in their words ("Line end", "Point
  // (projected)"), then the curves; logged as "n items" then.
public:
  // A curve of this sketch in the pick list's words ("Line (projected)"),
  // also for the view's own pick list while the sketch is edited (a press
  // with Ctrl or Shift, a command's panel); empty for anything else.
  QString pickListWords(const SelectionItem& item) const;

private:
  void armPickList(const QPointF& position);
  void disarmPickList();
  void openPickList();
  void closePickList(const QString& why);
  void hoverPickListRow(int row);
  void choosePickListRow(int row, Qt::KeyboardModifiers modifiers);
  // The pick list's own events (true: taken) before the rest of
  // viewerEvent's: the moves and the release of the press that opened it.
  bool pickListEvent(QEvent* event);
  // Where `curve` was clicked (`position`, widget pixels), for clickPlace.
  void noteClickPlace(const QString& curve, const QPointF& position);
  QTimer* m_pickListTimer = nullptr;
  QPointer<PickList> m_pickList;
  QStringList m_pickListCurves; // the listed points (mitcad#3182) and curves, in the rows' order
  QPointF m_pickListPosition;
  bool m_pickListArmed = false;
  bool m_pickListHeld = false;

  // The Sketch Palette's symbol filter (mitcad#3239, GitHub
  // mitcad/Mitcad#1104): the constraint symbol types the overlay draws and
  // picks, by click and by window, and whether the projected points and
  // curves are drawn and picked, for this sketch edit only (each edit starts
  // without it). Show constraints still hides every symbol; the filter
  // chooses among those it shows. Nothing of the sketch changes. Logged as
  // "Sketch symbol filter: on; hidden: equal, horizontal; projected
  // geometry hidden (3 curves and points)" or "Sketch symbol filter: off",
  // and the symbols drawn as "Sketch symbols drawn: fix 2, parallel 2"
  // (or "none") when they change.
public:
  const SymbolFilter& symbolFilter() const { return m_symbolFilter; }
  // The filter's types of the symbols the sketch has (the overlay's), in
  // their layout order.
  QStringList symbolTypes() const;
  // Applies the filter: of the `listed` types those in `shown` are drawn;
  // `projected`: the projected geometry is drawn.
  void applySymbolFilter(const QStringList& listed, const QStringList& shown, bool projected);
  // Turns it off, its choices kept for this edit.
  void clearSymbolFilter();
  bool projectedShown() const { return m_symbolFilter.showsProjected(); }

signals:
  // Whether the projected geometry is drawn changed: the main window shows
  // the sketch's entities again (MainWindow::showSketches).
  void projectedShownChanged();

private:
  void symbolFilterChanged(bool projectedBefore);
  // The "Sketch symbols drawn:" line, when it changes.
  void logSymbols();
  SymbolFilter m_symbolFilter;
  QString m_loggedSymbols;
};

// A sketch tool's prompt with the tail every one shows on the hint line
// (mitcad#5804): "… Esc ends the tool; Enter accepts typed values." The 2D
// tools' prompts (SketchController::hint while a tool runs) and the 3D
// sketch's (MainWindow) take it; an empty prompt stays empty, and one that
// ends with it already is not given it twice.
QString withToolKeys(const QString& prompt);

} // namespace sketch
} // namespace mitcad
