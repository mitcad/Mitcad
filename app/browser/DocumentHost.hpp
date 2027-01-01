// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <memory>
#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QKeySequence>
#include <QList>
#include <QObject>
#include <QPoint>
#include <QString>
#include <QStringList>

class QWidget;

#include "../files/WorkTime.hpp"
#include "../framework/Command.hpp"
#include "../framework/GroupSeeThrough.hpp"
#include "../framework/InactiveOpacity.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/ParameterEdits.hpp"
#include "../framework/Selection.hpp"
#include "../framework/ShownGeometry.hpp"

namespace mitcad {

namespace build {
struct ProjectBomHost;
} // namespace build

class LibraryTextures;
class ModeledThreadsPreview;
struct BrowserNode;
struct MessageDetails;

// What the browser, the timeline and the parameters dialog (U3) ask of the
// main window, which owns the document and the modes.
class DocumentHost {
public:
  virtual ~DocumentHost() = default;

  virtual const CommandContext& model() const = 0;
  // Runs a model command and shows the model as it is afterwards; false,
  // with the model's reason shown, when the model rejects it or the user
  // cancels its computation (P7: on the model's worker thread, with a
  // progress dialog after a moment).
  virtual bool runModelCommand(const QJsonObject& command, QJsonObject* result = nullptr) = 0;
  // Runs commands as one undo step named `label`; when one is rejected or
  // cancelled, those before it are taken back.
  virtual bool runModelCommands(const QJsonArray& commands, const QString& label) = 0;
  // As runModelCommands, with the last command's answer in `last`
  // (mitcad#7598: what New Component made); empty when they were refused.
  // Here, for a host that keeps no answers, always empty.
  virtual bool runModelCommandsAnswered(const QJsonArray& commands, const QString& label, QJsonObject& last) {
    last = QJsonObject();
    return runModelCommands(commands, label);
  }
  // Library components with their threads modeled, read from this design in
  // the background before they are placed (mitcad#7715); null for a host
  // without background reads.
  virtual std::shared_ptr<ModeledThreadsPreview> modeledThreadsPreview() { return nullptr; }
  // Which of the last runModelCommands' commands was refused (its index),
  // for a message that says which one (mitcad#7004); -1 when none was or
  // the host does not know.
  virtual int refusedCommand() const { return -1; }
  // As runModelCommands, but a single undo step is named `label` too,
  // instead of the model's own name for it (mitcad#1287: Delete Body's
  // "Delete Body2", not the model's "Add RemoveBody1").
  virtual bool runNamedModelCommands(const QJsonArray& commands, const QString& label) {
    return runModelCommands(commands, label);
  }
  // As runModelCommands, or with `named` as runNamedModelCommands, for a
  // batch whose refusal says its outcome first (mitcad#7409: a Delete that
  // deleted nothing): `lead`, given the refused command's index, stands
  // before the model's reason in the one message shown. Here, for a host
  // that shows no such message, as without it.
  virtual bool runModelCommandsTelling(const QJsonArray& commands, const QString& label, bool named,
                                       const std::function<QString(int)>& /*lead*/) {
    return named ? runNamedModelCommands(commands, label) : runModelCommands(commands, label);
  }
  // Called by who runs several commands and counts their undo steps itself
  // (`undo_depth`, to merge them or take them back), before the depth is
  // read: what the window finishes before another edit (an open drawing
  // sketch, mitcad#6820) is finished now, not by the first command, which
  // would move the steps counted from.
  virtual void beforeCountedSteps() {}
  // As runModelCommands, but a command the model refuses is left out (it
  // changes nothing) and the others still run, as one undo step `label`
  // (mitcad#5471: a value set on several selected drawing items, an item
  // that refuses it left as it was); the indexes of the refused ones in
  // `refused`, lastError() the last refusal's reason. False only when the
  // user cancelled: then nothing changed. Here, for a host without steps
  // of its own, all or nothing.
  virtual bool runEachModelCommand(const QJsonArray& commands, const QString& label, QList<int>* refused) {
    if (refused != nullptr) {
      refused->clear();
    }
    if (runModelCommands(commands, label)) {
      return true;
    }
    if (lastCancelled()) {
      return false;
    }
    for (int i = 0; refused != nullptr && i < static_cast<int>(commands.size()); ++i) {
      refused->append(i);
    }
    return true;
  }
  // Why the model rejected the last command that it rejected.
  virtual QString lastError() const = 0;
  // Whether that command was cancelled in the progress dialog rather than
  // rejected (P7): it changed nothing, and is no error to show.
  virtual bool lastCancelled() const = 0;
  // A job computes the model (P7; its caller waits in an event loop): a
  // call that comes from a queued signal meanwhile waits for it (whenIdle).
  virtual bool modelBusy() const = 0;
  // A job holds the model and does not give way to a read of it
  // (mitcad#6114): what reads the document from an event handler waits or
  // is refused then (InputTurn.hpp). Unlike modelBusy, false while only a
  // read in the background runs, which a read stops.
  virtual bool modelHeld() const { return modelBusy(); }
  // Calls `call` once no job computes the model (soon when none does now),
  // unless `context` is gone by then.
  virtual void whenIdle(QObject* context, std::function<void()> call) = 0;
  // Whether the model can be read now without waiting (mitcad#5273): no job
  // computes it, not even one that gives way to reads (modelBusy does not
  // count those; a read stops such a job and waits for it with the window's
  // events running). A submenu that fills itself from the model as it opens
  // reads then, else after it has opened (fillMenuWhenShown).
  virtual bool modelReadsWithoutWaiting() const { return !modelBusy(); }
  // While the returned object lives, each query of the model is answered once
  // (mitcad#8052: what a context menu offers asks the same few queries for
  // every command, each written out and parsed again for the whole assembly).
  // For a stretch that only reads the model and turns no event loop: dropped
  // before a menu is shown. `what` names the stretch in the log. Null for a
  // host that keeps no answers, or while a caller's are in use.
  virtual std::shared_ptr<void> shareReads(const QString& what) {
    Q_UNUSED(what)
    return nullptr;
  }
  // Whether the model can change now: no command panel open and no sketch
  // being edited. Visibility can also change while sketching.
  virtual bool canChangeModel(bool visibilityOnly = false) const = 0;
  // Why the model cannot change now in the window's mode, for the user:
  // "Finish the command or the sketch first.", or what Create Sketch waits
  // for while it asks for a plane (mitcad#474).
  virtual QString changeBlockedReason() const = 0;
  // The light bulbs of every mode (mitcad#295; BrowserController::
  // visibilityInEveryMode): runs visibility commands as one undo step
  // `label` (one command as its own step) in any mode, outside a running
  // command's undo range; false when they were refused.
  virtual bool runVisibilityCommands(const QJsonArray& commands, const QString& label) {
    return commands.size() == 1 ? runModelCommand(commands.first().toObject()) : runModelCommands(commands, label);
  }
  // What runs while the visibility changes, for the log: the command's name
  // ("Extrude", "Create Sketch" while it asks for a plane) or the name of
  // the sketch edited; empty outside them.
  virtual QString activeCommandName() const { return {}; }
  // A swipe over the Browser's eyes (mitcad#5167,
  // BrowserController::eyeSwipeStarted): the undo depth the light bulbs it
  // changes start from, its rows' changes then run as they are passed and
  // become one step at its end (joinVisibilitySteps) or are taken back
  // (takeBackVisibilitySteps); -1 when they cannot be steps of their own
  // now (a command's panel keeps light bulbs outside its undo range): the
  // swipe then runs them once, at its end.
  virtual int visibilityMark() const { return -1; }
  // The undo steps after `mark` made one step named `label` (one step keeps
  // its own name); false when there is none.
  virtual bool joinVisibilitySteps(int /*mark*/, const QString& /*label*/) { return false; }
  // The undo steps after `mark` taken back, the view shown as before them;
  // dropped, not kept for Redo (`undo` with `keep_redo: false`, mitcad#5186).
  virtual void takeBackVisibilitySteps(int /*mark*/) {}
  // A choice of the running command made outside its panel (mitcad#418:
  // BUILD's part picker): option `value` of its choice input `input`, as if
  // chosen in the panel, or `value` as the text of its text input `input`
  // (mitcad#519: the Openings window), or "true" or "false" for its check
  // input `input` (mitcad#4700), while the command `command`
  // ("build.profile") is the one running; false otherwise.
  virtual bool chooseInCommand(const QString& /*command*/, const QString& /*input*/, const QString& /*value*/) {
    return false;
  }
  // OK of the running command as if pressed in its panel, once something it
  // waited for is there (mitcad#7161: Piping's component whose library was
  // got first), while `command` is the one running; false otherwise and when
  // the command refused.
  virtual bool confirmCommand(const QString& /*command*/) { return false; }
  // A "Choose File…" button of the running command's panel (mitcad#6186:
  // an airfoil's file): asks for a file in a dialog named `title`, with the
  // file types of `filter`, and writes its path into the command's text
  // input `input` as if typed. Nothing changes when none is chosen.
  virtual void chooseFileInCommand(const QString& /*input*/, const QString& /*title*/, const QString& /*filter*/) {}
  // A window beside the running command's panel changed the model
  // (mitcad#655: the profile editor and Materials beside 3D Print): the
  // panel's inputs follow it (CommandSession::refreshInputs).
  virtual void commandInputsChanged() {}
  // A sketch the running command uses, made or moved by the model command
  // `command` (its result names the sketch as `sketch`, and `added` the
  // features it put before the command's feature), edited without leaving
  // the command (mitcad#1648: Flange's Edit Profile): the sketch becomes
  // the text of the command's input `input`, the panel is set aside while
  // the sketch is edited, and Finish Sketch brings it back. False when the
  // command `commandId` is not the one running or the model refused.
  virtual bool editSketchInCommand(const QString& /*commandId*/, const QString& /*input*/,
                                   const QJsonObject& /*command*/) {
    return false;
  }
  // A sketch already in the design that the running command uses (a loft
  // section's, mitcad#4669: Section Sketches), edited without leaving the
  // command as editSketchInCommand's is, nothing made and no input set:
  // the panel is set aside while the sketch is edited, and Finish Sketch
  // brings it back with its preview computed anew. False when the command
  // `commandId` is not the one running or the sketch did not open.
  virtual bool editSketchFromCommand(const QString& /*commandId*/, const QString& /*sketch*/) { return false; }
  // Whether the print windows can change the design now (mitcad#655): as
  // canChangeModel, and also while 3D Print's panel is open, which has no
  // preview and whose Edit... opens them; likewise beside the Material and
  // Appearance tools (mitcad#1250, mitcad#1415). The Appearances window
  // asks it too.
  virtual bool canChangePrintSettings() const { return canChangeModel(); }
  // Why the design cannot be changed at all (a read-only window whose edit
  // lock someone else holds, mitcad#89); empty when it can.
  virtual QString readOnlyReason() const { return {}; }
  // Whether the window is read-only (a lock someone else holds, a MitCad
  // Cloud design with the Reader right, a Community publication): no Edit in
  // Place is offered for its linked components (mitcad#3617).
  virtual bool designReadOnly() const { return !readOnlyReason().isEmpty(); }
  // How long the design has been open and worked on since it was opened or
  // made, in seconds (mitcad#6378, files/WorkTime.hpp); 0 for a host that
  // does not count.
  virtual DesignTimes designTimes() const { return {}; }
  // Which design is open: an id that changes whenever another design is
  // opened or a new one started (mitcad#452: BUILD's part placed last does
  // not carry over to the next design); empty when the host has none.
  virtual QString designId() const { return {}; }
  // Shows a message in the status line at its level (mitcad#1040): its icon,
  // word and colour role, and how long the Floating pill keeps it.
  virtual void showStatus(const QString& message, NoticeLevel level) = 0;
  // `message` about something not done because `component` (a uid) is
  // linked from another design or belongs to one that is (mitcad#7409),
  // with that design's actions as the notice of a refused edit has them:
  // Edit in Place where it is available, and Open Linked Design. Nothing
  // opens by itself. Here, for a host without them, the message alone.
  virtual void showLinkedStatus(const QString& message, const QString& /*component*/) {
    showStatus(message, NoticeLevel::Information);
  }
  // The same for a message about a feature (its uid; mitcad#1042): the
  // message history's row of it selects the feature.
  virtual void showFeatureStatus(const QString& message, NoticeLevel level, const QString& /*feature*/) {
    showStatus(message, level);
  }
  // The same for a message that names its places itself (mitcad#3655: the
  // screws of a connector that touch), painted while the pointer is over
  // it. A host without a message band shows the message alone.
  virtual void showPlacedStatus(const QString& message, NoticeLevel level, const QJsonArray& /*places*/) {
    showStatus(message, level);
  }
  // A message with details behind it (mitcad#4397; mitcad#4903: a
  // drawing's font substitutions): its row in the message history opens
  // them. A host without a message history shows the message alone.
  virtual void showDetailedStatus(const QString& message, NoticeLevel level, const MessageDetails& /*details*/) {
    showStatus(message, level);
  }
  // The same for a message about files (mitcad#7827: a linked file that is
  // not there): their paths, absolute, for the message's Copy File Path;
  // `places` as showPlacedStatus takes them. A host without a message
  // history shows the message alone.
  virtual void showFileStatus(const QString& message, NoticeLevel level, const QStringList& /*files*/,
                              const QJsonArray& places = QJsonArray()) {
    showPlacedStatus(message, level, places);
  }
  // An error about a command that was not sent (mitcad#5381: a value the
  // drawing panel refused before its command ran), about that command's
  // `subject` (MessageLog::commandSubject of the command it would have
  // run), so that the same command's later success puts it right as it
  // puts right the command's own refusal. A host without a message
  // history shows the message alone.
  virtual void showSubjectStatus(const QString& message, NoticeLevel level, const QString& /*subject*/) {
    showStatus(message, level);
  }
  // Whether the context menus offer Show Warning History (mitcad#4510:
  // while Preferences › Display › Warnings at cursor is on).
  virtual bool warningHistoryOffered() const { return false; }
  // Opens the warning history at `global` (the right click's point), in
  // the window of `invoker` (the Browser, the Timeline, the 3D view).
  virtual void openWarningHistory(const QPoint& /*global*/, QWidget* /*invoker*/) {}

