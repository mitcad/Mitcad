// SPDX-License-Identifier: MIT
#pragma once

#include <exception>
#include <functional>
#include <map>
#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QElapsedTimer>
#include <QHash>
#include <QJsonArray>
#include <QLineEdit>
#include <QList>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QStringList>
#include <QTimer>

#include <TopoDS_Shape.hxx>
#include <gp_Trsf.hxx>

#include "../OcctViewer.hpp"
#include "AutoOperationPolicy.hpp"
#include "Command.hpp"
#include "CommandPanel.hpp"
#include "EventFilterGuard.hpp"
#include "NoticeLevel.hpp"
#include "PreviewHold.hpp"
#include "SectionPreview.hpp"
#include "TextProfiles.hpp"
#include "UndoSteps.hpp"
#include "ValueFieldText.hpp"
#include "mitcad/geometry/item_origin.hpp"
#include "mitcad_bridge/lib.h"

class QMouseEvent;

namespace mitcad {

class CommandSession;
class ManipulatorOverlay;
class ParameterPicker;

// What a running command needs from the main window.
//
// The model computes on a worker thread (P7, docs/architecture.md): the
// calls that compute (commands, previews) run there as jobs and return when
// they are done, with a progress dialog whose Cancel rejects what they ran.
// Meanwhile nothing else may use the model: modelBusy() says so, and what
// comes from a timer or a queued signal then waits (whenIdle).
class CommandHost : public CommandContext {
public:
  struct AsyncResult {
    QJsonObject answer;
    QString error;
    bool cancelled = false;
    bool succeeded() const { return error.isEmpty() && !cancelled; }
  };
  using AsyncCompletion = std::function<void(const AsyncResult&)>;
  using InspectionTask = std::function<Inspection(const Document&)>;
  using InspectionCompletion = std::function<void(const Inspection&, const AsyncResult&)>;
  // Native presentation starts worker jobs and resumes on the UI thread.
  // Legacy hosts keep their existing synchronous command path.
  virtual bool asynchronousCommands() const { return false; }
  // Feature previews can run without blocking even when explicit commands
  // retain their synchronous progress/cancellation presentation.
  virtual bool asynchronousPreviews() const { return asynchronousCommands(); }
  virtual bool modelCommandAsync(const QJsonObject&, QObject*, AsyncCompletion) { return false; }
  virtual bool modelPreviewAsync(const QByteArray&, const QString&, QObject*, AsyncCompletion) { return false; }
  virtual bool modelInspectionAsync(const QString&, QObject*, InspectionTask, InspectionCompletion) { return false; }
  // A command that changes only the document's runtime state, never the
  // design (a hanging Flex item's step, flex.hang_step, mitcad#1713), on
  // the worker without anything shown around it; the completion on the UI
  // thread. False when it did not start (a job computes, the window is
  // read-only, the host computes in place): the caller runs it as a
  // command. Meanwhile modelBusy() is true, but any other job and the
  // model's reads wait for it (yieldModelJob) instead of being refused.
  virtual bool modelRuntimeCommandAsync(const QJsonObject&, QObject*, AsyncCompletion) { return false; }
  // Such a runtime command in flight is waited for now (its completion
  // queued); true when no job computes the model afterwards.
  virtual bool yieldModelJob() { return !modelBusy(); }
  // Calls wait for the model's idle point (whenIdle): what starts runtime
  // commands at a steady rate leaves that point to them first.
  virtual bool idleCallsWaiting() const { return false; }
  virtual void cancelModelJob() {}
  virtual OcctViewer& viewer() = 0;
  // Runs a model command as it is and returns its result; throws
  // rust::Error when the model rejects it, ComputationCancelled when it was
  // cancelled, ModelBusy while another job computes the model.
  virtual QJsonObject modelCommand(const QJsonObject& command) = 0;
  // Evaluates an add_feature or edit_feature command without committing it
  // (the bridge's preview; `name` is the command's for the progress); throws
  // as modelCommand does. The previewed bodies are then previewBodyShape's.
  virtual QJsonObject modelPreview(const QByteArray& command, const QString& name) = 0;
  // As modelPreview and modelPreviewAsync, the previewed bodies meshed for
  // display in the final tier at once instead of through the interactive
  // tier's stand-ins that a refinement replaces (mitcad#5492): an edit's
  // first preview, whose bodies the view would otherwise draw twice. A
  // host without the tiers previews as before.
  virtual QJsonObject modelFinalPreview(const QByteArray& command, const QString& name) {
    return modelPreview(command, name);
  }
  virtual bool modelFinalPreviewAsync(const QByteArray& request, const QString& name, QObject* context,
                                      AsyncCompletion completion) {
    return modelPreviewAsync(request, name, context, std::move(completion));
  }
  virtual void clearModelPreview() = 0;
  // A step of a command's start or end that a UI test can make fail
  // (fail-model-step): "start", "rolled-back", "panel" or "end".
  virtual void testStep(const QString& step) { Q_UNUSED(step); }
  // A body after the previewed command, or null; the previewed feature's
  // tool body, or null.
  virtual std::shared_ptr<geometry::Shape> previewBodyShape(const std::string& uid) const = 0;
  virtual std::shared_ptr<geometry::Shape> previewToolShape() const = 0;
  // What the previewed feature removes of a body (mitcad#6251): entry
  // `index` of its report's `removed_material`, in the coordinates of the
  // body's component, or null.
  virtual std::shared_ptr<geometry::Shape> previewRemovedShape(std::size_t) const { return nullptr; }
  // Meshes the bodies behind a preview's stand-ins in the view's final tier
  // (framework/DisplayMeshes, mitcad#635) in a job of their own that changes
  // nothing in the model; `done(true)` on the UI thread once they are
  // meshed (before it returns on a synchronous host). False when it did not
  // start.
  virtual bool refinePreviewDisplay(const std::vector<std::shared_ptr<geometry::Shape>>&, QObject*,
                                    std::function<void(bool)>) {
    return false;
  }
  // A job computes the model now (the caller waits for it in a nested event
  // loop): what a timer or a queued signal starts then must wait.
  bool modelBusy() const override = 0;
  // A job holds the model and does not give way to a read of it
  // (mitcad#6114): what reads the document from an event handler waits or
  // is refused then (InputTurn.hpp). Unlike modelBusy, false while only a
  // read in the background runs, which a read stops.
  virtual bool modelHeld() const { return modelBusy(); }
  // The job that computes the model now, by its log name; empty when none
  // does or the host does not say (for the log, mitcad#5649).
  virtual QString modelJobName() const { return QString(); }
  // Calls `call` once no job computes the model (soon when none does now),
  // unless `context` is gone by then.
  virtual void whenIdle(QObject* context, std::function<void()> call) = 0;
  // Runs a model command; shows the error and returns false when the model
  // rejects it (or the user cancelled its computation: lastCancelled()).
  virtual bool runCommand(const QJsonObject& command, QJsonObject* result = nullptr) = 0;
  // The same for a command that another one follows before the scene is
  // refreshed (mitcad#6624): its job reads nothing ahead for a refresh.
  virtual bool runCommandStep(const QJsonObject& command, QJsonObject* result = nullptr) {
    return runCommand(command, result);
  }
  // Whether a command waits set aside under the open one (mitcad#2769:
  // Measure opened over Extrude): what changes the design is not offered
  // then (mitcad#4708: Make Parameter…).
  virtual bool commandSetAside() const { return false; }
  // Whether the last command that failed was cancelled rather than
  // rejected: it changed nothing, and is no error to show.
  virtual bool lastCancelled() const = 0;
  // The words of the last command the model rejected (runCommand,
  // runCommands): a model command's panel shows them in its own message
  // area (mitcad#2285).
  virtual QString lastError() const { return QString(); }
  // Runs commands as one undo step named `label` and shows the result;
  // those before a rejected one are taken back.
  virtual bool runCommands(const QJsonArray& commands, const QString& label) = 0;
  // The same, with the model's answer to the last of them in `last`
  // (CommandDef::okThen, mitcad#7113); a host that keeps no answers leaves
  // it empty.
  virtual bool runCommandsAnswered(const QJsonArray& commands, const QString& label, QJsonObject& last) {
    last = QJsonObject();
    return runCommands(commands, label);
  }
  // Shows the model as it is at the marker.
  virtual void refreshScene() = 0;
  // An input became active (none: an empty filter): what it picks, for the
  // pick places the view logs. The origin's planes and axes stay as the
  // Origin folder's light bulb shows them (mitcad#1030).
  virtual void inputActivated(SelectFilter filter) = 0;
  // Construction planes, axes and points hidden in the view (not their
  // visibility in the design) while an input takes none of them
  // (InputDef::hidesConstruction, mitcad#394); false shows them as they
  // are again.
  virtual void setConstructionHidden(bool /*hidden*/) {}
  // Occurrences (paths from the root, with what is inside them) left out of
  // the view, not hidden in the design, while an inspection draws them
  // elsewhere (Inspection::hides, mitcad#4533); empty shows them again.
  virtual void setOccurrencesHidden(const QStringList& /*occurrences*/) {}
  // The occurrences where a motion has them (Inspection::pose, mitcad#7238),
  // in the view only: the `placements` ({"path", "transform"}) of the
  // `motion_pose` query or a preview; empty puts them back where the design
  // has them. Items picked and highlighted follow.
  virtual void showMotionPose(const QJsonArray& /*placements*/) {}
  virtual void showHint(const QString& message) = 0;
  // A warning on the status line once a command is done (mitcad#5983:
  // the joints Profile Frame's corners could not make), as a placing's.
  virtual void showWarning(const QString& message) { showHint(message); }
  // A message on the status line at its level (mitcad#1051; the main
  // window's DocumentHost::showStatus).
  virtual void showStatus(const QString& message, NoticeLevel level) = 0;
  // Bodies at the marker.
  virtual QStringList bodyUids() const = 0;
  // The bodies as the view shows them: placed by their occurrences.
  virtual std::vector<BodyDisplay> modelBodies() const = 0;
  // Section Analysis: the bodies shown cut by a plane (a plane reference),
  // or whole (null).
  virtual void showSection(const QJsonValue& plane) = 0;
  // A plane that a drag of the panel's handle moved (Section Analysis'
  // Distance arrow and Angle ring, mitcad#3662): as showSection, but while
  // the view's clips of an older plane of the drag are still being made,
  // they are left to finish and are shown, and the newest plane is cut
  // next, so that the drag shows completed frames; the panel's measurement
  // waits until the view has caught up. The default shows it as
  // showSection.
  virtual void showDraggedSection(const QJsonValue& plane) { showSection(plane); }
  // That drag's handle let go (mitcad#5028), before the panel's answer for
  // the plane dragged to comes (showSection): from here what still cuts a
  // plane the drag passed is not shown. The default does nothing.
  virtual void endSectionDrag() {}
  // The panel has no plane for where that handle was let go (mitcad#7137:
  // its answer failed, was cancelled, or waits while the panel is set
  // aside): the section stays, at the plane it has. The default does
  // nothing.
  virtual void keepDraggedSection() {}
  virtual QJsonValue section() const = 0;
  // Print Analysis (mitcad#620): what an inspection draws over the bodies
  // (Inspection::printOverlay), the panel's own while it is open; an empty
  // object draws nothing. Once the panel closes the view shows the
  // analysis shown in the document again.
  virtual void showPrintAnalysis(const QJsonObject& overlay) { Q_UNUSED(overlay); }
  // A query that may take long (Print Analysis' overhangs and walls on a
  // large mesh, mitcad#620) as a model job: on the model's worker, with the
  // progress and its Cancel (`stage` says what it does). Throws
  // ComputationCancelled when it is cancelled, and as queryObject does
  // otherwise. The default answers at once, as a query.
  virtual QJsonObject jobQuery(const QJsonObject& query, const QString& stage) {
    Q_UNUSED(stage);
    return queryObject(query);
  }
  // What Manufacturing Check knows so far (mitcad#7292: the answer of the
  // `manufacturing_check` query, a component's `status` also "checking" and
  // "canceled"), after each component it checked: its panel's list shows
  // it. The default does nothing.
  virtual void showManufacturingCheck(const QJsonObject& answer) { Q_UNUSED(answer); }
  // A measurement for an inspection's panel (Inspection::laterQuery),
  // answered once the view shows what the inspection showed (Section
  // Analysis' area and length, mitcad#438): `done` gets the query's answer,
  // or its error, on the UI thread, unless `context` is gone by then; a
  // newer request replaces one not answered yet. The default answers at
  // once, as a query.
  using Measured = std::function<void(const QJsonObject& answer, const QString& error)>;
  virtual void measureLater(const QJsonObject& query, QObject* context, Measured done) {
    Q_UNUSED(context);
    QJsonObject answer;
    QString error;
    try {
      answer = queryObject(query);
    } catch (const std::exception& failure) {
      error = QString::fromUtf8(failure.what());
    }
    done(answer, error);
  }
  // An inspection the panel shows now with a record for its history
  // (Inspection::record, Measure's history, mitcad#648), with the inputs
  // it measured.
  virtual void inspectionRecorded(const CommandDef& /*def*/, const CommandState& /*state*/,
                                  const Inspection& /*result*/) {}
  // Section Analysis or Hide Above Sketch over a feature preview
  // (mitcad#943, SectionPreview.hpp). The plane the view cuts the bodies
  // at now ({origin, normal}; null: whole).
  virtual QJsonValue sectionCutPlane() const { return QJsonValue(); }
  // The clips of a preview's bodies at that plane, started while the model
  // holds the preview, off the UI thread as the section's rounds (a newer
  // preview's clips supersede them); `ready` runs on the UI thread once the
  // returned cut has them, unless `context` is gone. Null while the view
  // shows the bodies whole.
  virtual std::shared_ptr<PreviewSection> sectionPreview(const std::vector<PreviewClipTarget>& /*targets*/,
                                                         QObject* /*context*/, std::function<void()> /*ready*/) {
    return nullptr;
  }
  // The section caps of the bodies drawn: a preview's (`preview`: with its
  // clips) or the bodies at the marker again.
  virtual void showSectionCapsOf(const std::vector<BodyDisplay>& /*bodies*/, bool /*preview*/) {}
  // Soon (not inside the running command's call): cancels the command and
  // opens feature `uid` for editing, its input `input` taking the keyboard
  // (P6: a command whose inputs ask for another feature's edit).
  virtual void editInstead(const QString& uid, const QString& input) = 0;
  // The sketch that sketch mode edits, empty outside sketch mode: its curves
  // and points keep their place where an input puts sketches behind the
  // bodies (InputDef::sketchesBehind, mitcad#869).
  virtual QString editedSketch() const { return QString(); }
  // The ids of that sketch's points, curves, dimensions, constraints and
  // texts as sketch mode shows them now, a 3D sketch's too, and whether it
  // shows one of that id (mitcad#6690: a sketch command tells what its
  // applied preview made from what the sketch had before it).
  virtual QSet<QString> editedSketchItems() const { return {}; }
  virtual bool editedSketchHas(const QString& /*id*/) const { return false; }
  // As bodyOccurrence (CommandContext), for a datum (a construction plane,
  // axis or point): the first occurrence of its feature's component, where
  // the view shows it; empty for the origin's planes, axes and point, which the view draws unplaced.
  virtual QString datumOccurrence(const QString& /*datum*/) const { return QString(); }
  // Where the view places a datum a Construct command makes (mitcad#1029):
  // the placement of the occurrence the view shows its component at, the
  // edited datum's (`datum`) or, for a new one (empty), the active
  // component's, as it shows the finished datum; the identity in the root.
  virtual gp_Trsf datumPlacement(const QString& /*datum*/) const { return gp_Trsf(); }
  // The selection filter context the running command's selections pick
  // through besides their inputs' own tests (mitcad#217: Project in sketch
  // mode; framework/SelectionScope.hpp), null when there is none. Shift
  // widens a click to its empty rows, never beyond what the input takes.
  virtual const SelectionScope* commandScope() const { return nullptr; }
  // Parameter names picked from the view into a value field (mitcad#250):
  // the sketches the view shows (not one sketch mode edits), each with the
  // placement of the occurrence that places it.
  struct ShownSketch {
    QString uid;
    gp_Trsf placement;
  };
  virtual std::vector<ShownSketch> shownSketches() const { return {}; }
  // For a loop over many items that changes no model (mitcad#679): while
  // the returned guard lives, itemShape may read each sketch once for all
  // of its curves and points. The default batches nothing.
  virtual std::shared_ptr<void> itemShapeBatch() const { return nullptr; }
  // A click is about to put `item` into the selection input `input` of a
  // command that makes a new feature (not an edit), before anything
  // previews it (mitcad#960): the host may ask whether to activate the
  // item's component (the Construct commands), or activate it without a
  // question (a feature that changes the picked body, mitcad#1634), and do
  // so with CommandSession::runActivation. The default does nothing.
  virtual void pickComing(const CommandDef& /*def*/, const InputDef& /*input*/, const SelectionItem& /*item*/) {}
  // Why a selection input does not take a picked origin plane, axis or
  // point, in words for the status bar; empty when it does (mitcad#3322):
  // another component's origin, picked from that component's Origin folder
  // in the Browser, which the model would read as the active component's
  // own. Asked after pickComing, which may have activated that component.
  // An input that takes another component's origin (`takesOtherOrigins`,
  // InputDef::takesOtherOrigins, mitcad#6000) refuses only an origin whose
  // occurrence is gone.
  virtual QString originRefusal(const SelectionItem& /*item*/, bool /*takesOtherOrigins*/) const {
    return QString();
  }
  // The picks of a new feature changed (mitcad#1634): the component the
  // panel offers to activate beside the model's refusal of another
  // component's body, as {"component": uid, "name", "drops": the picks
  // of other components it drops}; empty when it offers none. Read from
  // the document's structure only (no model query).
  virtual QJsonObject activationOffer(const CommandSession& /*session*/) const { return {}; }
  // The panel's Activate button was clicked, the model idle: the host
  // activates the offered component (CommandSession::runActivation) and
  // keeps only the picks in it (CommandSession::keepPicks).
  virtual void takeActivationOffer(CommandSession& /*session*/) {}
  // The places of a notice under the pointer (mitcad#1327,
  // docs/ui-conventions.md "Messages and severity"): painted in the view
  // as the selection preview is until they are cleared (empty places);
  // `source` says where the notice is shown (for the log). Faces, edges
  // and vertices are looked for first in `preview`, the bodies of the
  // command's preview shown, where a warning's made faces are.
  virtual void hoverNoticePlaces(const QString& /*source*/, const QJsonArray& /*places*/,
                                 const std::vector<BodyDisplay>& /*preview*/) {}
  // The view's highlights of the places hovered, for a command's own
  // highlights (CommandSession::updateHighlights adds them).
  virtual std::vector<HighlightDisplay> noticeHighlights() const { return {}; }
  // Isolates the items in the view as the Browser's Isolate does
  // (BrowserController::isolateItems; mitcad#5423: Interference's Isolate
  // under its rows), during a command outside its undo range; Unisolate
  // brings the rest back. False when there is nothing to isolate. The
  // default isolates nothing.
  virtual bool isolateFromCommand(const Selection& /*items*/) { return false; }
  // The constraints and dimensions (k5) that block a sketch command the
  // model refused for conflicting constraints (mitcad#1566,
  // sketch/SketchConflict.hpp): painted in the edited sketch while the
  // panel's message shows the refusal, in the hover's colour while the
  // pointer is over it (`hovered`); none clears them.
  virtual void sketchConflict(const QStringList& /*items*/, bool /*hovered*/) {}

