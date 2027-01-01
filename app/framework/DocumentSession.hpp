// SPDX-License-Identifier: MIT
#pragma once

#include <atomic>
#include <cstdint>
#include <deque>
#include <exception>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <utility>

#include <QElapsedTimer>
#include <QByteArray>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QTimer>
#include <QVector>

#include "DisplayMeshes.hpp"
#include "MacroRecorder.hpp"
#include "ModelWorker.hpp"
#include "KeptAnswers.hpp"
#include "QueryAnswer.hpp"
#include "Command.hpp"
#include "Selection.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad {

class CommandSession;

// A new, empty design (the bridge's new_design_document_in) in the default
// units for new designs (Preferences > General, GeneralSettings, mitcad#1036):
// the untitled design at the start, and New and Close
// (MainWindow::installEmptyDocument). Its unit is its initial state: no undo
// step, not modified. Its origin is shown when newDesignWithOrigin()
// (mitcad#1683).
rust::Box<Document> newDesignDocument();

// Gives the model Preferences › Design › Ground first component
// (mitcad#6033, GeneralSettings::groundFirstComponent) for the whole
// process: at start and when the preference changes (the Preferences,
// Restore Defaults, an imported settings file). A command that places a
// component in an empty root then grounds it in its undo step.
void applyGroundFirstComponent();

// Whether a new design opens with its origin shown (mitcad#1683), seen from
// the default view, a few degrees off the isometric one (mitcad#1698,
// mitcad#1809): yes, unless MITCAD_NEW_DESIGN_VIEW=0, the start the UI tests
// were written for (the exact isometric view, the origin hidden; the UI test
// libraries set it). A design read from a file keeps the origin it saved
// either way.
bool newDesignWithOrigin();

// Shows a new design's origin as it opens, when newDesignWithOrigin(): the
// Origin folder's light bulb on, with no undo step and no new revision, so
// the design stays unmodified (set_origin_visible with `opening`).
void showNewDesignOrigin(Document& document);

// One document and its computation, independent of the window toolkit.
// Both the Qt presentation and the AppKit presentation use this owner;
// neither keeps a second document or model worker behind its controls.
class DocumentSession : public QObject {
  Q_OBJECT

public:
  enum class Mode { Idle, PickPlane, Sketch, Command };
  enum class JobLog { Always, WhenSlow };

  // Transitional storage access for the existing Qt host. References to
  // these fields keep its workflows intact while ownership lives here.
  struct State {
    explicit State(bool demo);
    rust::Box<Document> document;
    Selection selection;
    Selection isolation;
    Mode mode = Mode::Idle;
    bool originShown = false;
    QJsonValue section;
    QString filePath;
    QString documentName;
    // The name of a new design by the preference Name of a new design
    // (mitcad#8218), which it shows while it has neither a file nor a
    // documentName of its own: the pattern it was read with, what that gave,
    // and the name, the same or with _2, _3, … Empty without a pattern.
    struct ProposedName {
      QString pattern;
      QString base;
      QString name;
    };
    ProposedName proposed;
    // The design's name: its file's, its own, the proposed one, or Untitled.
    QString shownName() const;
    QString projectDir;
    std::optional<QString> recoveredDigest;
    struct VersionBase {
      QString path;
      QString file;
      QString head;
    };
    std::optional<VersionBase> versionBase;
    QString renamedFrom;
    bool changeNoted = false;
    QString lastError;
    // The same refusal as the model gave it, with its places' tail
    // (mitcad#1897): what the MCP passes on, split into its short cause,
    // its detail and its places (core/mcp, split_error).
    QString lastModelError;
    // What that refusal is about (mitcad#3715, MessageLog::commandSubject):
    // the same command's success on the same target puts it right; empty
    // for a refusal that has a subject of its own (a parameter's) or none.
    QString lastErrorSubject;
    bool lastCancelled = false;
    QPointer<CommandSession> activeCommand;
    bool commandInSketch = false;
    QString lastCommand;
    // The sketch command started last (mitcad#2659): a sketch tool or a
    // sketch panel of the SKETCH tab, which the sketch's context menu
    // offers as Repeat; kept apart from lastCommand, the model's.
    QString lastSketchCommand;
    // The drawing tool started last (mitcad#4632): a command of the DRAWING
    // or CUT SHEET tab, which Repeat starts while a drawing is open.
    QString lastDrawingCommand;
    // By command id: the panel's settings of its last new feature's OK,
    // which Repeat starts from (mitcad#1686).
    QHash<QString, PanelSettings> repeatSettings;
    std::function<void(bool committed)> commandFinished;
    bool sketchExisting = false;
    int sketchEnterDepth = 0;
    int sketchRestoreMarker = -1;
    QString sketchOccurrence; // where sketch mode shows the sketch's component (mitcad#505)
    // The document's revision as the sketch was entered (mitcad#1623): the
    // same revision means nothing changed in it, so Esc leaves it; and
    // whether Esc already said how to leave a changed one.
    qint64 sketchEnterRevision = -1;
    bool sketchEscHinted = false;
    // The undo label of a new sketch's creation when it was the last step
    // as the sketch was entered ("Add Sketch2"); empty for an edited
    // sketch. Finish Sketch merges the sketch's steps into it, and Cancel
    // Sketch takes it back with them (mitcad#2225).
    QString sketchCreation;
    // What was typed into the palette's name field (mitcad#6699), which
    // Finish Sketch gives the sketch; none while it was not touched.
    std::optional<QString> sketchNameTyped;
  };