  // Edits a feature as its timeline double-click does (a sketch in sketch
  // mode, other features in their command's panel).
  virtual void editFeature(const QString& uid) = 0;
  // As editFeature, then `finished` gets whether the panel it opened was
  // committed (mitcad#4578: a mount dissolved before one of its features
  // is edited on its own is taken back on Cancel), false at once when no
  // panel opened (sketch mode, a notice, Edit Parameters offered).
  virtual void editFeatureThen(const QString& uid, std::function<void(bool committed)> finished) {
    editFeature(uid);
    if (finished) {
      finished(false);
    }
  }
  // Re-attach (mitcad#3643): a feature whose picks name geometry a linked
  // design no longer has (a joint's origin) takes the proposed geometry,
  // highlighted, or is edited in its panel to pick it again, its other
  // settings kept.
  virtual void reattachFeature(const QString& uid) { editFeature(uid); }
  // Starts a feature command with what it takes selected (P9: Paste opens
  // Move/Copy on the pasted component); `finished` gets whether it was
  // committed, also when it could not start (false).
  virtual void startCommand(const QString& id, const Selection& preselection,
                            std::function<void(bool committed)> finished) = 0;
  // Whether a context menu offers the feature command for the items
  // (mitcad#735: the browser's Move/Copy): it can start now and its
  // definition's offeredAtTop holds for them.
  virtual bool offersCommand(const QString& id, const Selection& items) const = 0;
  // Create Sketch on a plane or a planar face.
  virtual void createSketchOn(const SelectionItem& plane) = 0;
  // Items picked in the browser or the timeline: the selection outside
  // commands, or a pick for the running command's active input.
  virtual void pickItems(const Selection& items) = 0;
  // Mount Component's sources (mitcad#4374): a library part chosen in Insert
  // from Library's component browser, inserted as a copy (so that its
  // mount setup can be stored in it): its occurrence's path from the root,
  // empty when none was chosen or the model refused it.
  virtual QString insertLibraryCopyForMount() { return {}; }
  // Component from Web for Mount Component: the running command ends, the
  // browser opens, and the next download comes in and opens Mount
  // Component on it instead of Move. Without the web browser component it
  // says why, as Component from Web does.
  virtual void openComponentWebForMount() {}
  // A component brought in from the library or the web for Mount Component
  // (mitcad#4533) stands at the view's middle, and while it has no mount
  // setup everything else is isolated away; endMountIsolation shows the
  // rest again once its setup picks are made, or when the panel ends
  // (nothing when the mount isolated nothing).
  virtual void endMountIsolation() {}
  // The view while Mount Component and Mount Setup ask for a component's
  // mount face (mitcad#7326): showForMount isolates the occurrence (its path
  // from the root) if it is not yet, says so in the message band, and glides
  // the camera to its largest flat face; `bodies` gives its placed bodies.
  // Called again for the same occurrence it does nothing; for another one
  // the camera goes on to that. endMountView glides back to where the camera
  // was when the first one was asked for; the isolation stays for the holes
  // (endMountIsolation). Neither is an undo step.
  virtual void showForMount(const QString& /*occurrence*/, const std::function<TopoDS_Shape()>& /*bodies*/) {}
  virtual void endMountView() {}
  // Whether the running command's active input takes timeline features
  // (patterns and mirrors of features): a timeline click then picks the
  // feature itself.
  virtual bool takesFeatures() const = 0;
  // Whether it takes this feature item itself (mitcad#1417): the sketch's
  // Project and Intersect take Intersection Curves only, so a sketch
  // clicked on the timeline still goes in as the whole sketch.
  virtual bool takesFeature(const SelectionItem& item) const = 0;
  // Turns the view to look at a plane or a sketch.
  virtual void lookAt(const SelectionItem& item) = 0;
  // Named views: "home", "top", "front", "right", and the document's
  // views as "named:<name>" (U5).
  virtual void showNamedView(const QString& view) = 0;
  // Saves the view's camera as a named view of the document (the next free
  // NamedView<n> when `name` is empty); `replace` overwrites one (U5).
  virtual void saveNamedView(const QString& name, bool replace) = 0;
  // Edit Named View… (mitcad#5476): opens the panel that sets the named
  // view's Pitch, Yaw and Roll (view/EditNamedView.hpp).
  virtual void editNamedView(const QString& /*name*/) {}
  // Save As DXF: a sketch to a DXF file the user chooses (U6), through the
  // Export dialog on that sketch (mitcad#1963).
  virtual void exportSketch(const QString& sketch) = 0;
  // Convert to 3D Sketch (mitcad#1544): opens the planar sketch and turns
  // it into a 3D sketch in place.
  virtual void convertSketchTo3d(const QString& /*sketch*/) {}
  // Convert to 2D Sketch (mitcad#1550): opens the 3D sketch and turns it
  // back into a planar sketch in place.
  virtual void convertSketchTo2d(const QString& /*sketch*/) {}
  // Opens the planar sketch in sketch mode, as its timeline double-click
  // does, and starts the sketch command `id` in it (mitcad#4799: Project
  // Sketch Again from the Timeline's and the Browser's menus; startCommand
  // starts only commands of the 3D view, from no open sketch). Nothing
  // starts when the sketch does not open.
  virtual void startSketchCommand(const QString& /*sketch*/, const QString& /*id*/) {}
  // Opens an analysis kept in the document in its command's panel
  // (mitcad#41: Section Analysis with its plane, offset and flip).
  virtual void editAnalysis(const QString& name) = 0;
  // Shows a joint's first free motion back and forth through its range in
  // the view until stopped, then the design as it is (mitcad#55: previews,
  // nothing changes; mitcad#1790). Again on the joint that plays stops it.
  // With `occurrence`, a flexible occurrence of the joint's component
  // (mitcad#1805): the joint as it moves inside it, for it alone; empty:
  // the joint's own.
  virtual void animateJoint(const QString& uid, const QString& occurrence) = 0;
  // Animate in the Joint and Constraint Set panels (mitcad#1790): the
  // panel's feature previewed with `motion` at one value after another,
  // back and forth between `low` and `high` from `start`, without end and
  // without changing anything, until Esc, the panel's Animate again, an
  // input change or the panel's end. A second call while it plays stops it.
  struct PanelMotion {
    QString label;      // for the log: "Joint rz", "Constraint 1 offset"
    QString motion;     // a joint's motion ("rz", "tx") or a row's value ("offset", "angle")
    bool turn = false;  // radians, else millimetres
    double start = 0.0; // where it is in the panel's preview
    double low = 0.0;
    double high = 0.0;
    // The panel's definition (its `build`) with the motion at `value`.
    std::function<QJsonObject(const QJsonObject& def, double value)> at;
    // What a change of the panel's inputs changes (the definition and the
    // motion chosen): a change stops the animation.
    std::function<QByteArray(const CommandState&, const CommandContext&)> inputs;
  };
  virtual void animatePanelMotion(const PanelMotion& /*motion*/) {}
  // The pointer over a joint's row in the browser (mitcad#523): the view
  // previews the joint's highlight lightly, its component placed by
  // `occurrence`; an empty uid when the pointer left the joint rows.
  virtual void previewJoint(const QString& /*uid*/, const QString& /*occurrence*/) {}
  // The pointer over a body's, a component's or an occurrence's row in the
  // browser (mitcad#1022): the view highlights the body `body` placed by
  // `occurrence`, or with an empty `body` every body of the occurrence and
  // of those in it, over the scene (hidden parts too); `row` is the row's
  // path from the root, empty when the pointer left those rows. The
  // selection, visibility and camera stay as they are.
  virtual void previewBodies(const QString& /*row*/, const QString& /*body*/, const QString& /*occurrence*/) {}
  // The same for the bodies of several occurrences at once, by their paths
  // (mitcad#7328: the components an operation of Mount Component mounted);
  // ended by previewBodies with an empty row.
  virtual void previewOccurrences(const QStringList& /*occurrences*/) {}
  // What `feature` uses of another (mitcad#7005: the Dependencies window's
  // chosen row), as the `dependencies` query's branch names it: drawn as
  // picked references are, each at the occurrence it was picked at, until
  // the next call; an empty list ends it. How much of it is drawn.
  virtual ShownGeometry showUsedGeometry(const QString& /*feature*/, const QJsonArray& /*geometry*/) { return {}; }
  // How much of a feature's result, or of an occurrence's bodies, the
  // Timeline's or the Browser's hover of it draws.
  virtual ShownGeometry shownResult(const SelectionItem& /*item*/) { return {}; }
  // Brings what the last of the two found into view and frames it: "zoom",
  // "pan", or "none" with nothing shown (revealInView).
  virtual QString frameShownGeometry() { return QStringLiteral("none"); }
  // An invalid node clears the view's temporary datum preview.
  virtual void previewDatum(const BrowserNode& /*node*/) {}
  // The pointer over a feature's notice (mitcad#1327): its Browser row, the
  // message band or the status line about it (`source`); the view paints
  // the places its notices name until the pointer leaves (an empty uid).
  virtual void previewNoticePlaces(const QString& /*source*/, const QString& /*feature*/) {}
  // The pointer over a sketch's row in the browser (mitcad#4947): the view
  // draws the sketch's curves and points in the hover colour, shown or
  // hidden, where the row's occurrence places it, with the places its
  // notices name; an invalid node when the pointer left the row.
  virtual void previewBrowserSketch(const BrowserNode& /*node*/) {}
  // Motion studies and contact sets (mitcad#454): a study in the Motion
  // Study panel (a new one when `name` is empty), a contact set in its
  // command's panel.
  virtual void openMotionStudy(const QString& name) = 0;
  virtual void editContactSet(const QString& name) = 0;