  // A selection input's picks changed, after its reaction (onChange): the
  // window follows an input that shows its sketch (InputDef::showsSketch,
  // mitcad#5378: Extrude's Sketch). The default does nothing.
  virtual void picksChanged(const CommandSession& /*session*/) {}

  // A tutorial step that holds the panel's confirmation (mitcad#3862,
  // docs/tutorials.md "Holding OK"): asked by CommandSession::commit at
  // each OK, Enter, Shift-click on OK and the AppKit form's OK; true when
  // the host holds it back now (it reports the attempt itself). The session
  // then commits nothing, requests no later commit and keeps its inputs,
  // its preview and its Cancel.
  virtual bool commitHeld(const CommandSession& /*session*/) { return false; }

  // OK comes after the clicks made before it (mitcad#7012). settleClicks:
  // OK is pressed; the view's clicks no frame has picked yet are picked
  // now. Returns the number of the last click (OcctViewer::picked).
  // picksWaiting: a pick the view made has not reached the session yet (it
  // is queued, or a job holds it back); the host calls
  // CommandSession::picksTaken once none waits.
  virtual quint64 settleClicks() { return 0; }
  virtual bool picksWaiting() const { return false; }

  // Finds the image files of an appearance's texture as the view's bodies
  // get them (mitcad#5876): a path against the design's folder, an
  // embedded image from the model. A preview's faces that keep the look of
  // a body not shown (Combine's Keep Appearances) then draw its texture, as
  // the result does. The default finds none: those faces show its colour.
  virtual void resolveTextures(Appearance& /*appearance*/) const {}
};

// A feature command from start to OK or Cancel: its inputs' state and
// panel, the selections in the view, previews and the commit.
//
// Previews run at bounded intervals while inputs change and are cached by the
// definition, so going back to an earlier value shows its shapes at once;
// the model caches the results too, so OK does not compute them again.
// Previews compute without blocking input on the model's worker (P7).
// Numeric motion retains only the latest pending input; a useful older
// result may update geometry while its metadata waits for the latest one.
// Explicit commands retain their progress/cancellation presentation; OK
// cancelled leaves the panel open and the model as it was.
//
// Editing rolls the timeline back to just before the feature: the view
// then shows what the feature starts from, and the preview adds the edited
// definition there. OK takes the roll-back away and edits the feature, so
// the edit is one undo step.
//
// Inputs are named by their keys in the state: an input's id, or
// "<list>.<row>.<id>" for the inputs of a list's rows.
class CommandSession : public QObject {
  Q_OBJECT

public:
  CommandSession(const CommandDef& def, CommandHost& host, const QString& editUid = QString(),
                 QObject* parent = nullptr);
  ~CommandSession() override;

  // Fills the inputs (from the feature when editing, else from defaults and
  // the selection made before) and shows the panel's state. False when the
  // command cannot run, with the reason in `error`.
  bool start(const Selection& preselection, QString& error);
  // Native edit startup rolls the marker back without a nested event loop.
  void startAsync(const Selection& preselection, std::function<void(bool, const QString&)> completion);
  CommandPanel* createPanel(QWidget* parent);
  // Attaches a frontend once after start(). The presenter may be destroyed
  // before the session; destruction automatically detaches its callbacks.
  void setPresenter(CommandPresenter& presenter);
  const CommandState& state() const { return m_state; }
  // Draws the inputs' highlights again (with the notice places hovered,
  // CommandHost::noticeHighlights, mitcad#1327).
  void refreshHighlights() { updateHighlights(); }
  // Whether everything to pick was there when the panel opened: the
  // keyboard then goes to the first value, else the view keeps it.
  bool startsWithValues() const { return m_selectionsComplete; }
  // Whether the panel has ended (OK, Cancel or its end); the session may
  // still be the host's until the end is done.
  bool done() const { return m_done; }
  const CommandDef& def() const { return m_def; }
  // Repeat (mitcad#1686), before start: a new feature's panel starts from
  // these settings (the values, choices and checks of the command's last
  // OK), its selections empty. An edit ignores them.
  void setRepeatSettings(const PanelSettings& settings) { m_repeatSettings = settings; }
  // Opened by another command's OK (CommandDef::opensNext, mitcad#8108),
  // before start: a new feature's panel starts from this definition. An edit
  // ignores it.
  void setStartDefinition(const QJsonObject& definition) { m_startDefinition = definition; }
  // After an OK that kept an analysis: the command to open now; none after
  // any other end.
  const std::optional<CommandDef::Next>& opensNext() const { return m_opensNext; }
  // After a new feature's OK: its panel's settings, for a Repeat of the
  // command; none after Cancel or an edit.
  const std::optional<PanelSettings>& committedSettings() const { return m_committedSettings; }
  bool isEditing() const { return !m_editUid.isEmpty(); }
  // Before start: the session edits an analysis kept in the document (an
  // entry of the `analyses` query) instead of adding one (mitcad#41).
  void editAnalysis(const QJsonObject& analysis) { m_analysis = analysis; }
  // The name of the analysis it edits; empty when it adds one.
  QString analysisName() const { return m_analysis.value(QStringLiteral("name")).toString(); }
  // The value field a parameter name picked in the view goes into now
  // (mitcad#250): the field with the keyboard while the labels are wanted
  // for it (after a click into it or typing, not when the keyboard went
  // there by itself, not while a selection that takes more holds the
  // picks); empty when none takes a name. In sketch mode a click on a
  // dimension of the edited sketch inserts there (mitcad#5999,
  // insertPickedParameter: true when the name went in).
  QString parameterPickField() const;
  bool insertPickedParameter(const QString& name);
  // Whether the active input takes items of this kind.
  bool activeTakes(SelectKind kind) const;
  // Whether the active input takes this item: its kind, and its test (an
  // input that takes only Intersection Curves among features, mitcad#1417).
  bool activeAccepts(const SelectionItem& item) const;
  // What Alt (the whole body) or Alt+Shift (its component) picks in the view
  // now (mitcad#8142): the same where the active input takes such items; None
  // where it does not, in a sketch's command and in a command that reads Alt
  // itself (CommandDef::readsAlt), whose clicks stay as they are.
  WholePick wholePickOffered(WholePick whole) const;
  // Whether the active input also takes the edited sketch's axes
  // (InputDef::sketchAxes, mitcad#876).
  bool activeTakesSketchAxes() const;
  // Whether the active input picks points with the sketch's snaps
  // (InputDef::sketchSnaps, mitcad#1563).
  bool activeTakesSketchSnaps() const;
  // The command's handle in the sketch (CommandDef::sketchHandle,
  // mitcad#1563) as its inputs are now; none while it has none or the
  // panel is done.
  std::optional<SketchHandle> sketchHandle() const;
  // A drag of that handle set the value input `key` to `value` (mm), as a
  // drag of a handle in the view does.
  void handleDragged(const QString& key, double value) { manipulatorDragged(key, value); }
  // The command's own use of the pointer in the sketch
  // (CommandDef::sketchPointer, mitcad#2674): whether it takes it as its
  // inputs are now, an event given to it (Ignored while it does not), and
  // what sketch mode draws for it.
  bool takesSketchPointer() const;
  SketchPointerAnswer sketchPointerEvent(const SketchPointerEvent& event);
  std::vector<SketchGuide> sketchGuides() const;
  // For autosave (P8): the timeline marker the edit restores when it rolled
  // it back (else -1), and whether a sketch command's preview is applied to
  // the model now (its commands are taken back when the panel closes).
  int restoresMarker() const { return m_markerMoved ? m_originalMarker : -1; }
  bool previewApplied() const { return m_appliedDepth >= 0; }
  // Whether item `id` of sketch `sketch` is one a sketch command's applied
  // preview made (mitcad#6690): not in the sketch as it was before the
  // preview, gone when the preview is taken back. An item the preview only
  // changed is not. For ids the sketch shows; whether it has the id is not
  // looked up here.
  bool previewMade(const QString& sketch, const QString& id) const;
  // The status line says why a click on such an item (previewMade) gives
  // the command nothing (mitcad#6690; a dimension clicked for the value
  // field with the keyboard, mitcad#6714).
  void refuseSketchPreviewItem(const SelectionItem& item);
  // A sketch command's preview that changed the model taken back now, so
  // that what the panel reads of the model next is the design without it
  // (mitcad#2778: Edit Options' card asks the component's values as they
  // were before the card); the preview is applied again once the event
  // loop turns, with the inputs as they are then. Nothing while none is
  // applied, or in the asynchronous frontend.
  void takeBackPreviewForRead();