  struct Snapshot {
    QJsonObject document;
    Selection selection;
    Mode mode = Mode::Idle;
    QString filePath;
    QString name;
    bool busy = false;
    bool modified = false;
    bool canUndo = false;
    bool canRedo = false;
    QString lastError;
    bool lastCancelled = false;
  };

  struct AsyncResult {
    QJsonObject answer;
    QString error;
    bool cancelled = false;
    // queriesAsync: something may have changed the document since the job
    // began (a job that gave way to a command is told of its end after that
    // command, mitcad#7910): its answers are of the document before.
    bool modelChanged = false;
    bool succeeded() const { return error.isEmpty() && !cancelled; }
  };

  using Job = std::function<void(ModelJob&)>;
  // Legacy callers remain synchronous, but the presentation decides how
  // it waits and shows progress. The native frontend may instead use the
  // asynchronous command/preview entry points without a nested loop.
  using WaitHandler = std::function<void(const QString&, ModelJob&, const QElapsedTimer&, bool& logged)>;
  using Completion = std::function<void(const AsyncResult&)>;
  using InspectionTask = std::function<Inspection(const Document&)>;
  using InspectionCompletion = std::function<void(const Inspection&, const AsyncResult&)>;

  explicit DocumentSession(bool demo = false, QObject* parent = nullptr);
  ~DocumentSession() override;

  State& state() { return m_state; }
  const State& state() const { return m_state; }
  Snapshot snapshot() const;
  bool busy() const { return m_job != nullptr; }
  // The job running is queriesAsync's, which gives way to any use of the
  // document (the selection card's reads, mitcad#4944).
  bool readsGiveWay() const;
  // A job holds the model that does not give way at once: busy, except
  // while only readsGiveWay's job runs (a window's modelBusy). One that is
  // giving way already holds it: what comes from the event loop while the
  // first caller waits for it (a panel's preview timer) waits for the idle
  // point, as during any job (mitcad#6716).
  bool holdsModel() const;
  // A read of the document would be refused now: a job runs that does not
  // give way (yieldBackgroundJob), or one that is giving way already
  // (mitcad#6114, a window's modelHeld).
  bool refusesReads() const;
  // The running job's name as the log names it ("set_marker", "preview",
  // "display"; mitcad#5649: what a panel's preview waited for), empty when
  // none runs.
  QString jobLabel() const;
  bool asynchronousJob() const { return m_async != nullptr; }
  ModelWorker& worker() const { return *m_worker; }
  ModelJob* activeJob() const { return m_job; }
  const Document& idleDocument() const;
  QJsonValue query(const QJsonObject& request) const;
  std::shared_ptr<geometry::Shape> bodyShape(const QString& uid) const;
  std::shared_ptr<geometry::Shape> previewBodyShape(const std::string& uid) const;
  std::shared_ptr<geometry::Shape> previewToolShape() const;
  // What the preview removes of a body, by its place in the report's
  // `removed_material` (mitcad#6251), or null.
  std::shared_ptr<geometry::Shape> previewRemovedShape(std::size_t index) const;
  int undoDepth() const;
  bool modified() const;
  // The `document` query's answer as the last change left it (notifyChanged):
  // nothing is asked of the model, so it is there while a job runs too.
  const QJsonObject& documentInfo() const { return m_documentInfo; }
  // One process-wide model-cache budget, divided among its live sessions.
  // Busy models receive their new share once their worker releases them.
  qint64 memoryCacheMegabytes() const;
  static void refreshMemoryCacheBudgets();