  // Isolate: only these bodies and components are shown (none: all). The
  // Browser changes it as a light bulb (runVisibilityCommands' set_isolation,
  // mitcad#2769), also during a command.
  virtual const Selection& isolation() const = 0;
  // The origin planes, axes and point (the root's Origin folder).
  virtual void setOriginShown(bool shown) = 0;
  virtual bool originShown() const = 0;
  // The folder of the document's file (relative image paths are in it);
  // empty while it is not saved.
  virtual QString documentFolder() const = 0;
  // Where the kinds of file File › Export offers start (mitcad#7912): the
  // folder the design was first saved in while Preferences › Files and
  // Saving › Follow the initial folder is on and there is one, else the last
  // export's folder, else `fallback`.
  virtual QString exportStartFolder(const QString& fallback) const = 0;
  // The folder of the project the document is in (its library of
  // materials and print profiles, mitcad#640); empty outside a project.
  virtual QString projectFolder() const { return {}; }
  // The design's project for editing the Bill of Materials (mitcad#3538,
  // build/ProjectBom.hpp): its designs, read and changed in their own
  // design, and its part numbering; null without one (its `root` is empty
  // outside a project).
  virtual std::shared_ptr<build::ProjectBomHost> projectBom() { return nullptr; }
  // Whether the window holds a design of the user's (mitcad#1135): one
  // opened or saved, or one changed since the window opened. False for
  // the empty Untitled design a window starts with: the print managers
  // then work on My library (and This project) without a design.
  virtual bool designOpen() const { return true; }
  // The Materials manager on My library (mitcad#1250: Material Library… of
  // the Material tool, which opens it while its panel is open); `closed`
  // is called once when the manager closes.
  virtual void openMaterialLibrary(std::function<void()> /*closed*/) {}
  // Edit Materials… and Edit Appearances… last in the Material and the
  // Appearance tool's pickers (mitcad#1415): the Materials manager on the
  // material `key` ("<place>/<id>"; empty: as its own command opens it),
  // the Appearances window on the appearance `id` (empty: as it was), while
  // the tool's panel stays open; `closed` is called once when the window
  // closes.
  virtual void editMaterialsOn(const QString& /*key*/, std::function<void()> /*closed*/) {}
  virtual void editAppearancesOn(const QString& /*id*/, std::function<void()> /*closed*/) {}