  // A pick in the view goes to the active selection input. `click` is the
  // view's number of the click (OcctViewer::picked; 0 for a pick from
  // elsewhere): a click that clickedAt took is not taken again.
  void picked(const Selection& items, Qt::KeyboardModifiers modifiers, bool window, quint64 click = 0);
  // `items` without those that an input of whole things takes as the same
  // thing as one before them (mitcad#7845: two features of one Build
  // operation clicked as one cell): a second one would take it out again.
  Selection wholeThingsOnce(const Selection& items) const;
  // Invert Selection (mitcad#2647) in the active selection input: it takes
  // everything `shown` gives of the kinds its picks have (none picked yet:
  // every kind it takes now) that it accepts and does not hold, up to its
  // most, and drops what it held. `shown` lists what the view shows of
  // given kinds (OcctViewer::shownItems, the main window's components).
  // False, changing nothing, when no selection input takes picks now.
  bool invertPicks(const std::function<Selection(SelectFilter)>& shown);
  // The host's selection filter context (CommandHost::commandScope)
  // changed: the active input picks through it as it is now (mitcad#217).
  void scopeChanged();
  // OK: adds or edits the feature; false (with the panel showing why) when
  // it cannot, or when its computation was cancelled.
  bool commit();
  // Shift + click on OK (CommandDef::okAgain, mitcad#2670): commit, and
  // once the new feature is added startsAgain() tells the host to open
  // the same command again; a plain commit for an edit or a command
  // without okAgain. An edit that offers a copy (CommandDef::editCopy,
  // mitcad#7314) goes on as a new one instead, nothing changed yet. False
  // as commit.
  bool commitAgain();
  // Whether a Shift + click on OK does more than a plain one: a new
  // feature's of a command with okAgain, and an edit's that offers a copy.
  bool takesOkAgain() const { return m_def.okAgain && (!isEditing() || m_def.copiesEdit(m_state)); }
  // The third button (CommandDef::okThen, mitcad#7113): commit, and what
  // the button adds once the model took it. False as commit, and in a
  // command without such a button. Only the panel's own button calls it.
  bool commitThen();
  // An agent did something in the window that may have changed the panel
  // (its inputs, its size, its page): a press of the third button that
  // waits for the model goes on as a plain OK, and a new one within the
  // next 500 ms only asks the user to look again (mitcad#7113): the button
  // may just have come under the pointer, over a text the user has not
  // read. Nothing in a command without such a button.
  void noteAgentChange();
  // The finished commit was commitAgain's: the host opens the command
  // again, as Repeat does (its settings, its picks empty).
  bool startsAgain() const { return m_startsAgain; }
  void cancel();
  // Ends without changing the model: the document goes (another is opened).
  void discard();
  // Puts the keyboard into a value input (by its key) of the panel.
  bool focusValue(const QString& key);
  // Puts the keyboard into the first value input as the panel opens
  // (startsWithValues): the session's own doing, so the parameter labels
  // wait until the user picks the field or types in it (mitcad#587).
  bool focusFirstValueOnOpen();
  // A choice made outside the panel (mitcad#418: BUILD's part picker), as
  // if chosen in it: its onChange runs and the preview follows; or the
  // text of a text or value input (mitcad#519: BUILD's Openings window;
  // mitcad#6169: Print Appearance's offered Depth), as if typed; or a
  // check, "true" or "false" (mitcad#4700: a saved setting the check
  // shows, changed elsewhere), as if clicked when it changes. False
  // when the command has no such input `key` or has ended.
  bool choose(const QString& key, const QString& value);
  // The model changed outside the inputs (mitcad#655: a window beside 3D
  // Print's panel, a note row's button): CommandDef::modelChanged, then the
  // panel shows the inputs again (choices and notes asked anew).
  void refreshInputs();
  // What the command's own rows show changed without the model changing
  // (mitcad#1121: Send to Slicer's bed plan done in the background): the
  // panel shows the inputs again and the highlights (CommandDef::marks)
  // are drawn again; CommandDef::modelChanged is not called.
  void showInputsAgain();
  // Finish the preview queued by a pick before posting the command's own
  // status, so the preview's default hint comes first.
  void runPendingPreview();
  // OK (or Enter) was pressed while a job computes the model or a pick made
  // before it still waits, and runs once the model is idle and has the
  // picks (commit).
  bool commitPending() const { return m_commitRequested && !m_done; }
  // The host's picks (CommandHost::picksWaiting) have all been taken or
  // dropped: an OK that waited for them goes on (mitcad#7012).
  void picksTaken();
  // A pick made in the view waits for the model's job (mitcad#7526): a
  // preview of an input previewed on its picks' pause
  // (InputDef::previewOnPause) is stopped for it, so that it is taken at
  // once. Not once OK was pressed, which waits for that preview.
  void pickWaits();
  // Whether an OK that waits was pressed before the click numbered `click`
  // (OcctViewer::picked; 0: made now): the pick is not the command's then.
  bool commitCameBefore(quint64 click) const;
  // The preview computed again with the inputs as they are, as after a
  // change (mitcad#1097: an Annotate panel's annotation follows the view's
  // direction, which its placement depends on).
  void previewAgain();
  // The panel's inputs shown or hidden again (InputDef::visible) after a
  // change outside them (mitcad#6923: a size chosen on Place Component's
  // card has threads to model, or has none).
  void refreshPanel();
  // Features a panel's button added at the marker, before the feature,
  // while the command runs (mitcad#1648: Flange's Edit Profile makes the
  // profile sketch on the wall): `count` of them, after the undo depth
  // `depth` (a negative count: so many of them were taken back). An edit's
  // roll-back and its way back move past them, and Cancel takes them back
  // with the command.
  void featuresInserted(int count, int depth);
  // The panel set aside while a sketch it uses is edited (mitcad#1648),
  // or while its motion is animated (mitcad#1790; `why` for the log):
  // its preview and handles go and nothing previews meanwhile; resume()
  // shows the inputs again and the preview (from the cache when nothing
  // changed, else computed anew).
  // `viewTaken`: another panel had the view meanwhile (mitcad#2769: Measure
  // opened over it, whose end reset the view's picks, highlights and
  // ghosts): the active input takes the view again as when activated.
  // While set aside a visibility change (runVisibility) only notes the
  // bodies shown; resume draws the preview again over them.
  void suspend(const QString& why = QStringLiteral("while a sketch is edited"));
  void resume(bool viewTaken = false);
  // resume() after the panel's Animate (mitcad#3568): the preview it draws
  // first is the pose the panel showed before the playback, back again, so
  // that View › Turntable turns on (OcctViewer::BodiesUpdate::PlaybackPose).
  void resumeAfterPlayback();
  bool suspended() const { return m_suspended; }
  // The value field whose value the preview shows now (CommandDef::
  // previewFocused, mitcad#5096): its key while it has the keyboard and
  // moves the preview, else empty. The panel's Animate stops when it
  // changes (MainWindow::animationFrame). focusedValue() is the key of the
  // value field the user gave the keyboard (or typed into), whether it
  // moves the preview or not (cheap: no build).
  QString previewFocus() const;
  const QString& focusedValue() const { return m_focusedValue; }
  // The design changed beside a panel that changes nothing in it
  // (CommandDef::changesNoDesign, mitcad#2281: a download or a dropped file
  // inserted while Measure is open; `why` for the log): the panel checks
  // its picks again (the inputs shown again, CommandDef::modelChanged, the
  // highlights on the bodies shown now) and computes its result again with
  // the new bodies.
  void designChangedBeside(const QString& why);
  // A light bulb of the browser while the panel is open (mitcad#295;
  // CommandSessionVisibility.cpp): runs the visibility commands as one undo
  // step `label` outside the command's undo range. An applied sketch
  // preview is taken back before and applied again after; what takes the
  // range back later (Cancel, OK of an edit, an asynchronous checkpoint
  // restored) runs the changes again, so they stay as the user set them and
  // never go into the command's own undo step. The inputs stay selected;
  // the preview is drawn again over the bodies shown now (computed again
  // only when a body shown now was changed by the command and its result
  // was not drawn). False when the model refuses them, or while an
  // asynchronous command computes.
  bool runVisibility(const QJsonArray& commands, const QString& label);
  // A visibility change run by the command set aside under this panel
  // (mitcad#2769: a light bulb or Isolate while Measure is open over
  // Extrude, which records it outside its own undo range): this panel's
  // picks and highlights follow the bodies shown now.
  void followVisibility();
  // The picked geometry's component activated from CommandHost::pickComing
  // (mitcad#960): run as a visibility change is, outside the command's undo
  // range (its own undo step, kept on Cancel), and every cached preview
  // dropped, since the same definition goes into another component now.
  bool runActivation(const QJsonArray& commands, const QString& label);
  // A feature that changes the bodies it picks, on another component's
  // body (mitcad#1634; CommandSessionVisibility.cpp). The picks of the
  // selection inputs `inputs` (InputDef ids, also of a list's rows, shown
  // or not), in the order of the inputs.
  Selection picksOf(const QStringList& inputs) const;
  // Whether the active input takes another component's origin and the
  // root's (InputDef::takesOtherOrigins, mitcad#6000); false without one.
  bool activeTakesOtherOrigins() const {
    const InputDef* input = activeInput();
    return input != nullptr && input->takesOtherOrigins;
  }
  // Whether the active input takes the 3D sketches' loops out of their
  // sketch planes (InputDef::spatialLoops, mitcad#7383); false without one.
  bool activeTakesSpatialLoops() const {
    const InputDef* input = activeInput();
    return input != nullptr && input->spatialLoops;
  }
  // Drops from those inputs every pick `keep` refuses; the panel and the
  // preview follow. Returns how many it dropped.
  int keepPicks(const QStringList& inputs, const std::function<bool(const SelectionItem&)>& keep);
  // The notice of the activation the command made, shown in the panel's
  // message as information, before the preview's own (okMessage), until
  // the panel closes; logged "Panel <command> notice: <text>".
  // An empty text takes the notice away (mitcad#1752: a part's linked
  // shaft's notice once another pick places it), logged "Panel <command>
  // notice cleared".
  void setActivationNotice(const QString& text);
  // An application panel's OK the model refused (mitcad#1713: Let It
  // Hang's kept shape): its words in the panel's message as an error, the
  // panel left open; logged "Panel <command> refused: <text>".
  void showRefusal(const QString& message);
  const QString& activationNotice() const { return m_activationNotice; }
  // A text of the inputs the panel does not show (a hidden input's), set
  // by the host while a pick comes (mitcad#1856: the component Joint goes
  // into, after the question CommandHost::pickComing asks): the pick that
  // follows computes the preview with it. Logged "Panel <command> <key>:
  // <text>" (`none` for an empty text) when it changes.
  void setHiddenText(const QString& key, const QString& text);
  // The component the panel offers to activate (CommandHost::activationOffer),
  // empty when none: also the `activate` of the script state (MCP ui_state).
  const QJsonObject& activationOffer() const { return m_activationOffer; }
  // Change Parameters while the panel is open (mitcad#564;
  // CommandSessionParameters.cpp): a command of the parameter table runs
  // as a light bulb's does, as its own undo step outside the command's
  // undo range (kept by Cancel, before the feature's step on OK). After a
  // change of values every value input is evaluated again (a rename first
  // goes into the expressions that use the old name), the selections are
  // resolved again and the preview is computed again; what the user typed
  // and picked stays. False when the model refused it (lastError()) or,
  // with `refusal` set, when the session cannot take it now.
  bool runParameter(const QJsonObject& command, QString& refusal);
  // The feature the session edits (its uid), empty for a new one.
  const QString& editUid() const { return m_editUid; }
  // The `edit_feature` command an edit previews `def` with: once the edit
  // rolled the marker back, with `through` the marker it was at, so that
  // the joints and rigid groups right after the feature hold in the
  // preview and an assembly does not come apart (mitcad#1860).
  QJsonObject editPreviewCommand(const QJsonObject& def) const;
  // An application command asks for a pick before it goes on (mitcad#857:
  // 3D Print's print bed face, from its `accept`): the panel shows its
  // inputs again, the selection input `key` (shown now, emptied) becomes
  // the active one, the status bar says `message` (logged "Panel <command>
  // asks: <message>"; the panel's grey message line is cleared: the
  // command's rows say it), OK waits for the pick (a required input is
  // empty) and the highlights (CommandDef::marks) are drawn again. False
  // when the command has ended or no such input is shown.
  bool ask(const QString& key, const QString& message);
  // A window beside the panel takes the view's picks (mitcad#1800:
  // Filament Change's To Object): the selection input `key`, which the
  // panel does not draw (InputDef::windowPick) and which must be shown now
  // (its `visible`), becomes the active one, as a click on a row's field
  // makes it; an empty key gives the picks back to the panel's first
  // selection still needed, else its first. False when the command has
  // ended or no such input is shown.
  bool pickInWindow(const QString& key);
  // The key of the selection input that takes the view's picks now; empty
  // when none does.
  const QString& activeSelection() const { return m_active; }
  // Esc while the panel is open: the command's own (CommandDef::escape),
  // true when it took it; else the window's Esc cancels.
  bool escape();
  // Backspace while the panel is open (CommandDef::backspace,
  // mitcad#1713): true when the command took it.
  bool backspace();
  // Undo while the panel is open (CommandDef::undo, mitcad#1713): true when
  // the command took it.
  bool undo();
  // A change of the inputs from beside the panel (mitcad#1713: a Flex item's
  // handles in the view during its edit session): `change` changes the
  // state as the command's own callbacks do and returns true when it did;
  // the panel, the highlights and the preview follow, as after Backspace.
  // `what` is for the log. Once the model is idle when it computes now.
  bool changeInputs(std::function<bool(CommandState&, const CommandContext&)> change, const QString& what);

  // Live MCP (mitcad#265, CommandSessionScript.cpp): an agent fills the
  // inputs by their keys through the panel's own actions, as typing,
  // choosing and checking would (a number or text for values and texts, a
  // choice's value, a boolean for checks and flips, an object for cut
  // targets); a selection input takes the items `read` makes of the JSON
  // array's entries. False with the reason when a key or value does not
  // fit; the inputs before it stay set.
  using ItemReader = std::function<std::optional<SelectionItem>(const QJsonValue&, QString&)>;
  bool scriptInputs(const QJsonObject& inputs, const ItemReader& read, QString& error);
  // A preview waits or computes (Inspection::waits too), or OK or Cancel is
  // under way.
  bool scriptBusy() const;
  // How often OK applied a command that repeats (CommandDef::repeats,
  // BUILD's Place): its panel stays open after each.
  int appliedCount() const { return m_applied; }
  // The inputs as they are, whether OK can run (`ready`, else `message`),
  // the last preview's outcome and the panel's messages (shownState).
  QJsonObject scriptState();
  // The panel's inputs as a tutorial page reads them (mitcad#3862,
  // docs/tutorials.md "The open panel"): {"command": id, "inputs": {key:
  // value}} of the inputs the panel shows now, from the same inputs as
  // scriptState: a value as its quantity ("30 mm" in mm, "45 deg" in
  // degrees, a plain number; null while it does not evaluate), a choice by
  // its id when the command's own list of choices has it, a check or flip
  // as true or false, a selection as how many it holds. No text input, no
  // expression, no names of picks, no list of choices made from the design
  // or files.
  QJsonObject tutorialState() const;
  // What the panel shows of its OK and of the whole panel, in global
  // coordinates (a tutorial step's OK target, mitcad#3862;
  // CommandPresenter::okShownRect, shownRect).
  QRect okShownRect() const { return m_presenter != nullptr ? m_presenter->okShownRect() : QRect(); }
  QRect panelShownRect() const { return m_presenter != nullptr ? m_presenter->shownRect() : QRect(); }
  // Where a click on an input lands in the host window (live MCP's
  // ui_click, mitcad#1735; CommandPresenter::inputPlace); none without a
  // frontend that tells.
  std::optional<QPoint> inputPlace(const QString& key) const {
    return m_presenter != nullptr ? m_presenter->inputPlace(key) : std::nullopt;
  }
  // What the panel shows of an input's control, in global coordinates, and
  // the page scrolled to show it (a tutorial step's target, mitcad#3801;
  // CommandPresenter::inputShownRect, revealInputInView).
  QRect inputShownRect(const QString& key) const {
    return m_presenter != nullptr ? m_presenter->inputShownRect(key) : QRect();
  }
  bool revealInputInView(const QString& key) {
    return m_presenter != nullptr && m_presenter->revealInputInView(key);
  }
  // A measurement of the history shown again (mitcad#648,
  // CommandSessionScript.cpp): the choices as given, as if chosen, then
  // every selection input with the items given (emptied when it has none
  // given), as if picked; the inspection runs again. False when the
  // command has ended.
  bool restoreInputs(const QHash<QString, QString>& choices, const QHash<QString, Selection>& selections);

signals:
  void finished(bool committed);
  // A feature preview was drawn (mitcad#1713: a Flex item's handles beside
  // its edit session read the previewed route again).
  void previewShown();
  // The edit of the feature `uid` goes on as a new one (mitcad#7314,
  // CommandDef::editCopy): what the host shows for the edit's time ends.
  void editBecameNew(const QString& uid);
  // A failed cancellation leaves the session open for another attempt.
  // Successful cancellation can retain earlier applications of a repeating command.
  void cancelFinished(bool succeeded);

protected:
  // Tab steps a choice with a cycle (InputDef::tabCycle, mitcad#375).
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // An input as the panel shows it: one of the definition's, or an input
  // of a list's row.
  struct Slot {
    QString key;
    const InputDef* def = nullptr;
    QString list;
    int row = -1;
  };
  struct Preview {
    QJsonObject report;
    std::vector<BodyDisplay> bodies;
    TopoDS_Shape tool;
    std::shared_ptr<geometry::Shape> toolShape; // the tool drawn, as `tool` (mitcad#635)
    // A construction feature's datum where the view draws it, in the
    // design (mitcad#1029); empty for other features.
    QJsonObject datum;
    // An Intersection Curve's curve, `tool` drawn as its polyline where the
    // view draws the finished curve (mitcad#1496), for the log: "N point(s)
    // from (x, y, z) to (x, y, z)" in the design; empty for other features.
    QString curve;
    // The bodies shown now that the preview removes, where they are shown
    // (removedShownBodies): a consumed tool's occurrences (mitcad#561).
    std::vector<BodyDisplay> removed;
    // Where the tool is in the design (the report's tool_instances, the
    // shown ones), `tool` placed there (mitcad#636).
    std::vector<gp_Trsf> toolPlacements;
    // The basis of a provisional drag presentation (mitcad#636): the
    // inputs it was computed from, the structure generation then, and the
    // tool's mesh as an owned copy in the tool's own coordinates (for a
    // command with CommandDef::dragProxy).
    std::optional<CommandState> state;
    quint64 structure = 0;
    std::shared_ptr<const ProxyMesh> toolMesh;
    // What a cut removes (mitcad#6251, the report's `removed_material`):
    // each body's lost material in its component's coordinates, drawn red
    // where the preview shows one of `shown` (what is left of the body, or
    // the body when nothing is).
    struct Removed {
      std::shared_ptr<geometry::Shape> shape;
      std::vector<std::string> shown;
      std::optional<double> amount; // mm3, a surface body's mm2
      // The one occurrence it was machined in (mitcad#2131), else none; and
      // where that one was drawn, for a body the cut takes whole there.
      std::optional<std::string> occurrence;
      std::optional<TopLoc_Location> placement;
    };
    std::vector<Removed> removedMaterial;
    // A provisional motion's basis (mitcad#838, CommandDef::dragMotion):
    // the motion of the inputs it was computed from.
    std::optional<DragMotion> motion;
    // Shown cut by Section Analysis or Hide Above Sketch (mitcad#943): the
    // bodies drawn with the preview's shapes or placements
    // (previewBodyKey), and their clips at the plane; null while the view
    // shows the bodies whole.
    QSet<QString> previewed;
    std::shared_ptr<PreviewSection> section;
  };