  void setWaitHandler(WaitHandler handler) { m_waitHandler = std::move(handler); }
  // Whether the UI thread may run its event loop now while a job that
  // gives way stops (yieldBackgroundJob, mitcad#3826): not inside a frame
  // of the view, where it waits without one. Unset: always.
  void setEventsWhileYielding(std::function<bool()> allowed) { m_eventsWhileYielding = std::move(allowed); }
  // Called on the session's thread before every job starts, while the
  // document is still the caller's: what reads the bodies on another
  // thread stops there (Section Analysis' rounds, mitcad#438), as a job
  // may write into their shapes (the meshes of new bodies that share their
  // faces).
  void setBeforeJob(std::function<void()> hook) { m_beforeJob = std::move(hook); }
  bool runJob(const QString& label, const QString& stage, const Job& job, JobLog log = JobLog::Always);
  // runJob for a job that only reads the document (a sketch read for sketch
  // mode, mitcad#6364): the reads kept while the model stays as it is
  // (keptRead) stay.
  bool runReadJob(const QString& label, const QString& stage, const Job& job, JobLog log = JobLog::Always);
  // Whether the job busyChanged tells of, its start or its end, is
  // runReadJob's: it changes nothing the view shows (mitcad#6489).
  bool jobOnlyReads() const { return m_jobOnlyReads; }
  QJsonObject command(const QJsonObject& request);
  // A preview's bodies are meshed for display in `tier`: the interactive
  // one's stand-ins, refined later (mitcad#635), or the final one at once
  // (an edit's first preview, mitcad#5492).
  QJsonObject preview(const QByteArray& request, const QString& name, DisplayTier tier = DisplayTier::Interactive);
  // Returns false if a job is already running. Completion always runs on
  // the session's thread and is dropped if its context has been destroyed.
  bool commandAsync(const QJsonObject& request, QObject* context, Completion completion);
  // A command that changes only the document's runtime state, never the
  // design (a hanging Flex item's step, flex.hang_step, mitcad#1713, many
  // times a second): on the worker without anything shown or done around
  // it (no wait, progress, "Computing" line, display meshes, busyChanged,
  // changed, jobFinished or document query; the model's time in a "Timing
  // runtime command" line). While it runs the session is busy, but it
  // gives way to any other job (waited for, not cancelled: runJob,
  // startAsync, yieldBackgroundJob), and the UI thread's reads wait for
  // it (idleDocument); its completion is then queued. False when a job
  // runs or the session computes in place.
  bool runtimeCommandAsync(const QJsonObject& request, QObject* context, Completion completion);
  // A runtime command in flight is waited for and ended (its completion
  // queued); true when no job runs afterwards.
  bool yieldRuntimeJob();
  // Calls wait for the idle point (whenIdle).
  bool idleCallsWaiting() const { return !m_idleCalls.empty(); }
  bool previewAsync(const QByteArray& request, const QString& name, QObject* context, Completion completion,
                    DisplayTier tier = DisplayTier::Interactive);
  bool inspectionAsync(const QString& name, QObject* context, InspectionTask task,
                       InspectionCompletion completion);
  // Model commands that change nothing (an export's plan) as one job named
  // `label`, off the UI thread and without a progress dialog or a wait
  // (mitcad#1121: Send to Slicer's bed plan while its panel is open):
  // `task` runs on the worker, gets each command's answer from `command`
  // (which throws as the model refuses) and returns the job's answer.
  // Nothing is meshed for the view. As commandAsync otherwise.
  using CommandRunner = std::function<QJsonObject(const QJsonObject&)>;
  using CommandTask = std::function<QJsonObject(const CommandRunner& command)>;
  bool commandTaskAsync(const QString& label, const QString& stage, CommandTask task, QObject* context,
                        Completion completion);
  // A query that may take long (the sketch Dimension tool's body geometry
  // out of the plane, mitcad#1656) as one job named `label`, off the UI
  // thread and without a progress dialog or a wait: `read` gets its answer
  // on the worker, to turn it into what the caller keeps there too. The job
  // gives way as commandTaskAsync's does (yieldBackgroundJob): a cancelled
  // result means it was not read. As commandAsync otherwise.
  using QueryRead = std::function<void(const QJsonValue& answer)>;
  bool queryAsync(const QString& label, const QJsonObject& request, QueryRead read, QObject* context,
                  Completion completion);
  // Several reads as one such job (the selection card's measurements,
  // mitcad#4944): `read` gets each request's answer on the worker with its
  // index, in order, or the model's refusal of it as `error` (the job goes
  // on with the next). The job gives way as queryAsync's does: a cancelled
  // result then, after the reads `read` was given, also the one that was
  // answered in full although the job was asked to stop meanwhile
  // (mitcad#7910: dropped, it was measured again from the start). The
  // result says whether the document may have changed since
  // (AsyncResult::modelChanged). As queryAsync otherwise,
  // except that it gives way to anything (readsGiveWay): a window's
  // modelBusy does not count it, and every use of the document stops it
  // first (idleDocument, runJob, startAsync, runtimeCommandAsync,
  // clearPreview, markSaved), so a pick's measurements never hold up what
  // comes after the pick.
  using QueriesRead = std::function<void(int index, const QJsonValue& answer, const QString& error)>;
  bool queriesAsync(const QString& label, const QVector<QJsonObject>& requests, QueriesRead read, QObject* context,
                    Completion completion);
  // A read of the document that is more than one query's answer (a placed
  // component with its threads modeled, mitcad#7715): `read` runs on the
  // worker, keeps what the caller wants of it and returns the shapes it read
  // for the view, which the job then meshes (the final tier). The job gives
  // way as queriesAsync's does, also while it meshes; an error is the
  // result's.
  using DocumentRead = std::function<DisplayShapes(const Document& document)>;
  bool readAsync(const QString& label, DocumentRead read, QObject* context, Completion completion);
  // Such a job gives way to what the UI thread must do at once while it
  // runs (a window beside Send to Slicer's panel that changes or reads the
  // design, mitcad#1121): cancelled and waited for, its end handled now
  // ("Computing <label> cancelled after …"), its completion queued after
  // the caller's work (cancelled; the caller plans again), also when that
  // work is a job whose wait runs the event loop (mitcad#7052: a bed plan
  // done just then showed its answer in that wait). Any other job
  // stays. True when no job runs afterwards. runJob gives way so too.
  // The wait (mitcad#3826) blocks the UI thread only for runJob's first
  // 50 ms; a worker that takes longer to stop is waited for as runJob's
  // job is (the wait handler: no user input, then the progress dialog), so
  // the window keeps drawing and answering. Meanwhile the job is not ended
  // by its own completion, and a second caller (a timer, a queued call)
  // meets a busy model (false) instead of waiting inside the first one.
  // The completion gets a cancelled result also when the job's work had
  // just ended (mitcad#7183): it runs while the caller's own job may
  // compute, so it reads nothing of the document and asks again through
  // whenIdle.
  bool yieldBackgroundJob();
  // Whether the job waited for is a model command whose bodies the view
  // draws when it ends (command(), mitcad#6088).
  bool jobDrawsBodies() const { return m_jobDrawsBodies; }
  // Meshes `bodies` (refinableShapes of a preview's stand-ins) in the
  // view's final tier in a job of their own, which computes nothing in the
  // model and changes no revision and no undo step (DisplayMeshes.hpp,
  // mitcad#635): their stand-ins are dropped once they are meshed to the
  // end, so the view draws them. True when all were.
  bool refineDisplay(const DisplayShapes& bodies);
  bool refineDisplayAsync(const DisplayShapes& bodies, QObject* context, Completion completion);
  // The shown bodies meshed again for display with the view's options as
  // they are now (remeshForDisplay, mitcad#879: the small circles' choice
  // changed), in a job of their own that computes nothing in the model. On
  // completion, with no job running, the bodies are given the new meshes
  // (giveRemeshed) and `completion` gets how many took them, before the
  // caller draws them again. False when a job runs.
  using RemeshCompletion = std::function<void(std::size_t given, const AsyncResult&)>;
  bool remeshDisplayAsync(QObject* context, RemeshCompletion completion);
  void clearPreview();
  void markSaved();
  void cancelJob();
  // Asks the job of an …Async call to stop when it is the one named `label`
  // that `context` started, in whichever session (mitcad#8169: a drawing
  // view's preview nobody places any longer); any other job, also one that
  // took its place, stays. Not waited for: its completion gets a cancelled
  // result. False when that job does not run.
  static bool cancelAsync(const QString& label, const QObject* context);
  void whenIdle(QObject* context, std::function<void()> call);
  void setSelection(const Selection& selection);
  void setMode(Mode mode);
  // Publish mutations made by the compatibility host after a workflow.
  void notifyChanged();
  // The rolled-back features evaluated in the background (mitcad#1267,
  // docs/architecture.md "Background evaluation"): at the idle point after
  // a job, with no command or sketch open and the marker before the end of
  // the timeline, a fork of the document evaluates the features after the
  // marker on a thread of its own at a low priority, and the document
  // adopts its results when it ends. A job stops it first (cancelled and
  // waited for, what it evaluated by then adopted); a command or a sketch
  // that opens cancels it at once through this, `reason` naming it in the
  // log line ("Background evaluation cancelled by <reason> after ...").
  void cancelBackgroundEvaluation(const QString& reason);
  // Throws ModelBusy once when the UI driver armed this step, as a read there
  // does while a job has the model (CommandHost::testStep).
  void testStep(const QString& step);
  bool backgroundEvaluationRunning() const { return m_background != nullptr; }
  // Tools › Macro (mitcad#2245): command() and commandAsync() note each
  // command the model accepted; while recording, macroStepRecorded tells
  // the ones kept (MacroRecorder::recordable).
  MacroRecorder& macro() { return m_macro; }
  const MacroRecorder& macro() const { return m_macro; }