  // Sheet metal (mitcad#210): the Flat Pattern of a sheet-metal body to a
  // DXF file the user chooses.
  virtual void exportFlatPattern(const QString& body) = 0;

  // Save As Mesh (mitcad#734): the bodies of the items (bodies, components
  // where an occurrence places them; the root component is the whole
  // design) to mesh files the user chooses; why it cannot (no solid or mesh
  // body among them), empty when it can.
  virtual void saveAsMesh(const Selection& /*items*/) {}
  virtual QString saveAsMeshBlocked(const Selection& /*items*/) const { return {}; }
  // Save as Holder… (TL6b): a body saved as a holder of the user's own.
  virtual void saveBodyAsHolder(const QString& /*body*/) {}
  // Save as Fixture… (FX2): bodies and placed components saved as a fixture
  // of the user's own.
  virtual void saveAsFixture(const Selection& /*items*/) {}
  // Export… (mitcad#2298): File › Export's dialog with the bodies of the
  // items (as Save As Mesh takes them) as its selected bodies; why it
  // cannot (they stand for no body), empty when it can.
  virtual void exportItems(const Selection& /*items*/) {}
  virtual QString exportBlocked(const Selection& /*items*/) const { return {}; }
  // Save Component as Design (mitcad#1057): a component (uid, its name)
  // written as a design file the user chooses.
  virtual void saveComponentAsDesign(const QString& /*component*/, const QString& /*name*/) {}
  // New Component's In Its Own File (mitcad#6002): the file asked for as
  // Save Component as Design asks for it (`name` proposed, else the next
  // free ComponentN), an empty component with the Component preset made in
  // the active component, written there and replaced with a link to it as
  // one undo step, and Edit in Place started on it when `editInPlace`.
  // False when nothing was made (cancelled, or refused with the reason
  // shown).
  virtual bool newComponentInOwnFile(const QString& /*name*/, bool /*editInPlace*/) { return false; }
  // Save as Single Body (mitcad#3421): the solids the root (`occurrence`
  // empty) or an occurrence (its path, "O1/O4") shows, written as one body
  // of a design file the user chooses; `name` is the row's.
  virtual void saveAsSingleBody(const QString& /*occurrence*/, const QString& /*name*/) {}