  // Every input (shown only: those shown now) in the panel's order.
  QVector<Slot> slotsOf(bool shownOnly) const;
  // As above, of another state of the same inputs (rowsLeftOut).
  QVector<Slot> slotsOf(const CommandState& state, bool shownOnly) const;
  std::optional<Slot> slotOf(const QString& key) const;
  CommandState scopeOf(const Slot& slot) const;
  bool isShown(const Slot& slot) const;
  const InputDef* activeInput() const;
  QString selectionHint(QString hint) const;
  void activate(const QString& key);
  // What the view lets the input pick (with the host's selection filter
  // context, when it has one).
  void applyPickFilter(const InputDef* input);
  // The faces the input refuses in words, which hide what lies behind them
  // (InputDef::refusedFaceHides, mitcad#7314); after the pick filter.
  void applyRefusedFaces(const InputDef* input);
  // The sketch whose regions the view picks first under the cursor while
  // the active input takes picks (InputDef::profilesFirstOf, mitcad#5378),
  // as the state names it now; none without one.
  void applyProfilesFirstOf();
  // The picks of every selection input, before a reaction that may set some
  // (a choice's, a note's button); showPicksSet lists and highlights those it
  // set, and the window follows them (mitcad#7363, mitcad#8067: Extrude's
  // profiles left out and brought back). The user picked nothing: the input's
  // own onChange does not run.
  QVector<QPair<QString, Selection>> heldPicks() const;
  void showPicksSet(const QVector<QPair<QString, Selection>>& before);
  // What the active input takes now (InputDef::filterIn, mitcad#394), and
  // whether it takes an item now.
  SelectFilter activeKinds(const InputDef* input) const;
  bool acceptsNow(const InputDef* input, const SelectionItem& item) const;
  // Shows what it takes now: the origin's planes, construction geometry
  // hidden or not (InputDef::hidesConstruction), the pick places.
  void showActiveKinds(const InputDef* input);
  // After a change of the inputs: the active input takes what it takes
  // now.
  void followActiveKinds();
  SelectFilter m_activeFilter; // what the active input took when it was shown
  // The picks of all the selection inputs when the active input's pick
  // places were last shown: a test that depends on them (InputDef::testNow)
  // may take other items after a pick (mitcad#697: Place On's straight
  // edges once it has a face).
  QString pickedState() const;
  QString m_shownPickedState;
  void activateFirstNeeded();
  // Whether an edited feature's input that is picked again when its pick is
  // gone (InputDef::repicksWhenGone, mitcad#7366) holds such a pick.
  bool pickIsGone(const Slot& slot) const;
  // The input that takes the picks after a selection made before the
  // command (InputDef::activeAfterPreselection, mitcad#3168); empty: none.
  QString inputAfterPreselection() const;
  // The selection inputs that what was selected before the command filled.
  QSet<QString> m_preselectedInputs;
  void advanceIfFull();
  void selectionChanged(const QString& key);
  // The pair of selection inputs (first, second) that a Ctrl + click on
  // `clicked` chains now (CommandDef::ctrlClickChains, mitcad#5069), if
  // any.
  std::optional<std::pair<QString, QString>> chainOf(const SelectionItem& clicked) const;
  // A plain click on empty space (CommandDef::emptyClickClears,
  // mitcad#5069): every shown selection input emptied, the first one
  // taking the next click.
  void clearPicksOnEmptyClick();
  // Asks the host again what the panel offers to activate and shows its
  // button beside the message (mitcad#1634).
  void updateActivationOffer();
  QJsonObject m_activationOffer;
  QString m_activationNotice;
  void logSelection(const QString& key) const;
  // The selections' picks by name where their inputs list them
  // (InputDef::itemsText, mitcad#544), once the model is idle.
  void listItems();
  void evaluate(const QString& key);
  // The value inputs whose text the model could not be asked for, as a job
  // held it (mitcad#8158): no value, and no fault of the text. runPreview
  // asks again before it judges the values.
  QSet<QString> m_unanswered;
  bool evaluateUnanswered();
  // The lists edited one row at a time (CommandDef::editedRows, mitcad#7196)
  // after a choice or an action: when their rows or the current one changed
  // since `revision`, the inputs shown for the current row evaluated and
  // shown again, its picks listed. False when nothing changed.
  bool rowsEdited(int revision, bool all);
  // Whether an input shows the current row of such a list.
  bool showsEditedRow(const QString& key) const;
  void setDefaults(const InputDef& input, const QString& key);
  void setRowDefaults();
  // `pausing`: only the picks of an input previewed on their pause changed
  // (schedulePreviewOnPause).
  void inputsChanged(bool pausing = false);
  // A value of the input changed (typed: `typed`, also a step of the
  // field; else a handle's drag): taken once the model is idle, the
  // preview computing kept as useful work (mitcad#636), unless it was
  // typed and that preview has computed longer than kDropPreviewAfterMs
  // (mitcad#1788): then it is dropped, so that the new value is previewed
  // without waiting for the old one. A typed value that comes earlier
  // waits, and the preview is dropped once it has computed that long
  // (m_dropTimer, mitcad#5452): a preview that ends sooner is kept.
  void numericInputAction(const QString& key, std::function<void()> action, bool typed = false);
  // The preview computing dropped for a typed value (mitcad#1788).
  void dropSlowPreview();
  // m_dropTimer's end: drops the preview computing if a typed value
  // still waits for it and it has computed kDropPreviewAfterMs, else
  // waits for the rest of that time.
  void dropTimerEnded();
  void startDropTimer();
  void inputAction(std::function<void()> action, bool invalidatesPreview = true,
                   std::function<void()> rejected = {});
  void structuralInputAction(const QString& key, std::function<void()> action);
  void presenterDetached();
  bool asyncPresenterAvailable();
  void resumePendingCommit();
  bool inputsWaiting() const;
  void inputTaken();
  // At OK: whether it waits for clicks and inputs made before it.
  // `then`: the third button's press (mitcad#7113).
  bool commitWaitsForInputs(bool then);
  // `shapeOf` gives the shapes of the bodies the command made or changed
  // (by default the host's last preview: previewBodyShape).
  Preview previewFromReport(const QJsonObject& report,
                            const std::function<std::shared_ptr<geometry::Shape>(const std::string&)>& shapeOf = {});
  // `leftOutMessage` and `leftOutRows`: what the rows the preview leaves
  // out need and which they are (rowsLeftOut); empty for a preview of all
  // the inputs.
  void acceptFeaturePreview(const QByteArray& key, const Built& built, const Preview& preview, bool cache,
                            const QString& leftOutMessage = QString(), const QString& leftOutRows = QString());
  // CommandDef::previewSettled once the model is idle, while the preview
  // of `key` is the one shown or failed (mitcad#7196); empty for inputs that
  // make no definition.
  void tellPreviewSettled(const QByteArray& key, const QString& failure);
  // CommandDef::previewLooks: the preview's bodies as the command shows
  // them now, and the shown preview drawn again when that changed.
  void applyPreviewLooks(std::vector<BodyDisplay>& bodies);
  void followPreviewLooks();
  // A good preview's message: the command's note, then the report's warnings.
  QString okMessage(const QJsonObject& report);
  // The inputs' row notes (InputDef::rowNote) read again and shown; true
  // when one changed. `modelAutoOnly`: only the Auto values an application
  // panel reads from the model (InputDef::autoFromModel, mitcad#2792).
  bool refreshRowNotes(bool modelAutoOnly = false);
  // An application panel's Auto values from the model, while it is idle.
  void refreshModelAutoValues();
  // What the model says in the empty texts of a list's rows
  // (InputDef::placeholderText of its children, asked with the row's state).
  void refreshRowPlaceholders(const InputDef& list);
  // The worked-out values in a grid's empty fields (InputDef::gridRows).
  void refreshGridPlaceholders();
  // The lines of the folded sections' headings (InputDef::headingSummary,
  // mitcad#2691) read again and shown: when the command starts, when its
  // inputs change and with the row notes; not while the model computes.
  void refreshHeadingSummaries();
  // The value fields' marks (InputDef::markFor, mitcad#980) logged where
  // they changed: "Panel <command> <input> mark: <tooltip>", "... mark
  // cleared".
  void logMarks();
  void commandSequenceAsync(const QJsonArray& commands, CommandHost::AsyncCompletion completion,
                            int index = 0, std::function<bool()> aborted = {});
  void undoToDepthAsync(int depth, CommandHost::AsyncCompletion completion, int guard = -1);
  void restoreCheckpointAsync(CommandHost::AsyncCompletion completion);
  void rollForwardAsync(CommandHost::AsyncCompletion completion);
  void showSketchPreviewAsync(const Built& built);
  bool commitAsync(bool then);
  // One press of OK (`then`: of the third button, mitcad#7113). What the
  // button adds belongs to that press alone: passed on as an argument, kept
  // in m_okThen only while the press waits for the model (waitToCommit).
  bool commitPress(bool then);
  void waitToCommit(bool then);
  // CommandDef::okThen's `done` with the last of the commands that ran, for
  // the end of finish(): after the host's "Done.", which would replace a
  // message of it.
  void finishOkThen(const Built& built, const QJsonObject& answer);
  void recoverFailedCommit(const CommandHost::AsyncResult& result);
  void cancelAsync();
  void finishAsyncCancel();
  void updateManipulators();
  void manipulatorDragged(const QString& key, double value);
  // A drag of a handle began: the inputs as they are now, for
  // InputDef::onHandleDrag (mitcad#1747).
  void manipulatorDragStarted(const QString& key, int element);
  // A toggle in the view was clicked: its element's number goes in or out
  // of the text input (P9: a pattern's suppressed instances).
  void toggleElement(const QString& key, int element, Qt::KeyboardModifiers modifiers);
  void schedulePreview(int delay = 150);
  // InputDef::previewOnPause (mitcad#7526): the preview once no more picks
  // come for a while, each pick starting the wait again. One on its way for
  // another input stays: it has these picks too.
  void schedulePreviewOnPause();
  // Whether the picks `key` has now are previewed on their pause: more than
  // one, or a preview was shown already. The first one is previewed as any
  // change is.
  bool previewsOnPause(const QString& key) const;
  // `timed`: from the preview timer, which waits behind calls waiting for
  // the model's idle point too (idleCallsWaiting, mitcad#2189).
  void runPreview(bool timed = false);
  bool previewReady(QString& message, bool& error) const;
  bool previewReady(const CommandState& state, QString& message, bool& error) const;
  // What the active input asks for, in the status line's words: the
  // input's own (InputDef::missingText), else "<command>: select <Row>."
  // with the row's label as the panel shows it (mitcad#5568).
  QString inputPrompt(const InputDef* input) const;
  // The input's own words (InputDef::missingText), empty without them.
  QString inputRequest(const InputDef* input) const;
  // The rows a preview leaves out (InputDef::previewCompleteRows,
  // mitcad#1813): the inputs without the rows that wait for a pick, what
  // those rows need (the panel's hint) and which they are ("rows row 2");
  // none when no row waits, when a list would be left without its rows or
  // when the rest is not ready either.
  struct RowsLeftOut {
    CommandState state;
    QString message;
    QString rows;
  };
  std::optional<RowsLeftOut> rowsLeftOut() const;
  void showPreview(const Preview& preview, const QString& operation);
  // A cut's preview (mitcad#6251, CommandSessionCut.cpp): whether this
  // command's preview with `operation` is one (Operation: Cut, or
  // CommandDef::cutPreview), so that its request asks for the material
  // removed; that material read from the previewed model; and how it is
  // drawn: red where the bodies it cuts lose it, the whole tool a neutral
  // outline.
  bool showsCut(const QString& operation) const;
  std::vector<Preview::Removed> removedMaterialOf(const QJsonObject& report,
                                                  const std::vector<BodyDisplay>& displays) const;
  void showCut(const Preview& preview);
  void clearCut();
  void logRemovedMaterial(const QString& removed);
  // Section Analysis or Hide Above Sketch over a preview (mitcad#943):
  // the clips of its bodies `targets` started, each showing until they are
  // ready the last clip drawn of it, else what it showed before the
  // preview (`before`); the preview's bodies as drawn at the cut
  // (`clipped`: with its ready clips); whether its clips cover the bodies
  // it draws with its shapes (a preview drawn again over other bodies
  // shown).
  void startPreviewSection(Preview& preview, const std::vector<PreviewClipTarget>& targets,
                           const QHash<QString, SectionedShape>& before);
  std::vector<BodyDisplay> sectionedBodies(const Preview& preview, bool& clipped);
  bool sectionCovers(const Preview& preview) const;
  // A preview's clips are ready: the preview drawn again with them while
  // it is the one shown.
  void previewSectionReady(const std::shared_ptr<PreviewSection>& cut);
  // The last clip drawn of each body in this command's previews (by
  // previewBodyKey): what it shows while a newer preview's clips are made.
  QHash<QString, SectionedShape> m_lastClips;
  // The tool overlays the preview draws while an input of consumed tools
  // is active (InputDef::toolOverlays, mitcad#561): each occurrence of a
  // picked body the preview removes where it is not picked itself.
  std::vector<BodyDisplay> toolOverlays(const Preview& preview, const QString& operation) const;
  // The shown preview again when the active input starts or stops drawing
  // tool overlays.
  void followToolOverlays();
  // The preview's computation was cancelled (P7): nothing is shown, and OK
  // computes the command itself; a change of an input previews again.
  void showCancelledPreview(const QByteArray& key);
  void runInspection();
  void acceptInspection(const Inspection& result);
  // The inspection's model job was cancelled (its progress Cancel; the
  // window's own job, mitcad#2577, or the native window's): no result, and
  // a change of an input inspects again.
  void showCancelledInspection();
  // The occurrences the view leaves out for the inspection's preview
  // (Inspection::hides, mitcad#4533): set with its ghost, empty when the
  // ghost goes (no answer, an error, OK, Cancel, the panel's end); kept
  // in m_previewHides so that a refused OK can put them back.
  // `unhighlighted`: occurrences left in sight whose picks are not
  // highlighted (Inspection::unhighlighted).
  void setPreviewHides(const QStringList& occurrences, const QStringList& unhighlighted = {});
  // Where the view shows the occurrences for the inspection
  // (Inspection::pose, mitcad#7238); empty puts them back.
  void setPreviewPose(const QJsonArray& placements);
  // The inspection's later measurement (Inspection::laterQuery, mitcad#438),
  // asked of the host; its answer updates the panel unless the inputs
  // changed or a newer one was asked for.
  void measureInspection(const Inspection& result);
  quint64 m_measurements = 0; // the latest measurement asked for
  void clearPreview();
  // Whether a preview that cannot be shown now leaves the last good one
  // drawn (mitcad#1860): while a value being typed is empty or no value
  // yet (`typing`), and for anything an edit's preview fails on or waits
  // for when the one drawn places occurrences, so that the view moves
  // nothing and an edit's rolled-back assembly is never drawn apart. A
  // feature's preview only (not a sketch command's or an application
  // panel's), once one is drawn.
  bool keepsDrawnPreview(bool typing) const;
  // Whether OK runs `build`'s model commands (CommandDef::modelCommand, or
  // CommandDef::modelCommandWhen for the inputs as they are now).
  bool runsModelCommands() const;
  // A model command's preview (CommandDef::previewModelCommands,
  // mitcad#4606): `built`'s commands applied, the bodies they make kept and
  // the commands taken back at once, those bodies drawn as a new body's
  // preview over the design. Empty when shown, else the model's refusal in
  // words. The same commands again are not applied twice.
  QString showModelCommandPreview(const Built& built);
  void updateHighlights();
  // The occurrences the inputs' items name as ghosts (InputDef::ghosts),
  // those of the active input left out, to the view (mitcad#147).
  void updateGhosts();
  bool isReferable(const SelectionItem& item) const;
  // What an item picked in the view names on the bodies before the
  // previewed feature (mitcad#1458, CommandSessionPreviewPicks.cpp): the
  // item itself, or the face, edge or vertex of the body before that a
  // face, edge or vertex the preview changed comes from (a foot edge the
  // preview's roundings split); none for an item the preview made (a
  // fillet's rounding) or one whose origin cannot be told.
  std::optional<SelectionItem> referable(const SelectionItem& item) const;
  // Why the preview's own item is not taken, for the status line (it says
  // that Ctrl held shows the part's own items; of a sketch command's
  // preview, that OK makes the item); empty for an item taken or not the
  // preview's.
  QString previewRefusal(const SelectionItem& item) const;
  // Whether the item is a curve, point or dimension that a sketch command's
  // applied preview made (previewMade) and the sketch shows (mitcad#6690):
  // no input takes it, as the next preview takes it back.
  bool ofSketchPreview(const SelectionItem& item) const;
  // Why it is not taken, in words.
  QString sketchPreviewRefusal(SelectKind kind) const;
  // Keeps what the edited sketch has, just before a sketch command's
  // preview is applied to it (previewMade).
  void noteSketchBeforePreview();
  // The shape the view draws for the item's body in the shown preview when
  // the preview changes that body; null otherwise (no preview shown, Ctrl
  // holding it hidden, a body the preview leaves as it is).
  std::shared_ptr<geometry::Shape> previewedShape(const SelectionItem& item) const;
  // item_origin of an item of a body the shown preview changes, worked out
  // once per preview: the pick filter asks it for every item it is
  // offered, again on each pass (mitcad#1464).
  geometry::ItemOrigin previewOrigin(const SelectionItem& item, char kind,
                                     const std::shared_ptr<geometry::Shape>& before,
                                     const std::shared_ptr<geometry::Shape>& after) const;
  // previewOrigin's results by body (owner, occurrence), each for the
  // shapes before and after it was worked out for.
  struct PreviewOrigins {
    std::weak_ptr<geometry::Shape> before;
    std::weak_ptr<geometry::Shape> after;
    std::map<std::pair<char, std::string>, geometry::ItemOrigin> items;
  };
  mutable std::map<std::pair<QString, QString>, PreviewOrigins> m_previewOrigins;
  // Names the region a profile item means now (the model's `profile`
  // query), each item asked once per resolver: selection inputs keep a
  // region once however its key or occurrence is given (mitcad#199).
  ItemResolver resolver() const;
  // The letters of a text that a selection input holds completely, as the
  // text (InputDef::wholeTexts, mitcad#7368): whether `slot`'s input takes
  // them so now, the texts of a sketch, and the step itself after a change
  // of the picks `before` (withWholeTexts).
  bool takesWholeTexts(const Slot& slot) const;
  TextProfilesOf textsOf() const;
  void takeWholeTexts(const QString& key, const Selection& before);
  // A click that the active input passes to another one (InputDef::routed,
  // mitcad#8068; CommandSessionPicks.cpp): the input that gets the item, none
  // when it is no such item now; the click itself, true when it was one; and
  // the click taken back when the first preview with it failed, the model's
  // reason in the status bar, true when it was.
  const InputDef* routedTo(const SelectionItem& item) const;
  bool takeRouted(const SelectionItem& item, quint64 click);
  bool takeBackRouted(const QJsonObject& report);
  // The tooltip of such an item under the pointer; false when there is none.
  bool showRoutedTip(const QPoint& at, const QPoint& global);
  // What sets the inputs back, until a preview with the click has worked, and
  // what the click was.
  std::function<bool(CommandState&)> m_routedBack;
  QString m_routedKey;
  SelectionItem m_routedItem;
  // Why the last such click was taken back, kept in the status bar over the
  // hints of the preview that follows, until the inputs change.
  QString m_routedRefusal;
  // The status bar's hint of a preview, or that reason in its place.
  void showPreviewHint(const QString& hint);
  // The selections filled from elsewhere than clicks (the definition
  // edited, the selection before the command, `init`) in their canonical
  // form: profiles without an occurrence placed where the view shows them
  // (one given stays, mitcad#3553), each region once.
  void canonicalizeSelections();
  // start's own work, and what takes a start that failed back.
  bool startInputs(const Selection& preselection, QString& error);
  void takeBackStart();
  void finish(bool committed);
  void keepSettings(bool committed); // finish's parts, each run though another failed
  void leaveView();
  // False when the roll-back stays (its computation was cancelled).
  // `stepFollows`: another command runs before the scene is refreshed.
  bool rollForward(bool stepFollows = false);
  // Cancel's undo of what featuresInserted recorded (mitcad#1648).
  void takeBackInserted();
  // OK of an inspection that keeps an analysis in the document: adds it,
  // or changes the one edited; false when the model refuses it.
  bool keepAnalysis();
  // OK of an application command (CommandDef::accept, mitcad#234): does
  // its work; false (the panel stays) when it could not.
  bool acceptCommand();
  // OK of a command with its own model commands (CommandDef::apply,
  // mitcad#375): runs them; one that repeats stays open for the next,
  // another closes. False (the panel stays) when the model refused.
  bool applyCommand();
  // The panel of an `apply` command kept for the next one, its inputs as
  // they are: the last one's preview taken away, the first pick still
  // needed active.
  void startNext();
  // A Shift + click on OK in an edit that offers a copy (CommandDef::
  // editCopy, mitcad#7314): the edit ends with the design as it is, and
  // the session goes on as a new one with the inputs `begin` left.
  bool copyEdited();
  // The added or edited feature `uid` suppressed as CommandDef::
  // suppressInput is checked (mitcad#2293), merged into the undo step that
  // starts at `depth`.
  void followSuppressInput(const QString& uid, int depth);
  // CommandDef::alsoOnOk's commands, merged into the same step (mitcad#7196).
  void runAlsoOnOk(int depth);
  // The commit under way is commitAgain's (mitcad#2670): cleared by a
  // plain OK, a refusal, a failed commit and Cancel; m_startsAgain is set
  // when it finished with the feature added.
  bool m_okAgain = false;
  bool m_startsAgain = false;
  // A batch's further features (Built::more, mitcad#2670) added after the
  // first, which was added at undo depth `depth`: one undo step with it,
  // or, when one is refused, the batch taken back (false).
  bool addFurther(const Built& built, int depth);
  // Whether a choice with a Tab cycle is shown (the filter is installed
  // only for such commands) and steps it, or the active selection with
  // InputDef::tabPicks picks its next item (mitcad#857); false when there
  // is none. `inView`: the 3D view itself has the keyboard, which a choice
  // with InputDef::tabInView asks for; `repeated`: the key is held down,
  // which steps such a choice no further.
  bool cycleChoice(bool inView = false, bool repeated = false);
  // A plain key over the view reverses the check or flip whose
  // InputDef::viewKey it is (mitcad#3654); with `probe` only says whether
  // one would. False when none takes it. `byPosition`: `key` is the Latin
  // key at the place of a non-Latin layout's key (mitcad#5001), said in
  // the log.
  bool reverseByKey(int key, bool probe, bool byPosition = false);
  int m_applied = 0; // OKs of a command that repeats
  // Picks applied at once (CommandDef::appliesEachPick, mitcad#3836): each
  // pick in the input's order with the answers of the commands it ran.
  // applyPicks runs the new picks of selection input `key` and takes back
  // those no longer in it; each counts in m_applied.
  // `depth` the undo depth before its commands ran, `after` after them
  // (mitcad#5278: a double click's loop joins its first click's step).
  // `sketch` the sketch its commands added to (their "sketch"), whose
  // entities in `answers` the hover of its list row highlights
  // (mitcad#5437, appliedPickHighlights).
  struct AppliedPick {
    SelectionItem item;
    QJsonArray answers;
    int depth = -1;
    int after = -1;
    QString sketch = QString();
  };
  QVector<AppliedPick> m_appliedPicks;
  bool m_applyingPicks = false;
  void applyPicks(const QString& key);
  // A double click's picks (InputDef::doubleClickPicks, mitcad#5278):
  // `clicked` the item both clicks were on, `items` what the second click
  // added, `words` their log words. Set by picked for applyPicks, which
  // applies them as one undo step with the first click's pick and logs
  // them as one line.
  struct PickBatch {
    SelectionItem clicked;
    Selection items;
    QString words;
  };
  std::optional<PickBatch> m_pickBatch;
  // The item the last click in the view picked, which a double click's
  // second click must be on (InputDef::doubleClickPicks); none after a
  // window or a click on nothing.
  SelectionItem m_lastClickItem;
  // The box at the cursor of a value input with InputDef::cursorBox
  // (mitcad#375): made with the panel, moved with the mouse over the view,
  // its text in step with the input's (the report's "cursor" text while
  // the input has none of its own typed).
  void createCursorBox();
  void updateCursorBox();
  void moveCursorBox(const QPoint& at);
  // Which value input's box is at the cursor (the one whose handle was
  // dragged last, mitcad#444).
  void setCursorKey(const QString& key);
  QPointer<QLineEdit> m_cursorBox;
  // The pointer's last move or press was over the view, and it has not
  // left it since: what Backspace looks at besides the view's own
  // under-mouse state, which events posted to it (the Windows UI tests')
  // do not set (mitcad#1713).
  bool m_pointerOverView = false;
  QString m_cursorKey;
  QString m_loggedCursorBox;
  // A handle's value box clicked (Manipulator::valueBox, mitcad#656): a
  // field over the view at `at` (the view's coordinates) that edits value
  // input `key` as its panel field does; Enter or a click elsewhere keeps
  // what was typed, Esc puts the value back (`keep` false).
  //
  // The same field opens for a click on an arrow or a ring without a drag
  // (ManipulatorOverlay::handleClicked, mitcad#3828), `overBox` false: it
  // is placed beside the knob (ManipulatorOverlay::editorPlace). Either way
  // it is wide enough for an expression, takes the panel field's parameter
  // suggestions, fx list, name = value and Add User Parameter…
  // (ParameterField), and the panel's label of the value shows that it is
  // edited in the view (CommandPresenter::setInputEditedInView) until it
  // closes. A press in the 3D View outside it, not on a handle, keeps what
  // was typed and is taken by it (no pick); Enter and that press give the
  // panel's field the keyboard, as Esc does after putting the value back.
  // Its parameter list, Add User Parameter… and Edit Formula keep it open.
  void openValueBox(const QString& key, const QPoint& at, bool overBox = true);
  // `focusField`: the panel's field of the value takes the keyboard after
  // (Enter, Esc, a press in the view); not when the keyboard went to
  // another control.
  void closeValueBox(bool keep, bool focusField = false);
  // A press in the 3D View while the value box is open (mitcad#3828):
  // true when taken (the box closed or kept open while its text is no
  // value), false when it goes on to a handle.
  bool valueBoxViewPress(const QMouseEvent& press);
  EventFilterGuard m_valueBoxViewFilter{this};
  bool m_valueBoxSwallowRelease = false; // the press that closed it: its release too
  // A press on the open value editor's own arrow or ring (mitcad#4638,
  // GitHub #1523): the editor stays open while the press drags the handle
  // (its loss of the keyboard to the view does not close it), its text
  // follows the dragged value without textEdited, and it moves with the
  // handle (followHandle). After the release it has the keyboard with its
  // text selected (dragReleased); Enter keeps, Esc puts back the value from
  // before it opened. A click without a drag opens it again as before.
  bool m_valueBoxHeld = false;
  // The open value editor of input `key` placed again beside its knob as
  // it is drawn now, during its handle's drag (ManipulatorOverlay::
  // dragMoved; mitcad#4638).
  void followHandle(const QString& key);
  // When the handles are made again (a value typed or stepped moved the
  // knob): the open editor stays where it opened, under the pointer, unless
  // the knob now lies under it; then it follows the knob (followHandle), so
  // that the knob stays clear to be grabbed (mitcad#4638).
  void keepKnobClear();
  // Where the value editor `box` goes for a handle at `at` (the view's
  // coordinates; ManipulatorOverlay::editorPlace), inside the view.
  QPoint valueBoxPlace(const QWidget& box, const QPoint& at, bool overBox) const;
  // The panel's field of a handle released after a drag takes the keyboard
  // with its whole text selected (mitcad#3828, GitHub #1322): once the drag's
  // last value is in it (a value waiting for the model, numericInputAction,
  // first). Not when the keyboard went elsewhere meanwhile, another drag
  // began, the value box opened, or the field is hidden or disabled.
  void dragReleased(const QString& key);
  void handOffDragFocus();
  // Whether value input `key` has a field of its own that may take the
  // keyboard: shown (its conditions), enabled (its definition's
  // InputDef::enabled and the presenter's). The value editor opens and the
  // handoff goes only to such a field (mitcad#3828, mitcad#3917).
  bool fieldTakesKeyboard(const QString& key) const;
  // The first key typed into value input `key`'s panel field while the
  // panel or the session gave it the keyboard (mitcad#4142,
  // CommandPresenter::Actions::givenValueTyped): the value editor opens at
  // the input's arrow or ring shown in the 3D View (over its value box when
  // it shows one), `text` replacing its whole text. False, and nothing
  // opens, without such a handle, while the field cannot take the keyboard,
  // a drag is under way or a value editor is open.
  bool typeAtHandle(const QString& key, const QString& text);
  QString m_dragFocusKey;
  QPointer<QWidget> m_dragFocusFrom; // what had the keyboard at the release
  // Tab in the field (`back`: Shift+Tab): what was typed kept as Enter
  // keeps it, then the next field in the panel's own order
  // (CommandPresenter::tabStops, mitcad#5623): the editor at its value
  // box when its input has one shown in the view, else its panel field
  // with the keyboard, given (focusTabStop). Logged "Value box <command>
  // <Tab|Shift+Tab>: <key> -> <key> (its box in the view)" or "… (its
  // panel field)". A frontend without that order: the next value box
  // shown in the view.
  void stepValueBox(bool back);
  // Up, Down or the wheel in the field (mitcad#2327): its plain value
  // stepped by `by` in the unit it shows, as the panel's field steps
  // (ParameterField::stepText), logged with what stepped it (`how`).
  void stepBoxValue(double by, const QString& how);
  int m_valueBoxWheel = 0; // the wheel's turn not yet a step
  // The box's text evaluated (mitcad#1181): an error border while it is
  // not a value, as the panel's field shows it; Enter and Tab then keep
  // the box open (a refusal logged), Esc puts the value back.
  void markValueBox(bool invalid);
  bool valueBoxRefuses() const;
  QPointer<QLineEdit> m_valueBox;
  // The widget that had the keyboard as typing opened the value box
  // (typeAtHandle, mitcad#4142): its keys go on to the box until it closes.
  QPointer<QWidget> m_typedFrom;
  QString m_valueBoxKey;
  QString m_valueBoxBefore;
  bool m_valueBoxInvalid = false;
  // OK of a command that makes a component in a root with modelled bodies
  // (mitcad#171): asks whether the root's features move into a component
  // first. False when the user cancels; `done` when the move did the
  // command's work (Create Components from Bodies). A new feature whose
  // references moved goes into their component (m_addTo).
  bool askBeforeComponent(const Built& built, bool& done);
  QJsonObject addFeatureCommand(const Built& built) const;
  QJsonObject bodyVolumes() const;
  void logVolumes(const QJsonObject& before) const;
  void logCreatedParameters(const QJsonObject& result) const;
  // Sketch commands: applied for the preview, taken back on a change.
  // `keep`: applied and left so for OK, also with CommandDef::previewAsNew.
  // `built` is built against the sketch without a preview of the command
  // in it (mitcad#3146): runPreview takes the last one back first.
  void showSketchPreview(const Built& built, bool keep = false);
  // Undoes the applied preview. With asynchronous commands the undo
  // finishes later; `previewAfter` then runs the preview again, built
  // against the sketch as it was before the preview (mitcad#3146).
  void takeBackSketchPreview(bool previewAfter = false);
  // The name of the one undo step a sketch command's OK merges its
  // preview's steps into (CommandDef::undoLabel, else "<command> in
  // <sketch>").
  QString sketchStepLabel() const;
  int undoDepth() const;
  // The undo steps made since the depth was `start` (mitcad#6469).
  UndoSteps undoSteps(int start);
  // A preview's steps after `depth` taken back, a refusal shown to nobody.
  void takeBackPreviewSteps(int depth);