  // Reads of the model kept while it stays as it is (mitcad#5649): the
  // answer to a request (its compact JSON) read once is given again until
  // anything may have changed the document (a job of any kind starts, a
  // background evaluation's results are adopted, the preview is cleared,
  // the document is another). Only for reads whose answer depends on
  // nothing but the document: profilesRead, and a dense sketch's `sketch`
  // query (MainWindow::query, for its edit's prepareSketch; mitcad#6489).
  std::optional<QueryAnswer> keptRead(const QByteArray& request) const;
  void keepRead(const QByteArray& request, const QueryAnswer& answer);
  // The state those reads are of, for what else is worked out from the
  // model's answers and kept (CommandContext::modelState, mitcad#6628);
  // none while a job runs.
  std::optional<CommandContext::ModelState> modelState() const;
  // The `profiles` read with each region's hash, which a refresh makes
  // twice (the snapshot and the profiles shown, MainWindow::showProfiles):
  // kept (keptRead), and read in the job of a command that rolls the
  // timeline (set_marker, undo, redo) while it meshes the bodies, as the
  // window refreshes everything after it (a dense design's edit: 0.3 to
  // 0.45 s on the window's thread after its roll-back).
  static const QJsonObject& profilesRead();
  // What the caller does once a command has run (mitcad#6624), so that the
  // command's job reads ahead for a refresh that comes at once, and only
  // for that one:
  // - Unsaid: by the command's name. The refresh is read after a roll of
  //   the timeline (set_marker, undo, redo) and an edit (add_feature,
  //   edit_feature, merge_undo), whose callers refresh the window next.
  // - Refresh: the caller refreshes the window next, whatever the command
  //   (MainWindow::runModelCommand).
  // - Step: another command follows, so nothing is read ahead, nor are the
  //   Flat Patterns worked out, which that one may change again.
  // - LastStep: the last of several steps, which merge_undo may join: the
  //   Flat Patterns only.
  // A sketch's own commands, gravity's and a hanging item's never read
  // ahead (meshesForDisplay).
  enum class AfterCommand { Unsaid, Refresh, Step, LastStep };
  // Says it for the commands run while this lives.
  class AfterCommandScope {
  public:
    AfterCommandScope(DocumentSession& session, AfterCommand after)
        : m_session(session), m_before(std::exchange(session.m_afterCommand, after)) {}
    ~AfterCommandScope() { m_session.m_afterCommand = m_before; }
    AfterCommandScope(const AfterCommandScope&) = delete;
    AfterCommandScope& operator=(const AfterCommandScope&) = delete;