  // Drawings kept in the design (mitcad#707): a drawing (`D1`) opened in
  // its own view over the 3D view; a new one in a component's Drawings
  // folder (the root's: "C0"), opened at once.
  virtual void openDrawing(const QString& /*uid*/) {}
  virtual void createDrawing(const QString& /*component*/) {}
  // Create Drawing of Flat Pattern (mitcad#2446): a new drawing with the
  // sheet-metal body's Flat Pattern placed on it.
  virtual void createFlatPatternDrawing(const QString& /*body*/) {}
  // Whether a drawing is open over the 3D view: the Delete key then
  // deletes its views, never the model's selection behind it.
  virtual bool isDrawingOpen() const { return false; }
  // Before the Browser runs a Delete's `commands` (mitcad#6420): a title
  // block being edited on a drawing they take away is kept in the drawing
  // first, as with Done, so that Undo brings the drawing back with it.
  // False when it cannot be kept, the reason shown: nothing is deleted.
  virtual bool keepBeforeDelete(const QJsonArray& /*commands*/) { return true; }
  // A query that may take long as a job off the UI thread named `label`
  // (DocumentSession::queryAsync; mitcad#1997: a drawing's sheet whose
  // views the kernel has to project): it gives way (cancelled) to what the
  // UI thread reads or runs meanwhile. `done` gets its answer, or that it
  // was cancelled or failed (`error`), on the UI thread unless `context` is
  // gone by then. False when it did not start (a job computes the model);
  // the default starts none.
  using QueryDone = std::function<void(const QJsonObject& answer, bool cancelled, const QString& error)>;
  virtual bool queryInJob(const QString& /*label*/, const QJsonObject& /*query*/, QObject* /*context*/,
                          QueryDone /*done*/) {
    return false;
  }
  // Asks the job that queryInJob started as `label` for `context` to stop, as
  // nobody wants its answer any longer (mitcad#8169); any other job stays.
  // Not waited for: its `done` gets that it was cancelled. False when no
  // such job runs.
  virtual bool stopQueryInJob(const QString& /*label*/, const QObject* /*context*/) { return false; }
  // A query that may take long and that the caller waits for (mitcad#6561:
  // Recognize Threads tries each conversion): on the model's worker thread
  // as the job `label`, with a progress dialog that says `stage` after a
  // moment and whose Cancel stops it. False, `answer` left alone, when the
  // user cancelled it; throws as CommandContext::queryObject does when the
  // model refuses it. The default asks in place.
  virtual bool queryWithProgress(const QString& /*label*/, const QString& /*stage*/, const QJsonObject& query,
                                 QJsonObject& answer) {
    answer = model().queryObject(query);
    return true;
  }
  // The bodies selected in the model (mitcad#853: a cut sheet's parts),
  // as a cut sheet's commands take them: a body's uid, or `{"body",
  // "occurrence"}` for one an occurrence places.
  virtual QJsonArray selectedModelBodies() const { return {}; }