  const CommandDef& m_def;
  CommandHost& m_host;
  QString m_editUid;
  QString m_addTo; // the component a new feature goes into (mitcad#171)
  bool m_deferStartRollback = false;
  QJsonObject m_startRollback;
  bool m_markerMoved = false; // the edit rolled the marker back
  int m_markerPosition = 0;   // where the edited feature is
  int m_originalMarker = 0;   // where the marker was before
  // What a panel's button added before the feature (featuresInserted): the
  // undo depth before it (-1: nothing), and how many features.
  int m_insertedDepth = -1;
  int m_insertedCount = 0;
  bool m_suspended = false; // a sketch the command uses is edited (suspend)
  bool m_previewAfterPlayback = false; // resumeAfterPlayback: the next preview shown is a pose back (mitcad#3568)
  CommandState m_state;
  Selection m_previewHighlights;
  QPointer<CommandPanel> m_panel; // only the legacy Qt frontend
  CommandPresenter* m_presenter = nullptr;
  QPointer<ManipulatorOverlay> m_manipulators;
  QString m_active; // the key of the active selection input
  QSet<QString> m_shownSelections; // the selection inputs shown at the last change
  quint64 m_drawnInputColorRevision = 0; // the swatches used for the last highlights
  bool m_selectionsComplete = false;
  // Keyboard hand-over to the first value once the picks are done (mitcad#338).
  bool selectionsSatisfied() const;
  void moveKeyboardToValues();
  bool m_valueKeyboard = false; // a value field has the keyboard now
  bool m_valueTouched = false;  // the user put the keyboard in a field himself
  bool m_autoFocusing = false;  // the session itself is focusing a field
  bool m_openFocusPending = false; // the field focused on opening has not had the keyboard yet
  QTimer m_previewTimer;
  bool m_previewPauses = false; // it waits for the picks' pause (schedulePreviewOnPause)
  // The preview computing was stopped for a click that waits (pickWaits).
  bool m_previewGaveWay = false;
  // Once a preview is shown and no drag goes on, its display meshes are
  // made in the view's final tier (refinePreview, mitcad#635).
  QTimer m_refineTimer;
  void scheduleRefinement();
  void refinePreview();
  // Whether the preview shown has bodies drawn through stand-ins that a
  // refinement would replace (refinableShapes).
  bool previewRefinable() const;
  bool m_refining = false; // a refinement job runs
  // The preview of m_shownKey is computed, but a face of it took the display
  // meshing longer than a preview waits (facesLeftOut, mitcad#8169): the last
  // complete result stays drawn, with the busy mark, until the refinement has
  // the face or gives it up too.
  bool m_facesAwaited = false;
  void awaitFaces();
  void endFacesAwaited();
  // The refinement ended with the preview as it is: drawn, with its warning
  // where a face is still missing.
  void showAwaited(const Preview& preview);
  // A preview was shown in this session (showPreview): an edit's previews
  // until then are meshed in the final tier at once (mitcad#5492).
  bool m_previewShown = false;
  bool m_previewOk = false;
  // What the rows the shown preview leaves out need (mitcad#1813): its
  // hint, shown in place of the preview's message; empty when it shows
  // every row.
  QString m_rowsLeftOut;
  QJsonObject m_shownReport; // the report of the preview shown (toggles)
  QString m_loggedPreviewBodies; // the bodies the last preview logged (mitcad#266)
  QString m_loggedPreviewTool;   // where it drew its tool, as logged (mitcad#636)
  QString m_shownLooks;          // the name of the looks it was drawn with (mitcad#7196)
  QString m_loggedToolLook;      // how it drew its tool, as logged (mitcad#1743)
  QString m_loggedRemoved = QStringLiteral("none"); // what it drew as removed, as logged (mitcad#6251)
  QString m_loggedPreviewDatum = QStringLiteral("none"); // where it drew its datum, as logged (mitcad#1029)
  QString m_loggedPreviewCurve = QStringLiteral("none"); // the curve it drew, as logged (mitcad#1496)
  void logPreviewCurve(const QString& curve);
  QString m_loggedPreviewTones;  // the made bodies' tones, as logged (mitcad#2691)
  // The face looks of the bodies it changes, as logged (mitcad#5876).
  QString m_loggedPreviewFaceLooks = QStringLiteral("none");
  QString m_loggedExtendedTool;  // the box of the extended tool it drew, as logged (mitcad#712)
  // A part placed by its first pick is moved out from under the panels
  // floating over the view once its preview is drawn (mitcad#656).
  bool m_clearAfterPick = false;
  bool m_clearedOnce = false;
  // A previewAsNew command's first preview framed in the view.
  bool m_framedNew = false;
  // A model command's preview (showModelCommandPreview, mitcad#4606): the
  // commands last applied for it, their refusal (empty: shown), and
  // whether its bodies are drawn.
  QByteArray m_modelPreviewKey;
  QString m_modelPreviewRefusal;
  // Their answers' warnings in words (CommandDef::previewModelWarnings,
  // mitcad#5983).
  QStringList m_modelPreviewWarnings;
  bool m_modelPreviewDrawn = false;
  std::vector<BodyDisplay> m_modelPreviewBodies; // the bodies they made
  QString m_shownOperation; // the operation of the preview shown (its tool's look)
  bool m_toolOverlaysShown = false; // drawn with the active input's tool overlays (mitcad#561)
  bool m_failed = false; // the model could not compute the preview
  // The inspection shown only says what it waits for (Inspection::asks,
  // mitcad#2819): no failure, but OK stays off.
  bool m_inspectionAsks = false;
  // What the inspection shown is still waiting for (Inspection::waits,
  // mitcad#6519); empty: it is whole. Its end lets an OK pressed meanwhile
  // go on.
  QString m_inspectionWaits;
  void setInspectionWaits(const QString& what);
  QByteArray m_shownKey; // the command whose preview is shown
  QString m_shownNote;   // the command's note shown with it
  // The places of the shown preview's notices and its bodies, painted
  // while the pointer is over the panel's message (mitcad#1327).
  QJsonArray m_messagePlaces;
  std::vector<BodyDisplay> m_messageBodies;
  bool m_messageHovered = false;
  void hoverMessage(bool on);
  // The note row the pointer is over that paints what it is about, and its
  // items highlighted (InputNote::places and hover, mitcad#1643).
  QString m_hoveredNote;
  Selection m_noteHighlights;
  // `line`: of the row's table (InputNote::lineHover, mitcad#6149); -1:
  // the row as a whole.
  void hoverNote(const QString& key, bool on, int line = -1);
  // The row and line under the pointer while a job computes the model
  // (mitcad#8087): the latest only, its note asked once the model is idle.
  std::optional<std::pair<QString, int>> m_waitingNote;
  bool m_noteHoverWaits = false; // that call is queued
  // The pick of an input's list of picks the pointer is over, and its
  // input's key (mitcad#2064, GitHub mitcad/Mitcad#473): highlighted in the
  // hover's look over the input's colour while it is still picked; none
  // when the key is empty.
  QString m_hoveredPickKey;
  SelectionItem m_hoveredPick;
  QString m_loggedHoveredPick; // logged "<command> pick highlighted: <pick>"
  void hoverPick(const QString& key, int index);
  // What the hovered pick added to the sketch (mitcad#5437, GitHub
  // mitcad/Mitcad#1735) for a command that applies each pick at once
  // (CommandDef::appliesEachPick: Project, Intersect): the curves its
  // commands made or reused there (AppliedPick::answers' "entities" and
  // "reused"), or the points where it made no curve; drawn in the hover's
  // look beside the pick itself, which the projected geometry may lie
  // over. Empty for another command, or a pick not applied.
  Selection appliedPickHighlights() const;
  QString m_loggedAppliedPick; // logged "<command> pick in the sketch highlighted: <items>"
  // The selection field whose button the pointer is over (mitcad#4636,
  // GitHub mitcad/Mitcad#1520): its picks (InputDef::hoverPicks) drawn in
  // its colour over the other inputs' while it stays; empty: none.
  QString m_hoveredField;
  QString m_loggedHoveredField; // logged "<command> field <key> highlighted in <colour>: <picks>"
  // Logged "<command> picks added by the inputs highlighted: <input> <pick>; ..."
  // (InputDef::addedPicks, mitcad#5639).
  QString m_loggedAddedPicks;
  // Logged "<command> input picks highlighted: <input> <pick>; ..." and the
  // picks not found on their body (mitcad#5874).
  QString m_loggedInputPicks;
  void hoverField(const QString& key, bool on);
  // The row of a choice shown as rows the pointer is over, "<key>=<value>",
  // that paints what its option is about (InputDef::choicePlaces,
  // mitcad#1794); empty: none.
  QString m_hoveredChoice;
  void hoverChoice(const QString& key, const QString& value);
  // The places of the shown inspection's rows by the rows' keys ("Minimum
  // distance", "1 Radius" in the first pick's group; Inspection::Value::
  // places, mitcad#1979), and the row the pointer is over that paints
  // them; empty: none.
  QHash<QString, QJsonArray> m_resultPlaces;
  QString m_hoveredResult;
  // The row the pointer is over whose line or callout Measure's readout
  // draws hovered (mitcad#3551); empty: none.
  QString m_hoveredReadout;
  void hoverResult(const QString& key, bool on);
  // The shown inspection's rows that offer Make Parameter… by their keys
  // (Inspection::Value::parameter, mitcad#4708: Measure's values), kept
  // only while the command runs on its own (no command set aside under
  // it); and what choosing it does: the name asked for, then the
  // Measured Parameter added at the timeline marker, one undo step.
  QHash<QString, QJsonObject> m_resultParameters;
  void makeParameter(const QString& key);
  // The shown inspection's rows that are chosen by a click, by their keys
  // (Inspection::Value::emphasis and marks, mitcad#5423: Interference's
  // pairs), the row chosen (empty: none), and the buttons under the rows
  // (Inspection::actions: Isolate). The emphasis drawn is the hovered
  // row's, else the chosen row's (updateResultEmphasis); the chosen row's
  // marks are drawn as the selection is (updateHighlights).
  QHash<QString, TopoDS_Shape> m_resultEmphasis;
  QHash<QString, Selection> m_resultMarks;
  // The value input each of them sets and its text (Inspection::Value::sets,
  // mitcad#7238).
  QHash<QString, QPair<QString, QString>> m_resultSets;
  bool m_chosenRowLeft = false; // the new answer lets the chosen row go: its input was changed
  QString m_chosenResult;
  // All the rows chosen (mitcad#7242: Ctrl or Shift with the click), the
  // last one chosen m_chosenResult; and what the answer's row commands
  // (Inspection::rowCommands: Accept Overlap…) are given of each row.
  QStringList m_chosenResults;
  QHash<QString, QJsonObject> m_resultSubjects;
  void runRowCommand(const QString& id, const QStringList& keys);
  QString m_emphasizedResult; // the row whose emphasis the view draws now
  std::vector<Inspection::Action> m_resultActions;
  void chooseResult(const QString& key, bool beside = false);
  void runResultAction(int index);
  // An action's own model command (Inspection::Action::command,
  // mitcad#7238: Keep Position), an undo step the panel's Cancel leaves.
  void runResultCommand(const Inspection::Action& action);
  void updateResultEmphasis(bool again = false);
  // The panel's message without a preview report (a hint, an error, a
  // progress): the shown preview's places and bodies go with it
  // (mitcad#1609).
  void showPanelMessage(const QString& message, NoticeLevel level);
  // The constraints and dimensions that block the sketch command the model
  // refused, painted while the message shows it (mitcad#1566).
  QStringList m_sketchConflict;
  // A sketch command's refusal as the message shows it: a conflict's words
  // without the model's ids line, whose items are then painted; any other
  // text as it is, nothing painted.
  QString sketchProblem(const QString& error);
  void setSketchConflict(const QStringList& items);
  // The edited feature's profiles that were deleted from their sketch and
  // left out of the selection, and those sketches' names (mitcad#1264).
  int m_missingProfiles = 0;
  QString m_missingSketches;
  // The picks of the selection inputs that a failed preview's error names
  // and the model no longer has (mitcad#1780, CommandSessionPicks.cpp):
  // marked in the state (CommandState::missingItems) for the panel's chip
  // and list, and what the message says of them, each input by its label
  // ("A face of Faces is gone: pick it again"); empty when none is. It
  // reads the model: only while no job computes it.
  QString markMissingPicks(const QJsonObject& report);
  // The marks taken away, of one input or (empty key) of all: a good
  // preview, a change of the input's picks. True when there were some.
  bool clearMissingPicks(const QString& key = QString());
  // The picks of the selection inputs the errors and warnings of the shown
  // preview's notices (`report`'s) are about (mitcad#5895, GitHub
  // mitcad/Mitcad#1842, noticedPicks): marked in the state
  // (CommandState::pickNotices) for the panel's chip ("19 selected, 1 with
  // a warning") and list, each input's logged. Reads no model.
  void markNoticedPicks(const QJsonObject& report);
  // Those marks taken away, of one input or (empty key) of all: a change
  // of the input's picks. True when there were some.
  bool clearNoticedPicks(const QString& key = QString());
  QHash<QString, QString> m_rowNotes; // the row notes shown, by input key
  QHash<QString, QString> m_marks;    // the marks' tooltips logged, by input key
  QHash<QString, QString> m_valueHints; // the value hints logged, by input key (mitcad#994)
  bool m_previewCancelled = false; // ... or whose preview was cancelled
  QHash<QByteArray, Preview> m_cache;
  QList<QByteArray> m_cacheOrder;
  bool m_done = false;
  quint64 m_generation = 0;
  quint64 m_structureGeneration = 0;
  // One replaceable action per numeric field between structural barriers.
  // Actions evaluate expressions only after the document worker releases it.
  QHash<QString, std::shared_ptr<std::function<void()>>> m_pendingNumbers;
  // Every numeric action still waiting for idle, by field (also those a
  // structural barrier took out of m_pendingNumbers): a value taken at once
  // empties them (supersedePendingNumbers), so none puts an older value
  // back after it (mitcad#636). Not while one of them runs.
  QHash<QString, std::vector<std::shared_ptr<std::function<void()>>>> m_scheduledNumbers;
  bool m_drainingNumber = false;
  void supersedePendingNumbers(const QString& key);
  bool m_previewWaiting = false;
  // The busy mark shows while the panel's preview or input waits for the
  // model to finish another job (mitcad#2118); showWaitingMark and
  // endWaitingMark.
  bool m_waitingMark = false;
  void showWaitingMark();
  void endWaitingMark();
  bool m_asyncPending = false;
  // Since the feature preview computing now (m_asyncPending) started;
  // invalid while none computes (mitcad#1788).
  QElapsedTimer m_previewClock;
  // Ends when the preview computing reaches kDropPreviewAfterMs while a
  // typed value waits for it (mitcad#5452); made at its first use.
  QTimer* m_dropTimer = nullptr;
  // The inputs whose waiting value (m_pendingNumbers) was typed, not
  // dragged (mitcad#5452: only a typed value drops a preview).
  QSet<QString> m_typedNumbers;
  // A value's commit that waits for the model does nothing once its input
  // is typed into again (mitcad#6850).
  ValueCommits m_valueCommits;
  bool m_commitRequested = false;
  // The press that waits (m_commitRequested) was the third button's
  // (mitcad#7113): written with every request, taken when it runs.
  bool m_okThen = false;
  // What finish() calls last once committed (finishOkThen): of the press
  // that committed, dropped by the next press and by Cancel.
  std::function<void()> m_afterFinish;
  // Runs for a moment after an agent changed the panel (noteAgentChange).
  QTimer m_agentHold;
  // A requested commit waits for the model's idle point, or for its posted
  // turn (resumePendingCommit): one of each at a time.
  bool m_commitWaitsForIdle = false;
  bool m_commitResumePosted = false;
  // Clicks, inputs and OK in the order they were made (mitcad#7012): the
  // inputs that wait for the idle model (inputAction), those being taken
  // now (a pick, a click on the plane, one that waited), the last click
  // before the OK that waits, and that OK running after its wait.
  int m_inputsWaiting = 0;
  int m_takingInputs = 0;
  quint64 m_commitClick = 0;
  bool m_commitResuming = false;
  bool m_committing = false;
  bool m_cancelRequested = false;
  QJsonValue m_checkpoint;
  bool m_finalizing = false;
  QStringList m_previewHides; // setPreviewHides (mitcad#4533)
  QStringList m_previewUnhighlighted; // setPreviewHides (mitcad#4533)
  QJsonArray m_previewPose;   // setPreviewPose (mitcad#7238)
  QString m_loggedHiddenPicks; // the count last logged (inPreviewHide)
  int m_appliedDepth = -1; // undo depth before an applied sketch preview
  // The sketch that preview was applied to and what it had before
  // (noteSketchBeforePreview, mitcad#6690); empty outside sketch mode.
  QString m_previewSketch;
  QSet<QString> m_previewSketchHad;
  QJsonValue m_sectionBefore; // the section shown before an inspection
  QJsonObject m_analysis; // the analysis edited (mitcad#41), else empty