  private:
    DocumentSession& m_session;
    AfterCommand m_before;
  };
  // Whether the job of the command `name` reads the refresh after it, and
  // whether it works out the Flat Patterns it changed.
  static bool readsRefreshAfter(const QString& name, AfterCommand after);
  static bool keepsFlatPatterns(const QString& name, AfterCommand after);
  // What else that refresh reads, read in the same job (mitcad#5714: a
  // dense design's edit spent 0.14 s of its refresh on the window's thread
  // on them, framework/RollReads.hpp). `reads` is asked on the session's
  // thread before the job of a command a refresh follows
  // (readsRefreshAfter), with the command's name; its parts run in
  // the job after the command, each with the profiles' answer, and keep
  // what they read themselves: `besideMeshing` on the profiles' thread
  // while the job meshes the bodies, so it must read no body's shape (the
  // meshing writes into them); `afterMeshing` on the job's own thread once
  // the meshing and the edge copies ended. Neither runs when the profiles
  // could not be read, nor the second in a cancelled job. What a part
  // throws never fails the command: the refresh reads what is missing.
  struct RefreshReads {
    std::function<void(const Document& document, const QueryAnswer& profiles)> besideMeshing;
    std::function<void(const Document& document, const QueryAnswer& profiles)> afterMeshing;
  };
  void setRefreshReads(std::function<RefreshReads(const QString& command)> reads) {
    m_refreshReads = std::move(reads);
  }
  // Whether they read the document as it is now: they ran to their end in
  // the last job, nothing may have changed the document since (as
  // keptRead), and the event loop has not turned since, so that only the
  // refresh right after the command takes them.
  bool refreshReadsCurrent() const;

signals:
  void changed();
  void busyChanged(bool busy);
  void jobStarted(const QString& label, const QString& stage);
  void jobProgress(const QString& stage, quint64 position, quint64 total, qint64 elapsedMilliseconds);
  void jobFinished(const QString& label, bool cancelled, const QString& error);
  // A command kept by the macro being recorded: its name and how many steps
  // the recording has now (mitcad#2245).
  void macroStepRecorded(const QString& name, int count);

private:
  // A command the model accepted, for the macro being recorded.
  void noteForMacro(const QJsonObject& request);
  MacroRecorder m_macro;
  friend class TestDriver;
  // Armed only by the in-process UI driver, consumed on the worker once.
  QString m_testFailCommand;
  // The next testStep of this name fails (fail-model-step, mitcad#8175).
  QString m_testFailStep;
  // Runs before that step throws (fail-model-step panel-busy: a job takes the
  // model).
  std::function<void()> m_testBeforeFail;
  // The UI driver can hold an asynchronous preview before model work starts,
  // so input races depend on the worker's state rather than the host's speed.
  std::shared_ptr<std::atomic<bool>> m_testHoldPreview = std::make_shared<std::atomic<bool>>(false);
  // Keep a synchronous feature edit alive until the driver presses its
  // actual progress Cancel, independently of window-server/paint speed.
  std::shared_ptr<std::atomic<bool>> m_testHoldEdit = std::make_shared<std::atomic<bool>>(false);
  // Hold an asynchronous display meshing (a preview's refinement) until the
  // driver lets it go, also through a cancel: another job a command panel's
  // next preview waits for (mitcad#2118).
  std::shared_ptr<std::atomic<bool>> m_testHoldDisplay = std::make_shared<std::atomic<bool>>(false);
  // Hold a read off the UI thread (queryAsync, the sketch's body geometry)
  // until the driver lets it go, also through a cancel: a read that gives
  // way slowly (mitcad#3826).
  std::shared_ptr<std::atomic<bool>> m_testHoldQuery = std::make_shared<std::atomic<bool>>(false);
  // Hold a read that is waited for with the window running (runReadJob, the
  // body edges in the sketch plane) before the model's work until the driver
  // lets it go or it is cancelled (mitcad#7849).
  std::shared_ptr<std::atomic<bool>> m_testHoldRead = std::make_shared<std::atomic<bool>>(false);
  struct IdleCall {
    QPointer<QObject> context;
    std::function<void()> call;
  };
  struct AsyncJob;
  bool startAsync(const QString& label, const QString& stage, Job job,
                  std::shared_ptr<AsyncResult> result, QObject* context, Completion completion,
                  JobEffect effect = JobEffect::MayChange);
  void completeAsync();
  // completeAsync's work; with `queueCompletion` the completion runs later,
  // queued (yieldBackgroundJob).
  void finishAsync(bool queueCompletion);
  // A runtime command's end (runtimeCommandAsync): only its completion.
  bool runtimeJobRunning() const;
  void finishRuntimeJob(std::unique_ptr<AsyncJob> finished, const std::exception_ptr& error, bool queueCompletion);
  void runIdleCalls();
  void scheduleIdleCalls();
  void finishJob(const QString& label, bool cancelled, const QString& error);
  void waitWithoutPresentation(ModelJob& job);
  // The background evaluation (mitcad#1267): started at an idle point,
  // stopped (cancelled and waited for) before a job, ended on the
  // session's thread, where the document adopts what it evaluated when
  // `adopt` and no job runs.
  struct BackgroundEvaluation;
  void scheduleBackgroundEvaluation();
  void startBackgroundEvaluation();
  void stopBackgroundEvaluation(const QString& reason, bool adopt);
  void finishBackgroundEvaluation(bool adopt);