  // Change Parameters while a sketch or a feature is edited (mitcad#564):
  // runs a command of the parameter table as the window's mode needs it
  // (an open panel runs it outside its undo range and previews again; one
  // that changes what the panel holds is refused); false with lastError()
  // and lastCancelled(), as runModelCommand.
  virtual bool runParameterCommand(const QJsonObject& command) { return runModelCommand(command); }
  // What is being edited now; empty outside sketches and panels.
  virtual ParameterEditScope parameterScope() const { return {}; }

  // Annotations (mitcad#702): opens the Annotations window (the browser's
  // Annotations folder, View > Annotations).
  virtual void openAnnotations() {}

  // What an entry of a Notebook's or an annotation's row does (mitcad#8137,
  // BrowserNotebook.hpp): `action` on `uid` (a page N1, a Named Place P1, a
  // folder's path, an annotation's name) of `component`.
  virtual void runNotebookAction(const QString& /*action*/, const QString& /*uid*/, const QString& /*component*/) {}

  // Export on Save (mitcad#7241): the window that sets which files a save
  // writes (Design Settings › Export on Save).
  virtual void editExportOnSave() {}

  // Image references (mitcad#782): one opened in the Image Reference panel,
  // and one calibrated by two points clicked on it and a typed distance.
  virtual void editImageReference(const QString& /*name*/) {}
  // Sketch blocks (mitcad#2110): a block opened for an edit in a sketch of
  // its own, from the Browser's Sketch Blocks.
  virtual void editSketchBlock(const QString& /*name*/) {}
  virtual void calibrateImageReference(const QString& /*name*/) {}
  // Decals (mitcad#2244): one opened in the Decal panel.
  virtual void editDecal(const QString& /*name*/) {}

  // Comments for AI agents (mitcad#1119): asks for the text of a comment
  // on `target` (the `add_comment` command's: {"feature"}, {"body",
  // "occurrence"}, {"parameter"}) and adds it; `label` names the target in
  // the dialog. The browser's, the timeline's and Edit Parameters' Add
  // Comment….
  virtual void addCommentOn(const QJsonObject& /*target*/, const QString& /*label*/,
                            const QString& /*logged*/ = QString()) {}

  // Linked designs (mitcad#1416, files/MainWindowLinks.cpp): opens the
  // linked design of `component` (a uid; for one inside a design linked with
  // its components the design that owns it) in a tab of its own; reads its
  // file again now as one undo step (Update Link), or every linked
  // design's when `component` is empty (Update All Links).
  virtual void openLinkedDesign(const QString& /*component*/) {}
  // A link (its path as the design saves it) to a MitCad Cloud file the
  // user cannot read (mitcad#1957): shown as saved, never opened or
  // updated.
  virtual bool linkWithoutAccess(const QString& /*link*/) const { return false; }
  // A library source of the design (`S1`, a derived part's `source`;
  // mitcad#1812): its design as the design keeps it, opened read-only in a
  // tab of its own (Derived Component's Open Source Design).
  virtual void openLibrarySource(const QString& /*source*/) {}
  virtual void updateLink(const QString& /*component*/) {}
  // Use Source Name (mitcad#7917) of a component linked from a design file
  // (a uid): called as that design is, and following it from then on.
  virtual void useSourceName(const QString& /*component*/) {}
  // Choose Linked Parts… (mitcad#2130) of a linked component (a uid): the
  // parts of its design it holds, chosen again as one undo step.
  virtual void chooseLinkedParts(const QString& /*component*/) {}
  // Edit in Place (mitcad#2321) of a linked component (a uid): its design
  // edited inside this one; Finish Edit in Place, and whether the window
  // edits a design in place now.
  virtual void editInPlace(const QString& /*component*/) {}
  virtual void finishEditInPlace() {}
  virtual bool editingInPlace() const { return false; }
  // Locate Missing File… (mitcad#2658) of the empty component (a uid) an
  // .iam import made for a file it did not find: a file chosen and
  // imported into it, its occurrences keeping their placements, as one
  // undo step. Also of a linked design whose file is not there (mitcad#7826):
  // the link gets the file chosen, the component and what uses it staying.
  virtual void locateMissingFile(const QString& /*component*/) {}
  // Resolve Missing Links… (mitcad#7826): every linked design whose file is
  // not there, listed to locate the files or search a folder for them.
  virtual void resolveMissingLinks() {}
  // Board Options… (mitcad#2847) of a circuit board linked from its
  // .kicad_pcb file (a uid, its name `name`): its holes, copper and
  // silkscreen chosen again and the board read again with them, as one
  // undo step.
  virtual void editBoardOptions(const QString& /*component*/, const QString& /*name*/) {}