  // A panel's settings kept by size (mitcad#1298, CommandDef::settingsKey,
  // framework/RememberedValues.hpp). The panel's values (`kept`: as they
  // are kept, else as typed), choices and checks, of the inputs outside
  // lists.
  PanelSettings panelSettings(bool kept) const;
  // The inputs whose value, choice or check differs from where the panel
  // started.
  QSet<QString> changedSinceStart() const;
  // The size known now: when it is new and matches the kept settings', the
  // inputs not in `changed` start from them.
  void considerKeptSettings(const QSet<QString>& changed);
  // A value's text evaluated in the design for the input's kind; none when it
  // does not evaluate there; `references` (when given) whether it names
  // parameters.
  std::optional<double> evaluateHere(const QString& text, const InputDef& input, bool* references = nullptr);
  PanelSettings m_startSettings;           // where the panel started
  // A new feature's start() sets its first defaults: only then does a choice
  // take a remembered option (mitcad#1868), never in an edit, a resumed
  // panel or a row added later.
  bool m_seedingChoices = false;
  std::optional<PanelSizeKey> m_settingsKey; // the size the faces give now
  QString m_consideredKey;                 // the size last compared
  std::optional<QSet<QString>> m_changedBeforePick; // the changes before a pick's own reaction
  // Sets the inputs outside lists to `settings` in the inputs' order,
  // those in `changed` left (listed in `left`), what was set listed in
  // `restored`; `react` runs a set input's own reaction (onChange) as a
  // change in the panel does. `source` names the settings in the log.
  void restoreSettings(const PanelSettings& settings, const QSet<QString>& changed, bool react,
                       const QString& source, QStringList& restored, QStringList& left);
  // Repeat (mitcad#1686): the settings given by setRepeatSettings, once,
  // on a new feature's start.
  void applyRepeatSettings();
  std::optional<PanelSettings> m_repeatSettings;    // to start from (Repeat)
  QJsonObject m_startDefinition;                    // to start from (setStartDefinition)
  bool m_analysisKept = false;                      // OK added or changed the analysis
  std::optional<CommandDef::Next> m_opensNext;      // CommandDef::opensNext's, once ended
  std::optional<PanelSettings> m_committedSettings; // the last OK's (for Repeat)
  bool m_operationRepeated = false;                 // Repeat set an operation chosen by hand