  State m_state;
  std::unique_ptr<ModelWorker> m_worker;
  ModelJob* m_job = nullptr;
  std::unique_ptr<AsyncJob> m_async;
  // The last preview's stand-ins (DisplayMeshes.hpp, mitcad#635): its
  // bodies hold them weakly, the view takes them from here.
  DisplayShapes m_standIns;
  WaitHandler m_waitHandler;
  std::function<bool()> m_eventsWhileYielding;
  std::function<void()> m_beforeJob;
  std::deque<IdleCall> m_idleCalls;
  bool m_idleCallsPosted = false;
  bool m_cacheBudgetPending = false;
  QTimer m_progressTimer;
  QJsonObject m_documentInfo;
  // The background evaluation's thread and its run (mitcad#1267); whether
  // an idle call to start one is queued; whether the last job was asked to
  // stop (its meshing may have left bodies the view meshes itself, so no
  // run starts after it); the document and revision of the last run that
  // went to the end (no new run for the same state).
  std::unique_ptr<ModelWorker> m_backgroundWorker;
  std::unique_ptr<BackgroundEvaluation> m_background;
  bool m_backgroundPending = false;
  bool m_lastJobCancelRequested = false;
  const Document* m_backgroundDoneDocument = nullptr;
  std::uint64_t m_backgroundDoneRevision = 0;
  // What may have changed the document since the session began (keptRead,
  // mitcad#5649): counted at the start of every job that does more than
  // read (JobEffect, mitcad#7018), at an adoption of a background
  // evaluation's results and at clearPreview; the kept reads go with each.
  void noteModelChange();
  KeptAnswers m_kept;
  bool m_jobDrawsBodies = false; // jobDrawsBodies()
  QString m_jobLabel; // runJob's job (jobLabel)
  bool m_nextJobReads = false; // runReadJob's, for the runJob it calls
  bool m_jobOnlyReads = false; // jobOnlyReads()
  // setRefreshReads, and m_kept.changes() as the last ones ended (0: none
  // that a refresh may take), with their document.
  std::function<RefreshReads(const QString& command)> m_refreshReads;
  AfterCommand m_afterCommand = AfterCommand::Unsaid; // AfterCommandScope
  quint64 m_refreshReadsAt = 0;
  const Document* m_refreshReadsOf = nullptr;
};

} // namespace mitcad