  // CAM (mitcad#1013, cam/MainWindowCam.cpp): a setup or an operation (by
  // id) edited in its panel; a setup's toolpaths generated, simulated or
  // posted (`action` generate, simulate, post); the operation whose
  // toolpath is the current one (0: none). A setup's eye is a model
  // command (cam_setup_edit's `visible`), as a body's.
  virtual void editCamSetup(int /*setup*/) {}
  virtual void editCamOperation(int /*operation*/) {}
  // A lathe setup's points profile in Points Profile (its Browser row,
  // mitcad#2767).
  virtual void editCamPointsProfile(int /*setup*/, int /*profile*/) {}
  virtual void runCamAction(const QString& /*action*/, int /*setup*/) {}
  // Post Process… of some of a setup's operations (their Browser rows,
  // mitcad#2806).
  virtual void postCamOperations(int /*setup*/, const QList<int>& /*operations*/) {}
  // Simulate of some of a setup's operations (their Browser rows): from the
  // stock the operations left out before the last of them leave, or from
  // the raw stock (`raw`).
  virtual void simulateCamOperations(int /*setup*/, const QList<int>& /*operations*/, bool /*raw*/) {}
  // Generate of some operations of a setup (idea C3: an operation row's
  // Generate), with the earlier ones they may follow.
  virtual void generateCamOperations(int /*setup*/, const QList<int>& /*operations*/) {}
  // New Operation After on an operation row (idea C9): the kind's panel
  // with the operation's setup, tool and picks, the new one put after it.
  virtual void newCamOperationAfter(int /*operation*/, const QString& /*type*/) {}
  // New Operation on a setup's row (HR0, user 2026-12-14): the ribbon's
  // operation commands for a mill or a lathe setup ({id, name, icon}), and
  // one of them started with the new operation going into that setup.
  struct CamCommandEntry {
    QString id;
    QString name;
    QString icon;
  };
  virtual QVector<CamCommandEntry> camNewOperationCommands(bool /*turning*/) const { return {}; }
  virtual void newCamOperationIn(int /*setup*/, const QString& /*command*/) {}
  // Copy and Paste of CAM operations (idea C2), in this design or into
  // another open one (user 2026-12-14): copied with their tools; pasted
  // into another design without their picks.
  virtual void copyCamOperations(const QList<int>& /*operations*/) {}
  virtual bool hasCamOperationsCopied() const { return false; }
  virtual void pasteCamOperations(int /*setup*/, int /*index*/) {}
  // A whole setup (C2b): copied with its operations and machine; pasted
  // as a new setup of this design.
  virtual void copyCamSetup(int /*setup*/) {}
  virtual bool hasCamSetupCopied() const { return false; }
  virtual void pasteCamSetup() {}
  // CAM templates (idea C1): a setup's operations (`operations`; all of
  // them and the setup itself when empty) saved in the user's library; a
  // template's operations inserted into `setup` at `index`, or a setup's
  // template made a new setup (`setup` 0).
  virtual void saveCamTemplate(int /*setup*/, const QList<int>& /*operations*/) {}
  virtual void insertCamTemplate(int /*setup*/, int /*index*/) {}
  virtual void setCurrentCamOperation(int /*operation*/) {}
  // Toolpath patterns (PT2, cam/MainWindowCamPattern.cpp): Pattern on some
  // of a mill setup's operations (their Browser rows, in the setup's
  // order), a new pattern; a pattern (its place from 0 in the setup's
  // `patterns`) edited in its panel.
  virtual void patternCamOperations(int /*setup*/, const QList<int>& /*operations*/) {}
  virtual void editCamPattern(int /*setup*/, int /*pattern*/) {}

  // Simulation studies (mitcad#1335, simulate/MainWindowSimulate.cpp): an
  // action on a study (`action`: activate, edit, check, solve, results)
  // or on one of its supports or loads (`kind` support or load, `item`
  // its name; `action` edit or delete).
  virtual void runSimulationAction(const QString& /*action*/, const QString& /*study*/,
                                   const QString& /*kind*/ = QString(), const QString& /*item*/ = QString()) {}
  // What stops the work that runs on `study` (mitcad#6426): "Cancel Solve"
  // while it is solved or meshed, "Cancel Range" while its parameter range
  // is solved, empty otherwise; its Browser menu has it in place of Solve
  // (runSimulationAction's `cancel`).
  virtual QString simulationCancelName(const QString& /*study*/) const { return QString(); }

  // Forms (mitcad#1757, MainWindowForm.cpp): whether a body carries a
  // control cage kept from an import (an `.f3d` Form body's), and that cage
  // opened as an editable Form (`form.create`'s `kept_cage`), then edited
  // in Edit Form; a cage that does not map is refused in words.
  virtual bool hasKeptCage(const QString& /*body*/) const { return false; }
  virtual void openKeptCage(const QString& /*body*/) {}

  // Point clouds (mitcad#2240, MainWindowPointClouds.cpp): one moved in
  // Move Point Cloud's panel, from the Browser's Point Clouds.
  virtual void movePointCloud(const QString& /*name*/) {}