  // Parameter names picked from the view (mitcad#250;
  // CommandSessionPicks.cpp): while a value field has the keyboard, the
  // visible sketches' dimensions and the earlier features' values are
  // labels in the view, and a click on one inserts its parameter's name
  // there. A click in the view takes the keyboard before the view sees it,
  // so the labels stay a moment after the field loses it, but not when
  // another control has it then (a click on a button of the panel); a press
  // where a handle takes it is never a label's. The keyboard a
  // field has only because it was given (the hand-over after the picks,
  // also when it arrives later with the panel's own window, or comes back
  // from a popup) is not the user's choice of the field (mitcad#6689,
  // CommandPresenter::keyboardGiven).
  void valueFocused(const QString& key, bool focused);
  void showParameterLabels();
  void hideParameterLabels();
  bool insertParameter(const QString& name);
  // Whether OK waits for a complete answer (CommandDef::okNeedsAnswer,
  // mitcad#7237): an input is missing, or the inspection fails or asks.
  bool answerMissing() const;
  // The active input is a selection of several items that takes more.
  bool activeTakesMore() const;
  // A selection that takes more picks became the active input, by its
  // button or otherwise (mitcad#4699): the labels go at once and show no
  // more while it takes the picks, until a click into a value field or
  // typing in one asks for them; the field stays their target.
  void holdParameterLabels();
  bool labelsHeld() const { return m_labelsHeld && activeTakesMore(); }
  void dropParameterPicker();
  bool m_labelsHeld = false;
  // A value field's tooltip when the feature owns its parameter, as a
  // sketch dimension's: "d3 = d1 / 2 → 20 mm (Sketch1 width)" (mitcad#250).
  void describeParameter(const QString& key, const QString& rename, const QString& text, const QString& shown);
  QString m_pickTarget;       // the value field that takes picked names
  bool m_pickFocused = false; // ... and has the keyboard now
  // The value field that has the keyboard, for CommandDef::previewFocused
  // (mitcad#5096): put there by the user (a click, Tab, a step button) or
  // typed into; empty while none is. setFocusedValue() previews again when
  // it changes; focusedPreview() is `def` as that field previews it (`def`
  // itself when it moves nothing).
  QString m_focusedValue;
  void setFocusedValue(const QString& key);
  QJsonObject focusedPreview(const QJsonObject& def) const;
  // The row of each list being edited (InputDef::handlesInEditedRow,
  // mitcad#4639): the row whose field last took the keyboard, or one just
  // added; editedRow() falls back to the last row when none is or it is
  // gone. setEditedRow() moves the handles there.
  QHash<QString, int> m_editedRows;
  int editedRow(const QString& list) const;
  void setEditedRow(const QString& list, int row);
  bool m_inserting = false;   // a name goes in now (the field takes the keyboard back)
  QPointer<ParameterPicker> m_picker;
  QHash<QString, QString> m_parameterComments; // by name, asked once
  // A value field whose own parameter has limits (mitcad#665): what they
  // make of the typed value, as the field's hint ("→ 300 mm ▲max") and in
  // its tooltip; empty when no limit takes effect.
  QString limitHint(const QString& key, const QString& text);
  QSet<QString> m_parametersWithLimits; // by name, asked with the comments

  // The hover of a tangent chain (mitcad#290; CommandSessionHover.cpp):
  // while the active input has one (InputDef::chainKinds) and its check is
  // on, the hover shows the rest of the chain of the edge or face under the
  // mouse. The chains of a body are asked once per command run (the
  // model's `tangent_chains` query) and looked up on each hover; a query
  // that fails leaves the hover on the one item.
  void hovered(const SelectionItem& item);
  void updateHoverChain();
  // An input of whole things (InputDef::wholeThings, mitcad#7845;
  // CommandSessionWholeThings.cpp): what a click on `item` takes shown
  // whole as the hover, none for an invalid item; the one given; the
  // hold-button list's things; a pick that takes nothing refused in words;
  // a pick's name and what it is drawn as.
  void showWholeThing(const InputDef& input, const SelectionItem& item);
  // The hover's color for the input that takes the picks: a lighter tone of
  // its own; the view's for whole things, whose picks are red (what a cut
  // removes), so that the thing pointed at is told from them.
  QColor activeHoverColor() const;
  void hoverWholeThing(const InputDef& input, const SelectionItem& thing);
  void listWholeThings(const InputDef* input);
  void refuseWholeThing(const InputDef& input, const SelectionItem& item);
  QStringList wordsOfPicks(const InputDef& input, const Selection& items) const;
  TopoDS_Shape shapeOfPick(const InputDef& input, const SelectionItem& item) const;
  TopoDS_Shape shapeOfItems(const Selection& items) const;
  // The same of a whole thing under the pointer, and the shapes of
  // Inspection::takesAway one by one (without those that have nothing to
  // draw), with each item logged for UI tests after `what`:
  // "Hover draws: feature F12 in O1; not drawn: feature F9", "Preview takes
  // away: component O4; feature F12 (mount joint); not drawn: none".
  TopoDS_Shape shapeLogged(const Selection& items, const QString& what) const;
  std::vector<std::pair<SelectionItem, TopoDS_Shape>> shapesLogged(const Selection& items, const QString& what) const;
  // The choice of the input that takes the picks (InputDef::takenWhile):
  // the shown input its option stands for, empty for none; the choice set
  // for an input activated otherwise.
  QString inputTakenNow() const;
  void chooseTaken(const InputDef& input);
  // The chain of the item (its names), or the item alone.
  QStringList hoverChain(const SelectionItem& item);
  SelectionItem m_hovered;
  bool m_hoverWaits = false; // taken again once the model is idle (mitcad#6114)
  // By "<body>/edges" or "<body>/faces": the chain of each member.
  QHash<QString, QHash<QString, QStringList>> m_chains;
  // The shown chain's shape (without the hovered item), by its item.
  QString m_chainKey;
  TopoDS_Shape m_chainShape;
  QString m_loggedHover; // the hover's last log line
  QString m_loggedMarks; // the command's marks as last logged (mitcad#857)
  // The inputs whose picks are not drawn while the command shows marks,
  // as last logged (mitcad#857 review: the green faces stand out).
  QString m_loggedUnmarked;
  QString m_loggedMovedPicks; // the picks drawn where the preview moves them (mitcad#1813)
  // The point under the mouse moved (CommandDef::hoverPreview, mitcad#417):
  // the command's preview again when the command says so.
  void hoverMoved(const SelectionItem& item);
  // The provisional marker of what a click on the item under the pointer
  // would give the active input (CommandDef::hoverMarker, mitcad#3467;
  // CommandSessionHover.cpp): asked again as the pointer moves over an item
  // the input takes, gone off it, off the view, on a refused item, when
  // another input takes the picks and once a click picks.
  void updateHoverMarker(const SelectionItem& item);
  void clearHoverMarker();
  std::optional<PreviewMarker> m_hoverMarker;
  SelectionItem m_hoverMarkerItem; // the item it is of
  // The item and the active input the marker was last asked for
  // (CommandDef::hoverMarkerByItem, mitcad#4350): not asked again while the
  // pointer stays on it.
  SelectionItem m_hoverAskedItem;
  QString m_hoverAskedInput;
  // The pick markers as last logged (CommandDef::pickMarkers), for UI tests.
  QString m_loggedPickMarkers;
  // The preview a move of the pointer asks for: the command's light one
  // (CommandDef::lightPreview, mitcad#1713) with the feature's own once
  // the pointer rests, else the feature's.
  void pointerPreview();
  // The light preview itself, now (CommandDef::lightPreview); and, for a
  // command whose light preview is of the pointer alone
  // (CommandDef::lightPreviewLive), the wait for the pointer's rest.
  void runLightPreview();
  // Such a command's pointer came to rest off the items, as far as the
  // command knows: the view picks once more what is under it (once per
  // move), for the hover may have gone with the shapes the preview replaced
  // (OcctViewer::pickHoverAgain, mitcad#6235).
  void askHoverAtRest();
  bool m_hoverAskedAtRest = false;
  QTimer m_lightRestTimer;
  // A live light preview is computed on the worker (mitcad#1952): its end,
  // and dropping it for what comes before it (a click, a value, OK).
  void lightPreviewDone(const CommandHost::AsyncResult& result);
  void dropLightPreview();
  bool m_lightPending = false;
  // The last item under the pointer while the model computed, and whether
  // it waits for the model to be idle (hoverMoved).
  SelectionItem m_hoverLater;
  bool m_hoverLaterWaits = false;
  // The mouse over the view and a click there, for a command's point on a
  // plane (CommandDef::cursorPlane, mitcad#1196; CommandSessionHover.cpp):
  // the last position (none: off the view) and whether a move waits for
  // the model to be idle.
  void pointerMoved(std::optional<QPointF> position);
  void clickedAt(const QPointF& position, Qt::KeyboardModifiers modifiers, quint64 click, const Selection& items);
  // The view's click taken last, by clickedAt or picked (its number): its
  // other report is then not taken again (mitcad#1713: a click while the
  // pointer's preview computed was taken twice, the second time as a click
  // on the node it had just placed, which ended the item).
  quint64 m_clickTaken = 0;
  std::optional<QPointF> m_pointer;
  bool m_pointerWaits = false;
  // A left drag the command takes on a plane of its own (CommandDef::
  // dragPlane, planeDragged; mitcad#3997; CommandSessionHover.cpp): the
  // view's press, moves and release (OcctViewer::PlaneDrag), the plane and
  // the press's point on it while the drag is held, the view it is hooked
  // into; and the command's lines over the view (CommandDef::viewZones),
  // drawn again without a preview.
  void hookPlaneDrag();
  bool planeDragPressed(const QPointF& position);
  void planeDragMoved(const QPointF& position);
  void planeDragReleased(const QPointF& position);
  void planeDragCancelled();
  void finishPlaneDrag(const gp_Pnt& from, const gp_Pnt& to);
  void updateViewZones();
  QPointer<OcctViewer> m_planeDragViewer;
  std::optional<gp_Ax3> m_planeDragPlane;
  std::optional<gp_Pnt> m_planeDragFrom;
  // A left drag the command takes over the items under the pointer
  // (CommandDef::itemDragged, mitcad#4145; CommandSessionHover.cpp), on the
  // same hook of the view: whether one is held, the item under each place.
  bool itemDragPressed(const QPointF& position);
  void itemDragMoved(const QPointF& position);
  void finishItemDrag(const SelectionItem& under);
  SelectionItem itemUnder(const QPointF& position);
  bool m_itemDragHeld = false;
  // The kinds a held item drag also picks (CommandDef::itemDragKinds,
  // mitcad#4413): asked at its first move; the view's filter widened to
  // them until the drag ends.
  void widenItemDrag();
  void narrowItemDrag();
  bool m_itemDragKindsAsked = false;
  bool m_itemDragWidened = false;

