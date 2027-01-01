// SPDX-License-Identifier: MIT
#include "DocumentSession.hpp"

#include <algorithm>
#include <chrono>
#include <cstdint>
#include <exception>
#include <future>
#include <optional>
#include <stdexcept>
#include <string>
#include <thread>
#include <utility>

#include <QCoreApplication>
#include <QEventLoop>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QList>
#include <QScopeGuard>
#include <QScopedValueRollback>
#include <QStringList>
#include <QtLogging>

#include "../files/NewDesignMaterial.hpp"
#include "../mcp/LogNames.hpp"
#include "AppSettings.hpp"
#include "BusyTurns.hpp"
#include "CommandSession.hpp"
#include "Diagnostics.hpp"
#include "EndingStep.hpp"
#include "ShutdownSteps.hpp"
#include "DisplayMeshes.hpp"
#include "Json.hpp"
#include "SavedState.hpp"
#include "ResultCache.hpp"
#include "platform/MacChrome.hpp"

namespace mitcad {
namespace {

constexpr std::chrono::milliseconds kBlockFor(50);

// The longest a test's file holds a job (MITCAD_TEST_JOB_HOLD).
constexpr int kLongestJobHoldMs = 120000;

// The background evaluation's label for the tests' delays
// (MITCAD_TEST_RECOMPUTE_DELAY_MS="background evaluation=…").
const QString& backgroundLabel() {
  static const QString label = QStringLiteral("background evaluation");
  return label;
}

// MITCAD_BACKGROUND_EVALUATION=0 turns the background evaluation off
// (mitcad#1267); computing inline (MITCAD_COMPUTE_INLINE) does too.
bool backgroundEvaluationEnabled() {
  static const bool enabled = qEnvironmentVariable("MITCAD_BACKGROUND_EVALUATION") != QLatin1String("0");
  return enabled && !computeInline();
}

// Sessions belong to the application thread; models in flight stay on
// their worker until whenIdle delivers the current share.
QList<DocumentSession*>& documentSessions() {
  static QList<DocumentSession*> sessions;
  return sessions;
}

// Whether a command's bodies are meshed for the view in its job (DisplayMeshes.hpp,
// mitcad#398): not for a sketch's own commands, which do not change them, nor
// for the commands of gravity and of a hanging Flex item (mitcad#1713: only
// the lock of a hanging item, flex.hang_lock, changes a body).
bool meshesForDisplay(const QString& name) {
  return !name.startsWith(QStringLiteral("sketch.")) && !name.startsWith(QStringLiteral("gravity.")) &&
         (!name.startsWith(QStringLiteral("flex.hang")) || name == QStringLiteral("flex.hang_lock"));
}

QString commandStage(QString name) {
  name.replace(QLatin1Char('_'), QLatin1Char(' ')).replace(QLatin1Char('.'), QLatin1Char(' '));
  if (!name.isEmpty()) {
    name[0] = name[0].toUpper();
  }
  return name;
}

} // namespace

struct DocumentSession::AsyncJob {
  ModelJob job;
  QString label;
  QElapsedTimer clock;
  std::shared_ptr<AsyncResult> result;
  QPointer<QObject> context;
  Completion completion;
  // A job in the background that gives way to the UI thread's own work
  // (commandTaskAsync, yieldBackgroundJob; mitcad#1121).
  bool yields = false;
  // A runtime command (runtimeCommandAsync, mitcad#1713): no presentation
  // at all, it is waited for rather than cancelled when it gives way.
  bool quiet = false;
  // Reads that give way to any use of the document (queriesAsync,
  // readAsync, readsGiveWay; mitcad#4944): cancelled as `yields` is.
  bool givesWayToAll = false;
  // Giving way now (yieldBackgroundJob, mitcad#3826): cancelled, and waited
  // for while the UI thread's events run; its end is the yield's, not its
  // own completion's.
  bool yielding = false;
  // A job that runs long logs where it is (mitcad#4673): the slow lines
  // logged so far, and when the user's cancel came (-1: none).
  int slowLines = 0;
  qint64 cancelledAt = -1;
};

namespace {

// When a job that still runs logs where it is (mitcad#4673): after 10 s,
// 30 s and a minute, then every minute.
qint64 slowLineAt(int line) {
  constexpr qint64 kFirst[] = {10000, 30000, 60000};
  return line < 3 ? kFirst[line] : 60000 * static_cast<qint64>(line - 1);
}

} // namespace

// A run of the rolled-back features (mitcad#1267): its control (the run's
// own monitor, cancelled from the session's thread), the run, made from the
// idle document on the session's thread, and what the log line says.
struct DocumentSession::BackgroundEvaluation {
  explicit BackgroundEvaluation(const Document& document) : run(document.background_run(job.control())) {}
  ModelJob job;
  rust::Box<BackgroundRun> run;
  QElapsedTimer clock;
  QString cancelledBy;
};

rust::Box<Document> newDesignDocument() {
  const QString units = GeneralSettings::load().newDesignUnits;
  // With the preferences' sketch display for new designs (mitcad#3618) as
  // its initial state; refused (it never should be), as before.
  const QString display = newDesignSketchDisplayText();
  // Its Component1:1 grounded by Ground first component (mitcad#6033).
  const bool groundFirst = GeneralSettings::load().groundFirstComponent;
  // Its root's default material (mitcad#6570).
  const QString material = newDesignMaterialKey();
  rust::Box<Document> document = [&units, &display, groundFirst, &material] {
    try {
      return new_design_document_with(rustStr(units.toUtf8()), rustStr(QByteArray()), rustStr(display.toUtf8()),
                                      groundFirst, rustStr(material.toUtf8()));
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("The new design's preferences were not taken: %1")
                                  .arg(logname::text(errorText(e)));
      return new_design_document_in(rustStr(units.toUtf8()));
    }
  }();
  qInfo().noquote() << QStringLiteral("New design sketch display: %1").arg(display);
  if (material != GeneralSettings::steelMaterial()) {
    qInfo().noquote() << QStringLiteral("New design with the default material %1").arg(material);
  }
  showNewDesignOrigin(*document);
  return document;
}

void applyGroundFirstComponent() {
  set_ground_first_component(GeneralSettings::load().groundFirstComponent);
}

bool newDesignWithOrigin() { return qEnvironmentVariable("MITCAD_NEW_DESIGN_VIEW").trimmed() != QLatin1String("0"); }

void showNewDesignOrigin(Document& document) {
  if (!newDesignWithOrigin()) {
    return;
  }
  try {
    document.command(rustStr(compactJson({{QStringLiteral("cmd"), QStringLiteral("set_origin_visible")},
                                          {QStringLiteral("visible"), true},
                                          {QStringLiteral("opening"), true}})));
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("The new design's origin was not shown: %1")
                                .arg(logname::text(errorText(e)));
  }
}

DocumentSession::State::State(bool demo) : document(demo ? new_demo_document() : newDesignDocument()) {}

DocumentSession::DocumentSession(bool demo, QObject* parent)
    : QObject(parent), m_state(demo), m_worker(std::make_unique<ModelWorker>()) {
  markSaved();
  m_state.document->set_result_store(rustStr(resultStoreDirectory().toUtf8()),
                                    rustStr(resultStoreBuildId().toUtf8()), rustStr(tr("Untitled").toUtf8()));
  documentSessions().append(this);
  refreshMemoryCacheBudgets();
  collectResultStoreGarbage();
  connect(m_worker.get(), &ModelWorker::jobDone, this, &DocumentSession::completeAsync, Qt::QueuedConnection);
  m_progressTimer.setInterval(100);
  connect(&m_progressTimer, &QTimer::timeout, this, [this] {
    if (!m_async || !m_job) {
      return;
    }
    const JobProgress progress = m_job->control().progress();
    const qint64 elapsed = m_async->clock.elapsed();
    emit jobProgress(m_job->stage(), static_cast<quint64>(progress.position),
                     static_cast<quint64>(progress.total), elapsed);
    // A job that runs long says where it is (mitcad#4673: a Cut's preview
    // ran for 20 minutes and its log did not say which step held it): its
    // phase, the feature computed and whether a cancel waits for it.
    if (m_job == &m_async->job && elapsed >= slowLineAt(m_async->slowLines)) {
      ++m_async->slowLines;
      const QString phase = m_async->job.phase();
      const QString feature =
          QString::fromUtf8(progress.feature.data(), static_cast<qsizetype>(progress.feature.size()));
      QString line = QStringLiteral("Computing %1: still running after %2 s: %3")
                         .arg(m_async->label)
                         .arg(elapsed / 1000)
                         .arg(phase.isEmpty() ? QStringLiteral("working") : phase);
      if (!feature.isEmpty()) {
        line += QStringLiteral(", feature %1 (%2 of %3)")
                    .arg(feature)
                    .arg(static_cast<qulonglong>(progress.position + 1))
                    .arg(static_cast<qulonglong>(progress.total));
      }
      if (m_async->cancelledAt >= 0) {
        line += QStringLiteral(", cancel requested %1 s ago").arg((elapsed - m_async->cancelledAt) / 1000);
      }
      qInfo().noquote() << line;
    }
  });
  QString startupError;
  if (!m_worker->ensureStarted(startupError)) {
    m_state.lastError = startupError;
    qWarning().noquote() << logname::text(startupError);
  }
  // The background evaluation's thread (mitcad#1267), started with its
  // first run at the lowest priority, so that it takes only what the
  // processors have left.
  m_backgroundWorker = std::make_unique<ModelWorker>(nullptr, [](QThread& thread) {
    thread.start(QThread::IdlePriority);
  });
  m_backgroundWorker->setObjectName(QStringLiteral("background evaluation"));
  connect(m_backgroundWorker.get(), &ModelWorker::jobDone, this, [this] {
    // (A job that started meanwhile ended the run already.)
    if (m_background && m_backgroundWorker->waitFor(std::chrono::milliseconds(0))) {
      finishBackgroundEvaluation(true);
    }
  }, Qt::QueuedConnection);
  notifyChanged();
}

DocumentSession::~DocumentSession() {
  // The shutdown's steps (mitcad#2275): lines only once MitCad quits.
  shutdown::step(QStringLiteral("document session: background evaluation stops"));
  m_progressTimer.stop();
  // The run holds a fork of the document: it stops before the document goes.
  stopBackgroundEvaluation(QStringLiteral("closing"), false);
  shutdown::step(QStringLiteral("document session: the job cancelled, the model worker stops"));
  cancelJob();
  // The worker must release the document before the owned job and model
  // are destroyed. Queued completions cannot run during this destruction.
  m_worker.reset();
  m_job = nullptr;
  m_async.reset();
  delete m_state.activeCommand;
  documentSessions().removeAll(this);
  refreshMemoryCacheBudgets();
  // Then its members: the background worker's thread ends, the document
  // is freed.
  shutdown::step(QStringLiteral("document session: background worker and document freed"));
}

qint64 DocumentSession::memoryCacheMegabytes() const {
  return std::max<qint64>(1, CacheSettings::load().memoryMegabytes / std::max<qsizetype>(1, documentSessions().size()));
}

void DocumentSession::refreshMemoryCacheBudgets() {
  for (DocumentSession* session : documentSessions()) {
    if (!session->busy()) {
      session->m_state.document->set_memory_cache_budget(static_cast<std::uint64_t>(session->memoryCacheMegabytes()));
    } else if (!session->m_cacheBudgetPending) {
      session->m_cacheBudgetPending = true;
      session->whenIdle(session, [session] {
        session->m_cacheBudgetPending = false;
        session->m_state.document->set_memory_cache_budget(static_cast<std::uint64_t>(session->memoryCacheMegabytes()));
      });
    }
  }
}

const Document& DocumentSession::idleDocument() const {
  if (busy() && readsGiveWay()) {
    // The selection card's reads (mitcad#4944): they stop for this read,
    // as for any other use of the document, and start again after it.
    const_cast<DocumentSession*>(this)->yieldBackgroundJob();
  }
  if (busy()) {
    if (!runtimeJobRunning()) {
      throw ModelBusy();
    }
    // A runtime command (runtimeCommandAsync): read once the worker has left
    // the document, its few milliseconds waited for without an event loop.
    while (!m_worker->waitFor(std::chrono::milliseconds(20))) {
    }
  }
  return *m_state.document;
}

QJsonValue DocumentSession::query(const QJsonObject& request) const {
  const QJsonDocument answer = parseJson(idleDocument().query(rustStr(compactJson(request))));
  return answer.isArray() ? QJsonValue(answer.array()) : QJsonValue(answer.object());
}

std::shared_ptr<geometry::Shape> DocumentSession::bodyShape(const QString& uid) const {
  return idleDocument().body_shape(uid.toStdString());
}

// A preview's body or tool as the view draws it: its stand-in of the
// interactive tier while it has one (DisplayMeshes.hpp, mitcad#635).
std::shared_ptr<geometry::Shape> DocumentSession::previewBodyShape(const std::string& uid) const {
  return displayShape(idleDocument().preview_body_shape(uid));
}

std::shared_ptr<geometry::Shape> DocumentSession::previewToolShape() const {
  return displayShape(idleDocument().preview_tool_shape());
}

std::shared_ptr<geometry::Shape> DocumentSession::previewRemovedShape(std::size_t index) const {
  return displayShape(idleDocument().preview_removed_shape(index));
}

int DocumentSession::undoDepth() const {
  return query({{QStringLiteral("query"), QStringLiteral("document")}}).toObject()
      .value(QStringLiteral("undo_depth")).toInt();
}

bool DocumentSession::modified() const {
  return query({{QStringLiteral("query"), QStringLiteral("document")}}).toObject()
      .value(QStringLiteral("modified")).toBool();
}

QString DocumentSession::State::shownName() const {
  if (!filePath.isEmpty()) {
    return QFileInfo(filePath).fileName();
  }
  if (!documentName.isEmpty()) {
    return documentName;
  }
  return proposed.name.isEmpty() ? QCoreApplication::translate("mitcad::MainWindow", "Untitled") : proposed.name;
}

DocumentSession::Snapshot DocumentSession::snapshot() const {
  Snapshot result;
  // During computation the cached info is the last committed state; no
  // document is read concurrently with the model worker.
  result.document = busy() ? m_documentInfo
                          : query({{QStringLiteral("query"), QStringLiteral("document")}}).toObject();
  result.selection = m_state.selection;
  result.mode = m_state.mode;
  result.filePath = m_state.filePath;
  result.name = m_state.shownName();
  result.busy = busy();
  result.modified = result.document.value(QStringLiteral("modified")).toBool();
  result.canUndo = !result.document.value(QStringLiteral("undo")).toString().isEmpty();
  result.canRedo = !result.document.value(QStringLiteral("redo")).toString().isEmpty();
  result.lastError = m_state.lastError;
  result.lastCancelled = m_state.lastCancelled;
  return result;
}

bool DocumentSession::runReadJob(const QString& label, const QString& stage, const Job& job, JobLog log) {
  m_nextJobReads = true;
  return runJob(label, stage, job, log);
}

bool DocumentSession::runJob(const QString& label, const QString& stage, const Job& job, JobLog log) {
  // This job's alone (runReadJob): taken before anything below may start
  // another one.
  const bool readsOnly = std::exchange(m_nextJobReads, false);
  // A job in the background gives way (mitcad#1121). None starts while a
  // long step on the UI thread lets the event loop turn (an open showing
  // its design, mitcad#5372): busy until the step's end.
  if (BusyTurns::turning() || (busy() && !yieldBackgroundJob())) {
    throw ModelBusy();
  }
  QString startupError;
  if (!computeInline() && !m_worker->ensureStarted(startupError)) {
    m_state.lastError = startupError;
    notifyChanged();
    throw std::runtime_error(startupError.toStdString());
  }
  // The background evaluation reads the bodies the job may write into (the
  // meshes of new bodies that share their faces): it stops first, and the
  // document takes what it evaluated by now (mitcad#1267).
  stopBackgroundEvaluation(QStringLiteral("job %1").arg(label), true);
  if (m_beforeJob) {
    m_beforeJob();
  }
  ModelJob state;
  state.setStage(stage);
  if (const int delay = testRecomputeDelay(label); delay > 0) {
    state.control().set_test_delay(static_cast<std::uint32_t>(delay));
  }
  bool logged = log == JobLog::Always;
  if (logged) {
    qDebug().noquote() << QStringLiteral("Computing %1 started").arg(label);
  }
  QElapsedTimer clock;
  clock.start();
  // The kept reads go when it may change the document (mitcad#5649).
  m_kept.jobStarts(readsOnly ? JobEffect::ReadsOnly : JobEffect::MayChange);
  m_jobLabel = label;
  m_job = &state;
  m_jobOnlyReads = readsOnly;
  emit busyChanged(true);
  emit jobStarted(label, stage);
  std::exception_ptr error;
  // The worker's own part (mitcad#4603): when it began the job and how long
  // the job took there, apart from the main thread's wait, which may draw
  // frames meanwhile. Written by the worker before it marks the job done,
  // read here after take().
  const auto posted = std::chrono::steady_clock::now();
  std::chrono::steady_clock::duration workerQueued{};
  std::chrono::steady_clock::duration workerWork{};
  double workerWaited = -1.0; // for a processor, in ms (mitcad#4899); -1: not known
  if (computeInline()) {
    try {
      job(state);
    } catch (...) {
      error = std::current_exception();
    }
    workerWork = std::chrono::steady_clock::now() - posted;
  } else {
    // For tests, a job made longer after its work (MITCAD_TEST_JOB_SLEEP_MS).
    const int extraMs = testJobSleep(label);
    // Or held before it: a feature's edit (hold-model-edit), a read waited
    // for (hold-model-read).
    const auto hold = label == QStringLiteral("edit_feature") ? m_testHoldEdit : readsOnly ? m_testHoldRead : nullptr;
    m_worker->post([&job, &state, hold, extraMs, posted, &workerQueued, &workerWork, &workerWaited] {
      while (hold && hold->load() && !state.control().is_cancelled()) {
        std::this_thread::sleep_for(std::chrono::milliseconds(1));
      }
      const auto began = std::chrono::steady_clock::now();
      workerQueued = began - posted;
      const double waitedFrom = timingLogged() ? processorWaitMs() : -1.0;
      const auto worked = [began, waitedFrom, &workerWork, &workerWaited] {
        workerWork = std::chrono::steady_clock::now() - began;
        if (const double waitedTo = waitedFrom >= 0.0 ? processorWaitMs() : -1.0; waitedTo >= 0.0) {
          workerWaited = waitedTo - waitedFrom;
        }
      };
      try {
        job(state);
      } catch (...) {
        worked();
        throw; // to take()
      }
      worked();
      if (extraMs > 0) {
        std::this_thread::sleep_for(std::chrono::milliseconds(extraMs));
      }
    });
    try {
      if (!m_worker->waitFor(kBlockFor)) {
        if (m_waitHandler) {
          m_waitHandler(label, state, clock, logged);
        } else {
          waitWithoutPresentation(state);
        }
      }
    } catch (...) {
      state.control().cancel();
      m_worker->take();
      m_lastJobCancelRequested = true;
      finishJob(label, true, QString());
      throw;
    }
    error = m_worker->take();
  }
  // A job the memory guard stopped (mitcad#1480) failed with its command's
  // error, which says why; it was not the user's cancel.
  const bool userCancel = state.control().is_cancelled() && state.control().cancel_reason().empty();
  // Also a cancel that stopped only the job's meshing (mitcad#1267).
  m_lastJobCancelRequested = userCancel;
  const bool cancelled = error && userCancel;
  QString failure;
  if (error && !cancelled) {
    try {
      std::rethrow_exception(error);
    } catch (const std::exception& exception) {
      failure = errorText(exception);
    } catch (...) {
      failure = tr("An unknown computation error occurred.");
    }
  }
  finishJob(label, cancelled, failure);
  if (cancelled) {
    qDebug().noquote() << QStringLiteral("Computing %1 cancelled after %2 ms").arg(label).arg(clock.elapsed());
    return false;
  }
  const auto inMs = [](std::chrono::steady_clock::duration span) {
    return std::chrono::duration<double, std::milli>(span).count();
  };
  if (logged) {
    qDebug().noquote() << QStringLiteral("Computing %1 done in %2 ms (%3 evaluated)")
                             .arg(label).arg(clock.elapsed())
                             .arg(static_cast<qulonglong>(state.control().progress().evaluated));
    // Whether the worker or the wait took the time (mitcad#4603): a job of
    // a few ms whose wait drew frames ends late on the main thread only.
    qDebug().noquote() << QStringLiteral("Computing %1: the worker began it after %2 ms and took %3 ms")
                             .arg(label)
                             .arg(inMs(workerQueued), 0, 'f', 2)
                             .arg(inMs(workerWork), 0, 'f', 2);
  }
  if (timingLogged()) {
    // Each job's own time next to the caller's "Timing command" line, which
    // includes the wait; with what a loaded machine kept the worker waiting
    // for a processor, where the system tells it (mitcad#4899).
    const QString waited = workerWaited >= 0.0 ? QStringLiteral(", waited for a processor %1 ms").arg(workerWaited, 0, 'f', 2)
                                               : QString();
    qDebug().noquote() << QStringLiteral("Timing worker: %1 ms, %2 (began after %3 ms%4)")
                              .arg(inMs(workerWork), 0, 'f', 2)
                              .arg(label)
                              .arg(inMs(workerQueued), 0, 'f', 2)
                              .arg(waited);
  }
  if (error) {
    std::rethrow_exception(error);
  }
  return true;
}

void DocumentSession::waitWithoutPresentation(ModelJob& job) {
  QEventLoop loop;
  const auto done = connect(m_worker.get(), &ModelWorker::jobDone, &loop, &QEventLoop::quit);
  QTimer ticker;
  ticker.setInterval(100);
  QElapsedTimer clock;
  clock.start();
  connect(&ticker, &QTimer::timeout, &loop, [this, &job, &clock] {
    const JobProgress progress = job.control().progress();
    emit jobProgress(job.stage(), static_cast<quint64>(progress.position),
                     static_cast<quint64>(progress.total), clock.elapsed());
  });
  ticker.start();
  while (!m_worker->waitFor(std::chrono::milliseconds(0))) {
    loop.exec(QEventLoop::ExcludeUserInputEvents);
    m_worker->waitFor(std::chrono::milliseconds(10));
  }
  disconnect(done);
}

const QJsonObject& DocumentSession::profilesRead() {
  static const QJsonObject request{{QStringLiteral("query"), QStringLiteral("profiles")},
                                   {QStringLiteral("hashes"), true}};
  return request;
}

QString DocumentSession::jobLabel() const {
  if (m_job == nullptr) {
    return QString();
  }
  return m_async != nullptr && m_job == &m_async->job ? m_async->label : m_jobLabel;
}

void DocumentSession::noteModelChange() { m_kept.modelChanged(); }

std::optional<QueryAnswer> DocumentSession::keptRead(const QByteArray& request) const {
  if (busy()) {
    return std::nullopt;
  }
  return m_kept.find(&*m_state.document, request);
}

void DocumentSession::keepRead(const QByteArray& request, const QueryAnswer& answer) {
  if (busy()) {
    return; // read while a job may change the document: not kept
  }
  m_kept.keep(&*m_state.document, request, answer);
}

std::optional<CommandContext::ModelState> DocumentSession::modelState() const {
  if (busy()) {
    return std::nullopt;
  }
  return CommandContext::ModelState{&*m_state.document, m_kept.changes()};
}

bool DocumentSession::refreshReadsCurrent() const {
  return !busy() && m_refreshReadsAt != 0 && m_refreshReadsAt == m_kept.changes() &&
         m_refreshReadsOf == &*m_state.document;
}

// Whether the window refreshes everything right after the command (a roll of
// the timeline, an edit), so that its job reads what the refresh shows
// (DocumentSession::profilesRead, mitcad#5649; RefreshReads, mitcad#5714,
// mitcad#6624).
bool DocumentSession::readsRefreshAfter(const QString& name, AfterCommand after) {
  if (!meshesForDisplay(name)) {
    return false;
  }
  switch (after) {
  case AfterCommand::Refresh:
    return true;
  case AfterCommand::Step:
  case AfterCommand::LastStep:
    return false;
  case AfterCommand::Unsaid:
    break;
  }
  static const QStringList followed{QStringLiteral("set_marker"),   QStringLiteral("undo"),
                                    QStringLiteral("redo"),         QStringLiteral("add_feature"),
                                    QStringLiteral("edit_feature"), QStringLiteral("merge_undo")};
  return followed.contains(name);
}

bool DocumentSession::keepsFlatPatterns(const QString& name, AfterCommand after) {
  return meshesForDisplay(name) && after != AfterCommand::Step;
}

QJsonObject DocumentSession::command(const QJsonObject& request) {
  const QString name = request.value(QStringLiteral("cmd")).toString();
  const QByteArray json = compactJson(request);
  rust::String answer;
  Document& document = *m_state.document;
  ScopedTiming timing("command");
  timing.setDetail(name);
  // The bodies the view will draw are meshed in the job (meshesForDisplay).
  const bool display = meshesForDisplay(name);
  // The profiles the refresh after a roll of the timeline or an edit reads
  // (mitcad#5649, mitcad#6624).
  const bool profiles = readsRefreshAfter(name, m_afterCommand);
  const bool flats = keepsFlatPatterns(name, m_afterCommand);
  const QByteArray profilesJson = profiles ? compactJson(profilesRead()) : QByteArray();
  std::optional<QueryAnswer> profilesAnswer;
  // And what else that refresh reads (mitcad#5714), asked while the
  // document is still this thread's.
  const RefreshReads refreshReads = profiles && m_refreshReads ? m_refreshReads(name) : RefreshReads{};
  bool refreshRead = false;
  // This job's start counts one change; another one by the time the read is
  // kept (a job started at this one's end) and the read is not kept.
  const quint64 changesBefore = m_kept.changes();
  // An export's plan (`plan`: what it would write, mitcad#1109: Send to
  // Slicer's bed face as its panel opens) is a job of its own name, apart
  // from an export that writes, so that logs and the tests' job delays
  // (MITCAD_TEST_JOB_SLEEP_MS=export=…, mitcad#888) tell them apart.
  const QString label = name == QStringLiteral("export") && request.value(QStringLiteral("plan")).toBool()
                            ? QStringLiteral("export plan")
                            : name;
  DisplayMeshing meshing;
  const QScopedValueRollback<bool> drawsBodies(m_jobDrawsBodies, display);
  const bool done = runJob(label, commandStage(name), [&document, &json, &answer, display, flats, &meshing,
                                                       &profilesJson, &profilesAnswer, &refreshReads,
                                                       &refreshRead](ModelJob& job) {
    // The bodies as the view shows them before the command: the meshes of
    // the faces it leaves as they were (mitcad#635).
    const DisplayShapes before = display ? shownBodyShapes(document) : DisplayShapes();
    {
      const AttachedJob attached(document, job);
      answer = document.command(rustStr(json));
      // The Flat Patterns it changed (mitcad#6624), which the refresh's
      // `sheet_bodies` query would unfold on the window's thread; a cancel
      // keeps none, and the query works them out.
      if (flats) {
        document.keep_flat_patterns();
      }
    }
    const DisplayShapes shown = display ? shownBodyShapes(document) : DisplayShapes();
    // The profiles read (mitcad#5649) on a thread of its own while this one
    // meshes the bodies and makes their edge copies, which read the bodies'
    // shapes only, never the document: from here until the read is taken
    // below, only that thread uses the document. Left unread (empty) when
    // the model refuses it.
    std::future<std::optional<QueryAnswer>> reading;
    if (!profilesJson.isEmpty()) {
      const Document* reader = &document;
      reading = std::async(std::launch::async, [reader, &profilesJson, &refreshReads]() -> std::optional<QueryAnswer> {
        std::optional<QueryAnswer> listed;
        try {
          QueryAnswer read = answerOf(reader->query(rustStr(profilesJson)));
          if (read.value.isArray()) {
            listed = std::move(read);
          }
        } catch (const std::exception&) {
          return std::nullopt;
        }
        if (listed && refreshReads.besideMeshing) {
          try {
            refreshReads.besideMeshing(*reader, *listed);
          } catch (...) {
            // The refresh makes what is missing.
          }
        }
        return listed;
      });
    }
    if (display) {
      meshing = meshForDisplay(shown, job, DisplayTier::Final, before);
      // Their edge copies too, off the window's thread (mitcad#5609).
      prepareEdgeCopies(shown, job, meshing);
    }
    if (reading.valid()) {
      profilesAnswer = reading.get();
    }
    // Only now, with the meshing over: these reads may measure the bodies'
    // shapes, which the meshing writes into (a cancelled one may go on in
    // the background).
    if (profilesAnswer && refreshReads.afterMeshing && !job.control().is_cancelled()) {
      try {
        refreshReads.afterMeshing(document, *profilesAnswer);
        refreshRead = true;
      } catch (...) {
        // The refresh reads it all, as before.
      }
    }
  }, JobLog::WhenSlow);
  if (!done) {
    throw ComputationCancelled();
  }
  timing.finish();
  logDisplayMeshing(meshing, name);
  QJsonObject result = parseObject(answer);
  if (profilesAnswer && m_kept.changes() == changesBefore + 1) {
    // For the refresh that follows (MainWindow::query), while nothing else
    // changes the document.
    keepRead(profilesJson, *profilesAnswer);
    if (refreshRead) {
      // Until the event loop turns: only the caller's own refresh takes them.
      m_refreshReadsAt = m_kept.changes();
      m_refreshReadsOf = &*m_state.document;
      QTimer::singleShot(0, this, [this, at = m_refreshReadsAt] {
        if (m_refreshReadsAt == at) {
          m_refreshReadsAt = 0;
        }
      });
    }
  }
  noteForMacro(request);
  return result;
}

void DocumentSession::noteForMacro(const QJsonObject& request) {
  if (m_macro.note(request)) {
    emit macroStepRecorded(request.value(QStringLiteral("cmd")).toString(), m_macro.count());
  }
}

QJsonObject DocumentSession::preview(const QByteArray& request, const QString& name, DisplayTier tier) {
  rust::String answer;
  DisplayMeshing meshing;
  Document& document = *m_state.document;
  ScopedTiming timing("preview");
  timing.setDetail(name);
  const bool done = runJob(QStringLiteral("preview"), tr("Preview of %1").arg(name),
                          [&document, &request, &answer, &meshing, tier](ModelJob& job) {
    {
      const AttachedJob attached(document, job);
      answer = document.preview(rustStr(request));
    }
    // The interactive tier: stand-ins (DisplayMeshes.hpp, mitcad#635); or
    // the final one, which the refinement would mesh next (mitcad#5492),
    // also for bodies of too many faces for stand-ins (mitcad#6402).
    const QJsonObject report = parseObject(answer);
    meshing = meshPreview(document, report, job, tier);
    // In the final tier the view draws the changed bodies themselves: their
    // edge copies too, off the window's thread (mitcad#5609).
    if (meshing.tier == DisplayTier::Final) {
      prepareEdgeCopies(previewChangedBodies(document, report), job, meshing);
    }
  }, JobLog::WhenSlow);
  m_standIns = meshing.standIns;
  if (!done) {
    throw ComputationCancelled();
  }
  timing.finish();
  logDisplayMeshing(meshing, QStringLiteral("preview"));
  QJsonObject result = parseObject(answer);
  noteFacesLeftOut(result, meshing);
  return result;
}

bool DocumentSession::commandAsync(const QJsonObject& request, QObject* context, Completion completion) {
  const QString name = request.value(QStringLiteral("cmd")).toString();
  const QByteArray json = compactJson(request);
  auto result = std::make_shared<AsyncResult>();
  Document* document = &*m_state.document;
  const bool display = meshesForDisplay(name); // as command()'s
  auto meshing = std::make_shared<DisplayMeshing>();
  const bool failForTest = !busy() && name == m_testFailCommand;
  if (failForTest) { m_testFailCommand.clear(); }
  const bool flats = keepsFlatPatterns(name, m_afterCommand);
  return startAsync(name, commandStage(name), [document, json, result, display, flats, meshing,
                                               failForTest](ModelJob& job) {
    if (failForTest) { throw std::runtime_error("Injected recovery command failure."); }
    const DisplayShapes before = display ? shownBodyShapes(*document) : DisplayShapes();
    {
      const AttachedJob attached(*document, job);
      result->answer = parseObject(document->command(rustStr(json)));
      if (flats) {
        document->keep_flat_patterns(); // as command()'s (mitcad#6624)
      }
    }
    if (display) {
      const DisplayShapes shown = shownBodyShapes(*document);
      *meshing = meshForDisplay(shown, job, DisplayTier::Final, before);
      prepareEdgeCopies(shown, job, *meshing); // as command()'s (mitcad#5609)
    }
  }, result, context, [this, request, meshing, name, completion = std::move(completion)](const AsyncResult& outcome) {
    logDisplayMeshing(*meshing, name);
    // The macro being recorded (mitcad#2245): what the model accepted.
    if (outcome.succeeded()) { noteForMacro(request); }
    if (completion) { completion(outcome); }
  });
}

bool DocumentSession::runtimeCommandAsync(const QJsonObject& request, QObject* context, Completion completion) {
  if (readsGiveWay()) {
    yieldBackgroundJob(); // the selection card's reads (mitcad#4944)
  }
  if (busy() || computeInline() || BusyTurns::turning()) {
    return false;
  }
  QString startupError;
  if (!m_worker->ensureStarted(startupError)) {
    return false;
  }
  const QString name = request.value(QStringLiteral("cmd")).toString();
  // As runJob: the background evaluation stops first (it starts again
  // after the next job of the design). Section Analysis' rounds go on: the
  // command writes into no body (a hanging item meshes copies of them).
  stopBackgroundEvaluation(QStringLiteral("job %1").arg(name), true);
  auto result = std::make_shared<AsyncResult>();
  Document* document = &*m_state.document;
  const QByteArray json = compactJson(request);
  m_async = std::make_unique<AsyncJob>();
  m_async->label = name;
  m_async->result = result;
  m_async->context = context;
  m_async->completion = std::move(completion);
  m_async->yields = true;
  m_async->quiet = true;
  m_async->clock.start();
  noteModelChange(); // as runJob's (mitcad#5649)
  m_job = &m_async->job;
  ModelJob* state = m_job;
  m_worker->post([document, json, result, state, name] {
    // The model's own time of each runtime command, in the debug log.
    ScopedTiming timing("runtime command");
    timing.setDetail(name);
    const AttachedJob attached(*document, *state);
    result->answer = parseObject(document->command(rustStr(json)));
  });
  return true;
}

bool DocumentSession::runtimeJobRunning() const { return m_async && m_async->quiet && m_job == &m_async->job; }

bool DocumentSession::yieldRuntimeJob() {
  // Reads that give way to anything (mitcad#4944) are stopped here too.
  if (readsGiveWay()) {
    return yieldBackgroundJob();
  }
  if (runtimeJobRunning()) {
    while (!m_worker->waitFor(std::chrono::milliseconds(20))) {
    }
    finishAsync(true);
  }
  return !busy();
}

bool DocumentSession::previewAsync(const QByteArray& request, const QString& name, QObject* context,
                                   Completion completion, DisplayTier tier) {
  auto result = std::make_shared<AsyncResult>();
  Document* document = &*m_state.document;
  auto meshing = std::make_shared<DisplayMeshing>();
  return startAsync(QStringLiteral("preview"), tr("Preview of %1").arg(name),
                    [document, request, result, meshing, tier](ModelJob& job) {
    // Its phases for the log of a preview that runs long (mitcad#4673).
    job.setPhase("building the feature");
    {
      const AttachedJob attached(*document, job);
      result->answer = parseObject(document->preview(rustStr(request)));
    }
    job.setPhase("meshing the preview for display");
    *meshing = meshPreview(*document, result->answer, job, tier);
    if (meshing->tier == DisplayTier::Final) {
      job.setPhase("copying the preview's edges for display");
      prepareEdgeCopies(previewChangedBodies(*document, result->answer), job, *meshing); // as preview()'s
    }
    job.setPhase("finishing");
    noteFacesLeftOut(result->answer, *meshing);
  }, result, context, [this, meshing, completion = std::move(completion)](const AsyncResult& outcome) {
    m_standIns = meshing->standIns;
    logDisplayMeshing(*meshing, QStringLiteral("preview"));
    if (completion) { completion(outcome); }
  });
}

bool DocumentSession::refineDisplay(const DisplayShapes& bodies) {
  DisplayMeshing meshing;
  Document& document = *m_state.document;
  const bool done = runJob(QStringLiteral("display"), tr("Meshing the bodies for display"),
                           [&document, &bodies, &meshing](ModelJob& job) {
    // The bodies shown give the faces the previewed command left as they
    // were (mitcad#635).
    meshing = meshForDisplay(bodies, job, DisplayTier::Final, shownBodyShapes(document), DisplayUse::Refinement);
  }, JobLog::WhenSlow);
  logDisplayMeshing(meshing, QStringLiteral("preview refinement"));
  return done && meshing.bodies + meshing.ready == bodies.size();
}

bool DocumentSession::refineDisplayAsync(const DisplayShapes& bodies, QObject* context, Completion completion) {
  auto result = std::make_shared<AsyncResult>();
  auto meshing = std::make_shared<DisplayMeshing>();
  Document* document = &*m_state.document;
  return startAsync(QStringLiteral("display"), tr("Meshing the bodies for display"),
                    [document, bodies, meshing](ModelJob& job) {
    *meshing = meshForDisplay(bodies, job, DisplayTier::Final, shownBodyShapes(*document), DisplayUse::Refinement);
    if (job.control().is_cancelled()) {
      throw ComputationCancelled();
    }
  }, result, context, [meshing, completion = std::move(completion)](const AsyncResult& outcome) {
    logDisplayMeshing(*meshing, QStringLiteral("preview refinement"));
    if (completion) { completion(outcome); }
  });
}

bool DocumentSession::remeshDisplayAsync(QObject* context, RemeshCompletion completion) {
  auto result = std::make_shared<AsyncResult>();
  auto remeshing = std::make_shared<DisplayRemeshing>();
  Document* document = &*m_state.document;
  const QString label = m_state.documentName.isEmpty() ? QStringLiteral("untitled") : m_state.documentName;
  return startAsync(QStringLiteral("display"), tr("Meshing the bodies for display"),
                    [document, remeshing](ModelJob& job) {
    *remeshing = remeshForDisplay(shownBodyShapes(*document), job);
    if (job.control().is_cancelled()) {
      throw ComputationCancelled();
    }
  }, result, context, [remeshing, label, completion = std::move(completion)](const AsyncResult& outcome) {
    // No job runs now: the bodies are this thread's to write.
    const std::size_t given = outcome.succeeded() ? giveRemeshed(*remeshing) : 0;
    if (!outcome.succeeded()) {
      remeshing->complete = false;
    }
    logRemeshing(*remeshing, given, label);
    if (completion) { completion(given, outcome); }
  });
}

bool DocumentSession::inspectionAsync(const QString& name, QObject* context, InspectionTask task,
                                      InspectionCompletion completion) {
  auto result = std::make_shared<AsyncResult>();
  auto inspection = std::make_shared<Inspection>();
  Document* document = &*m_state.document;
  return startAsync(QStringLiteral("inspection"), tr("Inspection of %1").arg(name),
                    [document, task = std::move(task), inspection](ModelJob& job) {
    const AttachedJob attached(*document, job);
    if (job.control().is_cancelled()) { throw ComputationCancelled(); }
    *inspection = task(*document);
    // Some direct OCCT measurements cannot interrupt midway. Discard
    // their result if the user cancelled or changed the inspection.
    if (job.control().is_cancelled()) { throw ComputationCancelled(); }
  }, result, context, [inspection, completion = std::move(completion)](const AsyncResult& outcome) {
    if (completion) { completion(*inspection, outcome); }
  });
}

bool DocumentSession::commandTaskAsync(const QString& label, const QString& stage, CommandTask task,
                                       QObject* context, Completion completion) {
  auto result = std::make_shared<AsyncResult>();
  Document* document = &*m_state.document;
  const bool started = startAsync(label, stage, [document, task = std::move(task), result](ModelJob& job) {
    {
      const AttachedJob attached(*document, job);
      result->answer = task([document](const QJsonObject& request) {
        const QByteArray json = compactJson(request);
        return parseObject(document->command(rustStr(json)));
      });
    }
    // A task that went on past a command the cancel stopped: cancelled all
    // the same (yieldBackgroundJob).
    if (job.control().is_cancelled()) {
      throw ComputationCancelled();
    }
  }, result, context, std::move(completion));
  if (started && m_async) {
    m_async->yields = true;
  }
  return started;
}

bool DocumentSession::queryAsync(const QString& label, const QJsonObject& request, QueryRead read,
                                 QObject* context, Completion completion) {
  auto result = std::make_shared<AsyncResult>();
  Document* document = &*m_state.document;
  const QByteArray json = compactJson(request);
  // For tests, held before the model's work until the driver lets it go,
  // also through a cancel (hold-model-query, mitcad#3826).
  const auto hold = m_testHoldQuery;
  const bool started = startAsync(label, label, [document, json, read = std::move(read), hold](ModelJob& job) {
    while (hold->load()) {
      std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    {
      const AttachedJob attached(*document, job);
      const QJsonDocument answer = parseJson(document->query(rustStr(json)));
      if (job.control().is_cancelled()) {
        throw ComputationCancelled();
      }
      read(answer.isArray() ? QJsonValue(answer.array()) : QJsonValue(answer.object()));
    }
    // Read past a cancel: given way all the same (yieldBackgroundJob).
    if (job.control().is_cancelled()) {
      throw ComputationCancelled();
    }
  }, result, context, std::move(completion), JobEffect::ReadsOnly);
  if (started && m_async) {
    m_async->yields = true;
  }
  return started;
}

bool DocumentSession::queriesAsync(const QString& label, const QVector<QJsonObject>& requests, QueriesRead read,
                                   QObject* context, Completion completion) {
  auto result = std::make_shared<AsyncResult>();
  Document* document = &*m_state.document;
  QVector<QByteArray> texts;
  texts.reserve(requests.size());
  for (const QJsonObject& request : requests) {
    texts << compactJson(request);
  }
  // Held as queryAsync's reads are (hold-model-query, mitcad#3826).
  const auto hold = m_testHoldQuery;
  // What the document was as the job began, for its end (modelChanged).
  struct Since {
    const Document* document = nullptr;
    quint64 changes = 0;
  };
  const auto since = std::make_shared<Since>();
  const auto told = [this, since, completion = std::move(completion)](const AsyncResult& outcome) {
    if (completion) {
      AsyncResult ended = outcome;
      ended.modelChanged = since->document != &*m_state.document || since->changes != m_kept.changes();
      completion(ended);
    }
  };
  const bool started = startAsync(label, label, [document, texts, read = std::move(read), hold](ModelJob& job) {
    while (hold->load()) {
      std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    const AttachedJob attached(*document, job);
    for (int index = 0; index < texts.size(); ++index) {
      if (job.control().is_cancelled()) {
        throw ComputationCancelled();
      }
      QJsonValue value;
      QString error;
      try {
        const QJsonDocument answer = parseJson(document->query(rustStr(texts.at(index))));
        value = answer.isArray() ? QJsonValue(answer.array()) : QJsonValue(answer.object());
      } catch (const std::exception& exception) {
        // A read the cancel stopped is not a refusal: it is read again.
        if (job.control().is_cancelled()) {
          throw ComputationCancelled();
        }
        error = errorText(exception);
        if (error.isEmpty()) {
          error = QStringLiteral("refused");
        }
      }
      // Handed over also when a cancel came meanwhile (mitcad#7910): the
      // document was this job's until now, so the answer is whole.
      read(index, value, error);
    }
  }, result, context, told, JobEffect::ReadsOnly);
  since->document = &*m_state.document;
  since->changes = m_kept.changes();
  if (started && m_async) {
    m_async->yields = true;
    m_async->givesWayToAll = true;
  }
  return started;
}

bool DocumentSession::readAsync(const QString& label, DocumentRead read, QObject* context, Completion completion) {
  auto result = std::make_shared<AsyncResult>();
  Document* document = &*m_state.document;
  // Held as queryAsync's reads are (hold-model-query, mitcad#3826).
  const auto hold = m_testHoldQuery;
  const bool started = startAsync(label, label, [document, read = std::move(read), hold](ModelJob& job) {
    while (hold->load()) {
      std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    DisplayShapes shapes;
    {
      const AttachedJob attached(*document, job);
      if (job.control().is_cancelled()) {
        throw ComputationCancelled();
      }
      shapes = read(*document);
    }
    // Read past a cancel: given way all the same (yieldBackgroundJob).
    if (job.control().is_cancelled()) {
      throw ComputationCancelled();
    }
    if (!shapes.empty()) {
      meshForDisplay(shapes, job, DisplayTier::Final);
      if (job.control().is_cancelled()) {
        throw ComputationCancelled();
      }
    }
  }, result, context, std::move(completion), JobEffect::ReadsOnly);
  if (started && m_async) {
    m_async->yields = true;
    m_async->givesWayToAll = true;
  }
  return started;
}

bool DocumentSession::readsGiveWay() const {
  return m_async && m_async->givesWayToAll && m_job == &m_async->job;
}

bool DocumentSession::holdsModel() const { return busy() && (!readsGiveWay() || m_async->yielding); }

bool DocumentSession::refusesReads() const {
  if (!busy()) {
    return false;
  }
  return !m_async || !m_async->yields || m_async->yielding || m_job != &m_async->job;
}

bool DocumentSession::yieldBackgroundJob() {
  if (!m_async || !m_async->yields || m_job != &m_async->job) {
    return !busy();
  }
  if (m_async->quiet) {
    return yieldRuntimeJob(); // a few milliseconds: waited for, not cancelled
  }
  // Asked again from inside the wait below (a timer, a queued call, a
  // test driver's step): that caller meets a busy model, as during any
  // job; the first caller's work comes first, once (mitcad#3826).
  if (m_async->yielding) {
    qDebug().noquote() << QStringLiteral("Computing %1: already giving way").arg(m_async->label);
    return false;
  }
  qDebug().noquote() << QStringLiteral("Computing %1: gives way after %2 ms").arg(m_async->label)
                           .arg(m_async->clock.elapsed());
  m_async->yielding = true;
  m_async->job.control().cancel();
  // The worker stops at the cancel (the test's job sleep too). The UI
  // thread waits for it without an event loop for runJob's first 50 ms;
  // a worker inside one long step (a body's edges listed by the kernel)
  // is waited for as runJob's job is (mitcad#3826: before, the window
  // stood still until it stopped, which a report saw for over 90 s).
  if (!m_worker->waitFor(kBlockFor)) {
    const QString label = m_async->label;
    // The wait's own time, not the job's (mitcad#6488): with the clock of a
    // job that had run for seconds, the progress dialog was due as the wait
    // began, and it took the window's keys away.
    QElapsedTimer clock;
    clock.start();
    ModelJob& job = m_async->job;
    if (m_eventsWhileYielding && !m_eventsWhileYielding()) {
      // Inside a frame of the view: no event loop there.
      qDebug().noquote() << QStringLiteral("Computing %1: waits to give way inside a frame").arg(label);
      while (!m_worker->waitFor(std::chrono::milliseconds(20))) {
      }
    } else {
      qDebug().noquote() << QStringLiteral("Computing %1: waits to give way").arg(label);
      bool logged = true; // its start was logged by startAsync
      if (m_waitHandler) {
        m_waitHandler(label, job, clock, logged);
      } else {
        waitWithoutPresentation(job);
      }
    }
  }
  finishAsync(true);
  return !busy();
}

bool DocumentSession::startAsync(const QString& label, const QString& stage, Job job,
                                 std::shared_ptr<AsyncResult> result, QObject* context, Completion completion,
                                 JobEffect effect) {
  if (BusyTurns::turning() || (busy() && !yieldRuntimeJob())) {
    return false; // as runJob (mitcad#5372)
  }
  QString startupError;
  if (!m_worker->ensureStarted(startupError)) {
    result->error = startupError;
    m_state.lastError = startupError;
    notifyChanged();
    // Complete the refused request normally, without entering the busy
    // state or leaving the frontend waiting for a nonexistent worker.
    QMetaObject::invokeMethod(this,
        [context = QPointer<QObject>(context), completion = std::move(completion), result] {
          if (context && completion) { completion(*result); }
        }, Qt::QueuedConnection);
    return true;
  }
  // As runJob (mitcad#1267).
  stopBackgroundEvaluation(QStringLiteral("job %1").arg(label), true);
  if (m_beforeJob) {
    m_beforeJob();
  }
  m_async = std::make_unique<AsyncJob>();
  m_async->label = label;
  m_async->result = std::move(result);
  m_async->context = context;
  m_async->completion = std::move(completion);
  m_async->job.setStage(stage);
  if (const int delay = testRecomputeDelay(label); delay > 0) {
    m_async->job.control().set_test_delay(static_cast<std::uint32_t>(delay));
  }
  m_async->clock.start();
  m_kept.jobStarts(effect); // as runJob's (mitcad#5649, mitcad#7018)
  m_job = &m_async->job;
  ModelJob* state = m_job;
  const auto hold = label == QStringLiteral("preview") ? m_testHoldPreview : nullptr;
  // A display meshing held through a cancel too (mitcad#2118).
  const auto holdDisplay = label == QStringLiteral("display") ? m_testHoldDisplay : nullptr;
  // For tests, a job made longer after its work, as runJob's
  // (MITCAD_TEST_JOB_SLEEP_MS, mitcad#1121: "bed plan=…").
  const int extraMs = testJobSleep(label);
  // Or held after its work while a file exists (MITCAD_TEST_JOB_HOLD).
  const QString holdFile = testJobHold(label);
  m_worker->post([job = std::move(job), state, hold, holdDisplay, extraMs, holdFile] {
    while (hold && hold->load() && !state->control().is_cancelled()) {
      std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    while (holdDisplay && holdDisplay->load()) {
      std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    job(*state);
    // Cut short by a cancel (a job that gives way, yieldBackgroundJob).
    for (int slept = 0; slept < extraMs && !state->control().is_cancelled(); slept += 10) {
      std::this_thread::sleep_for(std::chrono::milliseconds(10));
    }
    for (int held = 0; !holdFile.isEmpty() && held < kLongestJobHoldMs && !state->control().is_cancelled() &&
                       QFileInfo::exists(holdFile);
         held += 10) {
      std::this_thread::sleep_for(std::chrono::milliseconds(10));
    }
  });
  m_progressTimer.start();
  qDebug().noquote() << QStringLiteral("Computing %1 started").arg(label);
  emit busyChanged(true);
  emit jobStarted(label, stage);
  return true;
}

void DocumentSession::completeAsync() {
  // A job giving way is ended by yieldBackgroundJob once its wait is over,
  // with its completion queued after the caller's work (mitcad#3826): not
  // here, inside that wait, where the completion would run before it.
  if (m_async && m_async->yielding) {
    return;
  }
  finishAsync(false);
}

void DocumentSession::finishAsync(bool queueCompletion) {
  if (!m_async || !m_worker->waitFor(std::chrono::milliseconds(0))) {
    return;
  }
  const std::exception_ptr error = m_worker->take();
  std::unique_ptr<AsyncJob> finished = std::move(m_async);
  if (finished->quiet) {
    finishRuntimeJob(std::move(finished), error, queueCompletion);
    return;
  }
  m_progressTimer.stop();
  // As runJob: the memory guard's stop is an error (mitcad#1480).
  const bool userCancel =
      finished->job.control().is_cancelled() && finished->job.control().cancel_reason().empty();
  m_lastJobCancelRequested = userCancel;
  // A job that gave way is cancelled for its owner also when its work had
  // just ended (mitcad#7183): its completion runs inside the wait of the
  // job that took its place, where the answer is of the design before that
  // job and nothing may read the document.
  const bool gaveWay = !error && finished->yielding;
  finished->result->cancelled = gaveWay || (error && userCancel);
  if (error && !finished->result->cancelled) {
    try {
      std::rethrow_exception(error);
    } catch (const std::exception& exception) {
      finished->result->error = errorText(exception);
    } catch (...) {
      finished->result->error = tr("An unknown computation error occurred.");
    }
  }
  m_state.lastCancelled = finished->result->cancelled;
  m_state.lastError = finished->result->error;
  if (finished->result->cancelled) {
    qDebug().noquote() << QStringLiteral("Computing %1 cancelled after %2 ms")
                             .arg(finished->label).arg(finished->clock.elapsed());
  } else {
    // The UI test driver also balances failed jobs with this completion
    // line; failure details remain in jobFinished and the result.
    qDebug().noquote() << QStringLiteral("Computing %1 done in %2 ms (%3 evaluated)")
                             .arg(finished->label).arg(finished->clock.elapsed())
                             .arg(static_cast<qulonglong>(finished->job.control().progress().evaluated));
  }
  finishJob(finished->label, finished->result->cancelled, finished->result->error);
  if (queueCompletion) {
    // Given way to work the UI thread is doing now: the completion after it.
    // That work may be a job of its own, whose wait runs the event loop, and
    // the job that gave way may have been done just then (not cancelled):
    // its completion reads the document, so it waits for the idle point
    // (mitcad#7052).
    std::function<void()> complete = [context = finished->context, completion = std::move(finished->completion),
                                      result = finished->result] {
      if (context && completion) {
        completion(*result);
      }
    };
    QMetaObject::invokeMethod(
        this,
        [this, context = finished->context, complete = std::move(complete)] {
          if (busy()) {
            whenIdle(context, complete);
          } else {
            complete();
          }
        },
        Qt::QueuedConnection);
    return;
  }
  if (finished->context && finished->completion) {
    finished->completion(*finished->result);
  }
}

void DocumentSession::finishRuntimeJob(std::unique_ptr<AsyncJob> finished, const std::exception_ptr& error,
                                       bool queueCompletion) {
  // Nothing of the design changed: no busyChanged, changed, jobFinished,
  // document query or background evaluation; the calls that waited for
  // the idle point run (after the completion).
  m_job = nullptr;
  const auto idle = qScopeGuard([this] { scheduleIdleCalls(); }); // as finishJob (mitcad#8175)
  if (error) {
    try {
      std::rethrow_exception(error);
    } catch (const std::exception& exception) {
      finished->result->error = errorText(exception);
    } catch (...) {
      finished->result->error = tr("An unknown computation error occurred.");
    }
  }
  if (queueCompletion) {
    QMetaObject::invokeMethod(
        this,
        [context = finished->context, completion = std::move(finished->completion), result = finished->result] {
          if (context && completion) {
            completion(*result);
          }
        },
        Qt::QueuedConnection);
  } else if (finished->context && finished->completion) {
    finished->completion(*finished->result);
  }
}

void DocumentSession::finishJob(const QString& label, bool cancelled, const QString& error) {
  m_job = nullptr;
  // What waits for the idle point goes on also when something told of the
  // job's end fails (mitcad#8175).
  const auto idle = qScopeGuard([this] {
    m_jobOnlyReads = false;
    scheduleIdleCalls();
  });
  emit busyChanged(false);
  m_jobOnlyReads = false;
  notifyChanged();
  emit jobFinished(label, cancelled, error);
  scheduleBackgroundEvaluation();
}

// The background evaluation (mitcad#1267).

void DocumentSession::scheduleBackgroundEvaluation() {
  if (m_backgroundPending || !backgroundEvaluationEnabled()) {
    return;
  }
  m_backgroundPending = true;
  // After what else waited for the idle point: the session's idle point.
  whenIdle(this, [this] {
    m_backgroundPending = false;
    startBackgroundEvaluation();
  });
}

void DocumentSession::startBackgroundEvaluation() {
  if (busy() || m_background || m_lastJobCancelRequested || m_state.mode != Mode::Idle || m_state.activeCommand) {
    return;
  }
  // The document query of the state now (notifyChanged after the job): the
  // marker before the end, and a state no run went through to the end.
  const qint64 features = m_documentInfo.value(QStringLiteral("features")).toInteger();
  const qint64 marker = m_documentInfo.value(QStringLiteral("marker")).toInteger();
  const auto revision = static_cast<std::uint64_t>(m_documentInfo.value(QStringLiteral("revision")).toInteger());
  const Document* document = &*m_state.document;
  if (marker >= features || (document == m_backgroundDoneDocument && revision == m_backgroundDoneRevision)) {
    return;
  }
  auto background = std::make_unique<BackgroundEvaluation>(*m_state.document);
  if (background->run->is_empty()) {
    return; // only suppressed features after the marker
  }
  QString startupError;
  if (!m_backgroundWorker->ensureStarted(startupError)) {
    qWarning().noquote() << QStringLiteral("Background evaluation: %1").arg(logname::text(startupError));
    return;
  }
  if (const int delay = testRecomputeDelay(backgroundLabel()); delay > 0) {
    background->job.control().set_test_delay(static_cast<std::uint32_t>(delay));
  }
  const auto rolledBack = static_cast<qulonglong>(background->run->rolled_back());
  BackgroundRun* run = &*background->run;
  background->clock.start();
  m_background = std::move(background);
  m_backgroundWorker->post([run] {
    // Below the user's work on macOS too (the worker's own quality is the
    // model worker's).
    const mac::ThreadQualityScope quality(mac::ThreadQuality::Utility);
    run->run();
  });
  qDebug().noquote() << QStringLiteral("Background evaluation started: %1 features after the marker").arg(rolledBack);
}

void DocumentSession::cancelBackgroundEvaluation(const QString& reason) {
  if (!m_background || m_background->job.control().is_cancelled()) {
    return;
  }
  m_background->cancelledBy = reason;
  m_background->job.control().cancel();
}

void DocumentSession::stopBackgroundEvaluation(const QString& reason, bool adopt) {
  if (!m_background) {
    return;
  }
  cancelBackgroundEvaluation(reason);
  // The run stops at the cancel, inside the kernel's long operations too
  // (P7e); finishBackgroundEvaluation waits for it.
  finishBackgroundEvaluation(adopt);
}

void DocumentSession::finishBackgroundEvaluation(bool adopt) {
  if (!m_background) {
    return;
  }
  // Waits for the run to end (it has, unless a job or the session's end
  // stopped it).
  const std::exception_ptr error = m_backgroundWorker->take();
  const std::unique_ptr<BackgroundEvaluation> finished = std::move(m_background);
  const bool cancelled = finished->job.control().is_cancelled();
  const auto evaluated = static_cast<qulonglong>(finished->run->evaluated());
  const qint64 milliseconds = finished->clock.elapsed();
  if (!cancelled && !error) {
    m_backgroundDoneDocument = &*m_state.document;
    m_backgroundDoneRevision = finished->run->base_revision();
  }
  std::size_t adopted = 0;
  // Only while no job has the document (a job stops the run before it
  // starts); the document adopts nothing of another state.
  if (adopt && !error && !busy()) {
    adopted = m_state.document->adopt_background_run(std::move(finished->run));
    if (adopted > 0) {
      noteModelChange(); // new results (mitcad#5649)
    }
  }
  if (error) {
    try {
      std::rethrow_exception(error);
    } catch (const std::exception& exception) {
      qWarning().noquote() << QStringLiteral("Background evaluation failed: %1")
                                  .arg(logname::text(errorText(exception)));
    } catch (...) {
      qWarning().noquote() << QStringLiteral("Background evaluation failed");
    }
  } else if (cancelled) {
    qDebug().noquote() << QStringLiteral("Background evaluation cancelled by %1 after %2 ms: %3 features, adopted %4")
                              .arg(finished->cancelledBy.isEmpty() ? QStringLiteral("a stop") : finished->cancelledBy)
                              .arg(milliseconds)
                              .arg(evaluated)
                              .arg(static_cast<qulonglong>(adopted));
  } else {
    qDebug().noquote() << QStringLiteral("Background evaluation: %1 features in %2 ms, adopted %3")
                              .arg(evaluated)
                              .arg(milliseconds)
                              .arg(static_cast<qulonglong>(adopted));
  }
}

void DocumentSession::clearPreview() {
  if (busy() && !yieldRuntimeJob()) {
    throw ModelBusy();
  }
  m_state.document->clear_preview();
  noteModelChange(); // (mitcad#5649)
  m_standIns.clear();
}

void DocumentSession::markSaved() {
  if (busy() && !yieldRuntimeJob()) {
    throw ModelBusy();
  }
  // A refusal is logged, never thrown (mitcad#4281).
  markSavedState(*m_state.document, QStringLiteral("The design"));
}

void DocumentSession::cancelJob() {
  if (m_job) {
    // A job without a progress dialog (a feature preview, mitcad#634):
    // when it was asked to stop, as the dialog's Cancel logs it, so that
    // the time a cancel takes inside the kernel can be read (P7e).
    if (m_async && m_job == &m_async->job && !m_job->control().is_cancelled()) {
      qDebug().noquote() << QStringLiteral("Computing %1: cancel requested after %2 ms")
                               .arg(m_async->label).arg(m_async->clock.elapsed());
      m_async->cancelledAt = m_async->clock.elapsed();
    }
    m_job->control().cancel();
  }
}

bool DocumentSession::cancelAsync(const QString& label, const QObject* context) {
  for (DocumentSession* session : documentSessions()) {
    const auto& async = session->m_async;
    if (async && context != nullptr && session->m_job == &async->job && async->context.data() == context &&
        async->label == label) {
      session->cancelJob();
      return true;
    }
  }
  return false;
}

void DocumentSession::testStep(const QString& step) {
  if (m_testFailStep.isEmpty() || m_testFailStep != step) {
    return;
  }
  m_testFailStep.clear();
  qInfo().noquote() << QStringLiteral("Test step fails: %1").arg(step);
  if (const std::function<void()> before = std::exchange(m_testBeforeFail, nullptr)) {
    before();
  }
  throw ModelBusy();
}

void DocumentSession::whenIdle(QObject* context, std::function<void()> call) {
  m_idleCalls.push_back({QPointer<QObject>(context), std::move(call)});
  scheduleIdleCalls();
}

void DocumentSession::scheduleIdleCalls() {
  if (!busy() && !m_idleCalls.empty() && !m_idleCallsPosted) {
    m_idleCallsPosted = true;
    QTimer::singleShot(0, this, &DocumentSession::runIdleCalls);
  }
}

void DocumentSession::runIdleCalls() {
  m_idleCallsPosted = false;
  if (BusyTurns::turning()) {
    // Not inside a long step's turn of the event loop (an open showing its
    // design, mitcad#5372): at its end.
    BusyTurns::afterScope(this, QStringLiteral("idle calls"), [this] { scheduleIdleCalls(); });
    return;
  }
  while (!m_idleCalls.empty() && !busy()) {
    IdleCall next = std::move(m_idleCalls.front());
    m_idleCalls.pop_front();
    if (next.context) {
      // One that fails takes none of the others with it (mitcad#8175): they
      // waited for the next job's end, whenever that came, and with them a
      // panel's Close.
      endingStep(QStringLiteral("a call at the idle point"), next.call);
    }
  }
}

void DocumentSession::setSelection(const Selection& selection) {
  m_state.selection = selection;
  emit changed();
}

void DocumentSession::setMode(Mode mode) {
  if (m_state.mode != mode) {
    if (mode != Mode::Idle) {
      cancelBackgroundEvaluation(mode == Mode::Command ? QStringLiteral("a command") : QStringLiteral("a sketch"));
    }
    m_state.mode = mode;
    emit changed();
  }
}

void DocumentSession::notifyChanged() {
  if (!busy()) {
    m_documentInfo = query({{QStringLiteral("query"), QStringLiteral("document")}}).toObject();
  }
  emit changed();
}

} // namespace mitcad