  // Exploded views (mitcad#2113, MainWindowExplode.cpp): a view opened in
  // the Explode panel (a new one when `name` is empty); a view shown
  // exploded in the 3D view (empty: the design assembled again); the one
  // shown (empty: none).
  virtual void openExplodeView(const QString& /*name*/) {}
  virtual void showExplodeView(const QString& /*name*/) {}
  virtual QString shownExplodeView() const { return QString(); }

  // Point cloud tools (mitcad#2516, MainWindowPointClouds.cpp): a tool's
  // panel (`insert.align_point_cloud`, `insert.filter_point_cloud`,
  // `insert.reconstruct_point_cloud`) opened on a cloud, from its row in
  // the Browser.
  virtual void startPointCloudTool(const QString& /*command*/, const QString& /*name*/) {}

  // Edit Options as a tool card (mitcad#2778, MainWindowComponentOptions.cpp,
  // commands/EditOptionsCommand.hpp): the card opened on what `target`
  // names (EditOptionsCard::target: the component, its name, the
  // occurrence, ...), from the Browser's gear and Edit Options….
  virtual void editComponentOptions(const QJsonObject& /*target*/) {}
  // Piping's panel on a placed pipe or fitting (mitcad#7161,
  // commands/BuildPipingCommand.hpp): whether it is offered for the
  // occurrence (a path from the root), and its edit.
  virtual bool editsPiping(const QString& /*occurrence*/) const { return false; }
  virtual void editPiping(const QString& /*occurrence*/) {}

  // The main window's commands from a window of the design's own
  // (mitcad#3177: Undo and Redo in Edit Parameters, a separate window the
  // main window's shortcuts do not reach): the keys the command `id` has
  // now (as configured, in the window's mode), and the command run as its
  // key runs it in the main window (Undo takes an open panel's own steps
  // first). No keys and nothing without a main window.
  virtual QList<QKeySequence> commandKeys(const QString& /*id*/) const { return {}; }
  virtual void runCommandByKey(const QString& /*id*/) {}

  // The design's tab chosen before an edit, or going to something of the
  // design, from a window of its own that stays visible beside another
  // design (mitcad#8100: Keep visible in the Parameters window), so that the
  // design that changes is the one in sight; nothing while it is shown.
  // Asked as the user makes the edit and called just before its command,
  // maybe a computation later: nothing then once another tab was chosen.
  virtual std::function<void()> showForEditLater() {
    return [] {};
  }

  // Set All to Transparent (mitcad#3286, MainWindowGroupSeeThrough.cpp,
  // framework/GroupSeeThrough.hpp): whether a Browser row's group is drawn
  // see-through, and that turned on or off; the view alone, the design's
  // Transparent settings and Undo as they are.
  virtual bool isGroupSeeThrough(const SeeThroughGroup& /*group*/) const { return false; }
  virtual void setGroupSeeThrough(const SeeThroughGroup& /*group*/, bool /*on*/) {}

  // How opaque inactive components are drawn (mitcad#8085,
  // MainWindowInactiveOpacity.cpp, framework/InactiveOpacity.hpp), in
  // percent: Preferences' Global opacity, a component's own by its uid
  // (none while it takes the global one), and that set or cleared (nullopt)
  // while the design is open; the view alone.
  virtual int globalOpacity() const { return InactiveOpacity::kDefault; }
  virtual std::optional<int> individualOpacity(const QString& /*component*/) const { return std::nullopt; }
  virtual void setIndividualOpacity(const QString& /*component*/, std::optional<int> /*percent*/) {}

  // The design's file (mitcad#3255: Edit Parameters keeps its grouping per
  // design across restarts by it); empty while the design has none.
  virtual QString designFile() const { return {}; }

  // Point Cloud Display (mitcad#3533, MainWindowPointCloudDisplay.cpp): a
  // cloud's panel of point size, colors, opacity and clip, from its Browser
  // row, also in a 2D sketch; whether its clip is on (none while it has no
  // clip given, or its panel is open), and the clip turned on or off. The
  // view alone for the window's session: the design, its points and Undo
  // as they are.
  virtual void editPointCloudDisplay(const QString& /*name*/) {}
  virtual std::optional<bool> pointCloudClipping(const QString& /*name*/) const { return std::nullopt; }
  virtual void setPointCloudClipping(const QString& /*name*/, bool /*on*/) {}

  // A dialog that previews a model command (mitcad#3715: Reorient Design):
  // as runModelCommand, but a refusal is left to the dialog to show (its
  // details; lastError()), not the message band, and a success puts no
  // earlier refusal right; the dialog's OK says it was applied
  // (commandApplied), which puts right the same command's earlier refusal
  // on the same target (docs/ui-conventions.md "The message band").
  virtual bool runPreviewCommand(const QJsonObject& command, QJsonObject* result = nullptr) {
    return runModelCommand(command, result);
  }
  virtual void commandApplied(const QJsonObject& /*command*/) {}
  // The library looks' texture sets on the internet (mitcad#4092): Edit
  // Appearances shows whether a look's is fetched and offers Fetch; null
  // where there are none (tests' hosts).
  virtual LibraryTextures* libraryTextures() { return nullptr; }
  // Play's view-only joint motion (mitcad#5279, MainWindowMovement.cpp):
  // whether components are shown moved along their joints, nothing kept,
  // and the Browser's Reset Pose that shows them where they are built
  // again.
  virtual bool playMotionShown() const { return false; }
  virtual void resetPlayMotion() {}
  // View › Fit's framing on items that are not the selection (mitcad#6964:
  // the row chosen in Dependencies): whether they have a shape where the
  // 3D view shows them (a hidden object's too; the root component: the
  // bodies shown), and the view framed to it, the selection and visibility
  // as they are; false when there is nothing to frame, as on a drawing's
  // sheet.
  virtual bool canFrameItems(const Selection& /*items*/) const { return false; }
  virtual bool frameItems(const Selection& /*items*/) { return false; }
};

} // namespace mitcad