  // Visibility changes while the panel is open (mitcad#295;
  // CommandSessionVisibility.cpp), in their order, to run again where the
  // command's undo range is taken back.
  struct VisibilityChange {
    QJsonArray commands;
    QString label;
    bool parameter = false; // a parameter table's change (mitcad#564)
  };
  // A light bulb's change or a parameter table's (`parameter`) outside the
  // command's undo range; `refusal` (when given) gets why the session
  // could not run it now.
  // `busy`: what is said when a computation is in the way, in place of the
  // words about the visibility.
  bool runOutsideRange(const QJsonArray& commands, const QString& label, bool parameter, QString* refusal,
                       const QString& busy = QString());
  // After a parameter table's command (`done`: the model took it): the
  // values, selections and preview as runParameter says.
  void parametersChanged(const QJsonObject& command, bool done, bool sketchPreviewTakenBack);
  // The log lines of the changes kept where the range was taken back.
  void logKeptChanges() const;
  QVector<VisibilityChange> m_visibility;
  int m_startDepth = -1; // the undo depth before an edit's roll-back (synchronous)
  // The bodies the view shows ("F2.b0@O1"), read after a change; none read
  // before the first one: every body counts as shown.
  std::optional<QSet<QString>> m_shownBodies;
  // Whether an input's item is highlighted: not on a body hidden meanwhile.
  bool onShownBody(const SelectionItem& item) const;
  // Whether an input's item is on an occurrence the preview draws elsewhere
  // (m_previewHides, mitcad#4533): its highlight is left out with it, so
  // that the component's old place shows nothing.
  bool inPreviewHide(const SelectionItem& item) const;
  // After a change: the preview again (applied again for a sketch command,
  // else drawn again), the highlights and the active input's pick places.
  void visibilityChanged(bool sketchPreviewTakenBack);
  // The preview shown again from its cached result over the bodies shown
  // now; false when that needs a body's result the cache does not have.
  bool redrawPreview();
  // Synchronous Cancel and OK of an edit: the roll-back and the changes
  // after it taken back to m_startDepth, the changes run again there.
  void settleVisibility();
  // Runs the recorded changes again from `index` (asynchronous), each as
  // one undo step; one the model refuses is skipped.
  void reapplyVisibilityAsync(int index, CommandHost::AsyncCompletion completion);
  void runVisibilityAsync(const QJsonArray& commands, const QString& label,
                          CommandHost::AsyncCompletion completion);

  // A feature's operation chosen by the model (CommandDef::
  // autoOperation, mitcad#289; CommandSessionAuto.cpp): while it is on,
  // each preview asks for the choice ("auto_operation", reference/solid-features.md) and
  // its answer sets the inputs "operation" and "objects"; the user's own
  // change of either or Cut targets turns it off for the rest of the command.
  // Edits first probe their immutable stored definition, not changed inputs.
  // A provisional drag presentation (mitcad#636, framework/DragProxy.hpp;
  // CommandSessionProxy.cpp): while a handle of a command with
  // CommandDef::dragProxy is dragged, the shown exact preview's tool is
  // changed to each dragged value at once and drawn provisional
  // (OcctViewer::setProvisional), also while the model computes; the
  // exact preview replaces it when its value catches up. It reads only
  // the shown preview's basis (Preview::state, toolMesh, toolPlacements)
  // and the handle's arrow, never the model. A structural change, a
  // failed, cancelled or cleared preview and the end of the command take
  // it away.
  struct ProxyBasis {
    CommandState state;
    quint64 structure = 0;
    std::shared_ptr<const ProxyMesh> mesh;
    std::vector<gp_Trsf> placements;
    // A provisional motion (CommandDef::dragMotion, mitcad#838): the exact
    // preview's motion, the bodies it drew (with the tool overlays) and
    // what a drag does to each, and the number of the preview shown.
    std::optional<DragMotion> motion;
    // The bodies it drew, which a drag's frames place anew from where they
    // are here (OcctViewer::poseBodies, mitcad#8055).
    PoseBase<BodyDisplay> drawn;
    std::vector<MotionSide> sides;
    quint64 shown = 0;
    // The first moved body's middle in its shape's coordinates, and its
    // index in `drawn` (-1: none), for the log.
    gp_Pnt middle;
    int middleIndex = -1;
  };
  std::optional<ProxyBasis> m_proxyBasis; // the shown exact preview's
  // The handle whose drag began last, and the inputs then
  // (InputDef::onHandleDrag, mitcad#1747; a single handle's too, element
  // -1, mitcad#4553); kept until the next drag, as a dragged value may wait
  // for the model.
  struct HandleDrag {
    QString key;
    int element = -1;
    CommandState atStart;
  };
  std::optional<HandleDrag> m_handleDrag;
  // The last inspection showed a section (Section Analysis), and a drag of
  // one of the panel's handles moves it now (mitcad#3662): its previews
  // come at the section's own pace (kSectionDragDelayMs) instead of the
  // preview timer's, and the plane goes to CommandHost::showDraggedSection.
  bool m_showsSection = false;
  bool m_sectionDrag = false;
  // That handle was let go and the inspection's answer for its last value
  // has not come yet (mitcad#7137): the host holds the section's frames for
  // it (CommandHost::endSectionDrag), so an answer without a plane has to
  // end the wait too (keepDraggedSection).
  bool m_sectionReleased = false;
  void keepDraggedSection();
  QString m_proxyKey;                     // the input dragged, empty: none
  double m_proxyValue = 0.0;              // its value dragged to
  bool m_proxyShown = false;
  std::weak_ptr<const ProxyMesh> m_proxyDrawnFrom; // what the shown proxy changed ...
  double m_proxyDrawnValue = 0.0;              // ... to which value
  QString m_proxyWhy;                     // why it is not shown, as last logged
  QPointer<OcctViewer> m_proxyViewer;     // where it is shown
  // What a drag did, for the timings' log line at its end.
  struct ProxyStats {
    bool active = false;
    QElapsedTimer clock;
    int inputs = 0;  // dragged values (semantic changes)
    std::vector<qint64> proxyAt;  // ms: proxy updates drawn
    std::vector<qint64> exactAt;  // ms: exact previews shown
    std::vector<double> updateMs; // each proxy update's own time
    quint64 frames = 0;           // frames drawn before the drag
    qint64 releasedAt = -1;       // ms: the button went up
    qint64 inputAt = -1;          // ms: the last dragged value came
  } m_proxyStats;
  void dragProxyMoved(const QString& key, double value);
  void updateDragProxy();
  void hideDragProxy(const QString& why, bool forget);
  void dragProxyFinished(const QString& key);
  // An exact preview is shown (`drawn`: the bodies the view draws for it):
  // it becomes the basis, and the proxy follows it or goes when its value
  // is the one dragged to.
  void exactPreviewShown(const Preview& preview, const std::vector<BodyDisplay>& drawn);
  // A provisional motion (CommandDef::dragMotion, mitcad#838): the exact
  // preview's bodies drawn where the dragged value puts them, their meshes
  // only moved (OcctViewer::setBodies keeps a body only placed elsewhere).
  // While it is shown and the handle held, the exact preview waits until
  // the pointer rests for a moment (m_motionPause) or the button goes up.
  void updateMotionProxy();
  bool motionDeferred() const;
  // The value of an input as the log writes it: mm, degrees or a number.
  QString proxyValueText(const QString& key, double value) const;
  QTimer m_motionPause;
  bool m_motionPaused = false;
  quint64 m_motionShown = 0;     // exact previews shown (ProxyBasis::shown)
  quint64 m_motionDrawnFrom = 0; // the basis the motion proxy was drawn from
  // Where the motion proxy last drew the first moved body's middle, to
  // compare with the exact preview that replaces it (mitcad#838).
  std::optional<gp_Pnt> m_motionAt;
  // `tool` placed at `toolPlacements` (a compound of placed copies when
  // there are several), null when none is shown.
  static TopoDS_Shape placedTool(const TopoDS_Shape& tool, const std::vector<gp_Trsf>& placements);

  void startAutoOperation();
  void addAutoOperation(QJsonObject& command) const;
  // True when the answer changed the inputs: their own preview follows
  // instead of the answer's.
  bool takeAutoOperation(const QJsonObject& report);
  void autoOperationOverruled(const QString& key);
  // The command's definition (CommandDef::build), for a preview or OK: a Join
  // or Intersect that would leave out every body, all of them hidden, is
  // refused in words (mitcad#8054, ShownTargets.hpp).
  Built buildDefinition(const CommandState& state);
  QString m_hiddenLeftOut; // the log line of what the last one left out
  // Whether the last one was refused so: a light bulb then asks for the
  // preview again, and the bodies shown by then are those it works on.
  bool m_everyTargetHidden = false;
  // The bodies that a new Join or Intersect works on read again (ShownTargets.hpp).
  // True when they changed; the panel's row is refreshed, not the preview.
  bool takeTargetsAgain();
  AutoOperationPolicy m_autoOperation;
  // A direction flip whose preview fails tries the model's other operation
  // (mitcad#2216, CommandSessionAuto.cpp): the tool's direction seen before
  // each preview, and its answer. True when the inputs changed: their own
  // preview follows instead of the answer's.
  void observeToolDirection();
  bool retryFlippedOperation(const QJsonObject& report);
  // The bodies a suggestion names, placed as the feature's first input.
  Selection suggestedObjects(const QJsonObject& choice) const;
  // Operation and Objects set without a hand choice (an automatic or a
  // flip's operation); `objects` only when the command has Objects.
  // `react`: the command's own reaction (CommandDef::autoOperationApplied)
  // follows a changed operation.
  void setOperation(const QString& operation, const Selection& objects, bool react);
  // What a flip's tried operation replaced: the user's own.
  QString m_flipOperation;
  Selection m_flipObjects;
  // Its mirror (mitcad#2283): Cut or Join chosen by hand whose preview
  // fails while the other direction works turns the command's Flip
  // (CommandDef::toolFlip) once. True when it turned it or turned it back:
  // that preview follows instead of the answer's.
  bool turnMissedOperation(const QJsonObject& report);

  // What the preview draws, logged as "Preview bodies: ..." when it
  // changed (mitcad#266), for UI tests.
  void logPreviewBodies(const std::vector<BodyDisplay>& bodies);
  // Ctrl held alone hides a feature's preview while its inputs are picked
  // (mitcad#1421, framework/PreviewHold.hpp; CommandSessionHold.cpp): the
  // view shows the bodies as clearPreview leaves them, without the tool,
  // the tool overlays and the handles; picks, hover, the Selection Filter
  // and the panel work as before. A preview computed meanwhile is kept in
  // m_drawnPreview, not drawn, until Ctrl is released.
  void setUpPreviewHold();
  void endPreviewHold();
  // Why a Ctrl pressed now may not hide it, empty when it may: the
  // command's window active, no dialog or popup, and the keyboard not in a
  // text field the user types in (a panel's value field that has the
  // keyboard is the panel's until something is typed in it, mitcad#338).
  QString previewHoldRefusal() const;
  bool m_valueTyped = false; // typed in the value field since it got the keyboard
  void hidePreviewHeld();
  void drawHiddenPreview();
  void showPreviewHeld(const QString& why);
  struct DrawnPreview {
    Preview preview;
    QString operation;
  };
  std::optional<DrawnPreview> m_drawnPreview; // the last one showPreview got, drawn or kept
  QPointer<PreviewHold> m_previewHold;
  bool m_previewHidden = false;
  bool m_hiddenWaits = false; // the hidden view waits for the model to be idle

  // The feature's name in the panel's title row (mitcad#6699;
  // CommandSessionName.cpp). namesFeature: the panel makes or edits a
  // feature; makesSeveralFeatures: not a single one as its inputs are now,
  // so there is none to name. refreshFeatureName shows its name, the
  // default one asked of the model while it is idle, once per kind of
  // feature (`def`: the definition the inputs make, empty while they make
  // none). nameTyped keeps what was typed, which OK gives.
  bool namesFeature() const;
  bool makesSeveralFeatures() const;
  QJsonObject defaultNameQuery(const QJsonObject& def) const;
  void refreshFeatureName(const QJsonObject& def);
  void nameTyped(const QString& text);
  // The typed name in the feature's own add_feature or edit_feature.
  void addName(QJsonObject& command) const;
  // The rename_feature of what the command's own commands made
  // (CommandDef::makesFeature) or edited; empty without a name to give.
  QJsonObject renameCommand() const;
  // Runs it, merged into the undo step that starts at `depth`.
  void giveName(int depth);
  QString undoLabel() const;
  // The timeline's features before a command with makesFeature, and the
  // only one of its type made since; empty when there is not just one.
  void noteFeaturesBefore();
  QString madeFeature() const;
  FeatureName m_name;
  QByteArray m_nameKey;       // the query m_name's names answer
  QString m_editedType;       // the edited feature's type
  bool m_severalFeatures = false; // the inputs make several (Built::more)
  QSet<QString> m_featuresBefore;
};

} // namespace mitcad
