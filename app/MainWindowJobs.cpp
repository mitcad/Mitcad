// SPDX-License-Identifier: MIT
// Background computation (P7, docs/architecture.md): the main window
// presents progress while DocumentSession runs jobs on its model worker.
// The legacy Qt callers stay synchronous; the native frontend can also
// use the session's asynchronous command and preview entry points.
#include "MainWindow.hpp"

#include <algorithm>
#include <chrono>
#include <exception>
#include <memory>
#include <thread>

#include <QApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QPointer>
#include <QScopeGuard>
#include <QThread>
#include <QTimer>
#include <QtLogging>

#include "browser/BrowserController.hpp"
#include "browser/TimelineWidget.hpp"
#include "drawings/DrawingWorkspace.hpp"
#include "framework/BusyTurns.hpp"
#include "framework/Command.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/ComputeProgress.hpp"
#include "framework/JobDialogFocus.hpp"
#include "framework/Json.hpp"
#include "framework/ModelWorker.hpp"
#include "framework/TestSync.hpp"
#include "framework/ViewWait.hpp"
#include "framework/WaitCursor.hpp"
#include "files/LockController.hpp"
#ifdef MITCAD_MACOS_NATIVE_UI
#include "platform/NativeDialogs.hpp"
#endif

namespace mitcad {
namespace {

using std::chrono::milliseconds;

// Until then it draws while input waits in Qt's queue; a job that takes
// longer gets the progress dialog, and input goes to that.
constexpr qint64 kDialogAfterMs = 400;
// How often the progress is read meanwhile, and logged at most.
constexpr int kTickMs = 100;
constexpr qint64 kLogEveryMs = 200;
// How long a batch's dialog shown before a step on the UI thread is waited
// for to be drawn (showJobBatch).
constexpr qint64 kPaintWithinMs = 250;

QString featureOf(const JobProgress& progress) {
  return QString::fromUtf8(progress.feature.data(), static_cast<qsizetype>(progress.feature.size()));
}

// "57 of 196, Extrude6": the feature being computed.
QString positionOf(const JobProgress& progress) {
  const auto shown = static_cast<qulonglong>(std::min(progress.position + 1, progress.total));
  return QStringLiteral("%1 of %2, %3")
      .arg(shown)
      .arg(static_cast<qulonglong>(progress.total))
      .arg(featureOf(progress));
}

} // namespace

// Jobs behind one progress dialog (mitcad#5090, MainWindow::beginJobBatch).
struct JobBatch {
  QString stage;       // what the dialog says
  QElapsedTimer clock; // since the batch began
  QPointer<ComputeProgress> dialog;
  JobDialogFocus focus;    // where the input was when it showed
  ModelJob* job = nullptr; // the job waited for now
  bool cancelled = false;
};

void MainWindow::beginJobBatch(const QString& stage) {
  endJobBatch();
  m_jobBatch = std::make_shared<JobBatch>();
  m_jobBatch->stage = stage;
  m_jobBatch->clock.start();
}

void MainWindow::setJobBatchStage(const QString& stage) {
  if (m_jobBatch) {
    m_jobBatch->stage = stage;
  }
}

void MainWindow::pauseJobBatch() {
  if (!m_jobBatch || !m_jobBatch->dialog || !m_jobBatch->dialog->isVisible()) {
    return;
  }
  m_jobBatch->dialog->hide();
  if (QWidget* back = m_jobBatch->focus.back(m_jobBatch->dialog.data());
      !m_nativeUi && back != nullptr && back->isVisible()) {
    back->activateWindow();
  }
}

ComputeProgress* MainWindow::makeBatchDialog(const std::shared_ptr<JobBatch>& batch) {
  // Kept until the batch ends (endJobBatch), which deletes it. Modal to
  // what has the input now, as a job's own (waitForJob).
  QWidget* blocked = QApplication::activeModalWidget();
  auto* made = new ComputeProgress(blocked != nullptr ? blocked : this);
  batch->dialog = made;
  connect(made, &ComputeProgress::cancelRequested, this, [weak = std::weak_ptr<JobBatch>(batch)] {
    const std::shared_ptr<JobBatch> stopped = weak.lock();
    if (!stopped) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Computing %1: cancel requested after %2 ms")
                              .arg(stopped->stage)
                              .arg(stopped->clock.elapsed());
    stopped->cancelled = true;
    if (stopped->job != nullptr) {
      stopped->job->control().cancel();
    }
  });
  return made;
}

bool MainWindow::jobBatchShown() const {
  return m_jobBatch && m_jobBatch->dialog && m_jobBatch->dialog->isVisible();
}

void MainWindow::showJobBatch(const QString& label) {
  const std::shared_ptr<JobBatch> batch = m_jobBatch;
  if (!batch || jobBatchShown()) {
    return;
  }
  if (!batch->dialog) { // else hidden for a question (pauseJobBatch)
    makeBatchDialog(batch);
  }
  batch->dialog->showProgress(batch->stage, JobProgress(), batch->clock.elapsed());
  batch->focus.show(batch->dialog.data());
  qDebug().noquote() << QStringLiteral("Progress dialog shown: %1%2").arg(label, batch->focus.logNote());
  // Drawn before the caller's step holds the UI thread. The turns take no
  // input, start no job and draw no frame of the 3D view (BusyTurns.hpp).
  const BusyTurns::Scope turns(label, 0);
  QElapsedTimer clock;
  clock.start();
  while (batch->dialog && !batch->dialog->painted() && clock.elapsed() < kPaintWithinMs) {
    BusyTurns::turnIfDue();
    QThread::msleep(1);
  }
}

bool MainWindow::jobBatchCancelled() const { return m_jobBatch && m_jobBatch->cancelled; }

void MainWindow::endJobBatch() {
  const std::shared_ptr<JobBatch> batch = std::move(m_jobBatch);
  m_jobBatch.reset();
  if (!batch || !batch->dialog) {
    return;
  }
  ComputeProgress* dialog = batch->dialog.data();
  // The input back to the window that had it, as a job's own dialog gives
  // it back (waitForJob); to none when another application had it.
  const bool front = QApplication::activeWindow() == dialog;
  QPointer<QWidget> back = batch->focus.back(dialog);
  dialog->hide();
  dialog->deleteLater();
  qDebug().noquote() << QStringLiteral("Progress dialog of the batch closed after %1 ms").arg(batch->clock.elapsed());
  if (!m_nativeUi && front && back && back->isVisible()) {
    back->activateWindow();
  }
}

bool MainWindow::runJob(const QString& label, const QString& stage, const std::function<void(ModelJob&)>& job,
                        JobLog log) {
  // View picks are produced inside a frame; the presentation may not
  // begin a model computation until that frame has finished.
  Q_ASSERT(!m_viewer->isPainting());
  return m_documentSession->runJob(label, stage, job, log);
}

void MainWindow::waitForJob(const QString& label, ModelJob& job, const QElapsedTimer& clock, bool& logged) {
  if (!logged) {
    logged = true;
    qDebug().noquote() << QStringLiteral("Computing %1 started").arg(label);
  }
  // A held sketch drag's step (mitcad#4603): its short job is waited for
  // without the event loop below, which draws frames meanwhile. The loop
  // sees the job's end only when it returns, so a step whose job took a few
  // ms ended when a frame's swap returned (93 ms with a software renderer on
  // xcb), and the frames' rendering took the processor from the worker.
  // Without the wait cursor (the pointer drags) and until the progress
  // dialog is due; a longer job goes on below as any other.
  // The same for a step of the timeline's marker dragged with the button
  // held, on the strip or in the History list (mitcad#4934): a step's
  // set_marker job of a few ms took 0.5 to 2 s in the loop's wait while
  // frames were drawn with a software renderer under load, the progress
  // dialog came, and its modal block ended the drag at the first boundary.
  const bool sketchDrag = m_sketch != nullptr && m_sketch->draggingGeometry();
  const bool markerDrag = !sketchDrag && m_controller != nullptr && m_controller->timeline() != nullptr &&
                          m_controller->timeline()->markerDragging();
  if (sketchDrag || markerDrag) {
    const qint64 left = kDialogAfterMs - clock.elapsed();
    if (left > 0 && m_worker->waitFor(milliseconds(left))) {
      qDebug().noquote() << QStringLiteral("Computing %1: waited for without drawing (%2), %3 ms")
                                .arg(label,
                                     sketchDrag ? QStringLiteral("a sketch drag's step")
                                                : QStringLiteral("a timeline marker drag's step"))
                                .arg(clock.elapsed());
      return;
    }
  }
  // Scoped (mitcad#268): restored once, by the progress dialog or at the
  // end, also when the wait ends early or waits nest; logged.
  WaitCursor cursor(label);
  // The first bodies' look is made while the command computes them, not
  // after it (mitcad#6088): this thread only waits here.
  if (m_viewer != nullptr && m_documentSession->jobDrawsBodies()) {
    m_viewer->prepareBodyLook();
  }
  // A batch's jobs share its dialog (mitcad#5090, beginJobBatch): due once
  // the batch has run that long, saying the batch's stage and time, kept
  // after this job; its Cancel stops the job waited for then.
  const std::shared_ptr<JobBatch> batch = m_jobBatch;
  ModelJob* const outerJob = batch ? batch->job : nullptr;
  if (batch) {
    batch->job = &job;
    if (batch->cancelled) {
      job.control().cancel();
    }
  }
  const auto batchJobBack = qScopeGuard([&batch, outerJob] {
    if (batch) {
      batch->job = outerJob;
    }
  });
  // The selection card's reads that give way (mitcad#4944) get no dialog:
  // they were asked to stop already, so it would have nothing to cancel, and
  // a modal dialog drops the keys and clicks on their way to the window. An
  // Esc right after a window selection was lost so (mitcad#6488). Without
  // it the input waits in Qt's queue and is handled once the reads stopped.
  const bool readsStopping = m_documentSession->readsGiveWay();
  const auto due = [&batch, &clock, readsStopping] {
    return !readsStopping && (batch ? batch->clock.elapsed() : clock.elapsed()) >= kDialogAfterMs;
  };
  const auto stageNow = [&batch, &job] { return batch && !batch->stage.isEmpty() ? batch->stage : job.stage(); };
  const auto timeShown = [&batch, &clock] { return batch ? batch->clock.elapsed() : clock.elapsed(); };
  std::unique_ptr<ComputeProgress> own; // a dialog of this job's own
  ComputeProgress* dialog = nullptr;    // its own or the batch's
  std::unique_ptr<ViewWait> beside;     // instead of a dialog: the view stays free
  JobDialogFocus ownFocus;              // where the input was when its own showed
  if (batch && batch->dialog) {
    dialog = batch->dialog.data();
    // The cursor goes before the dialog shows: one of a longer busy step
    // held still (an open, mitcad#5211) puts the arrow over the dialog
    // when it shows (WaitCursor.hpp).
    cursor.release();
    if (!dialog->isVisible()) {
      // Hidden for a question (pauseJobBatch).
      dialog->showProgress(stageNow(), job.control().progress(), timeShown());
      batch->focus.show(dialog);
    }
  }
  QEventLoop loop;
  // A wait ends when the worker is done, and when the dialog is due.
  const QMetaObject::Connection done = connect(m_worker, &ModelWorker::jobDone, &loop, &QEventLoop::quit);
  QString shown;
  qint64 shownAt = -kLogEveryMs;
  const auto tick = [&] {
    const JobProgress progress = job.control().progress();
    const qint64 elapsed = clock.elapsed();
    if (progress.total > 0) {
      const QString at = positionOf(progress);
      if (at != shown && elapsed - shownAt >= kLogEveryMs) {
        qDebug().noquote() << QStringLiteral("Computing %1: %2").arg(label, at);
        shown = at;
        shownAt = elapsed;
      }
    }
    if (dialog != nullptr) {
      dialog->showProgress(stageNow(), progress, timeShown());
    } else if (beside) {
      beside->showProgress(stageNow(), progress, timeShown());
    } else if (due()) {
      loop.quit();
    }
  };
  QTimer ticker;
  ticker.setInterval(kTickMs);
  connect(&ticker, &QTimer::timeout, &loop, tick);
  ticker.start();
  const auto cancel = [&job, &label, &clock] {
    qDebug().noquote() << QStringLiteral("Computing %1: cancel requested after %2 ms").arg(label).arg(clock.elapsed());
    job.control().cancel();
  };
  while (!m_worker->waitFor(milliseconds(0))) {
    if (dialog == nullptr && !beside && due() && m_viewWaitRow && !batch && !m_nativeUi &&
        QApplication::activeModalWidget() == nullptr) {
      beside = std::make_unique<ViewWait>(
          this, m_viewer,
          [this](const QPoint& at, Qt::MouseButton button, Qt::KeyboardModifiers keys) {
            return m_viewer->navigationPress(at, button, keys);
          },
          m_viewWaitRow);
      connect(beside.get(), &ViewWait::cancelRequested, this, cancel);
      cursor.release();
      beside->showProgress(stageNow(), job.control().progress(), timeShown());
      qDebug().noquote() << QStringLiteral("Progress card shown: %1").arg(label);
    } else if (dialog == nullptr && !beside && due()) {
      // Modal to what has the input now: the window, or a dialog of its
      // own (Change Parameters), whose input it then blocks.
      QWidget* blocked = QApplication::activeModalWidget();
      if (batch) {
        dialog = makeBatchDialog(batch);
      } else {
        own = std::make_unique<ComputeProgress>(blocked != nullptr ? blocked : this);
        connect(own.get(), &ComputeProgress::cancelRequested, this, cancel);
        dialog = own.get();
      }
      // The dialog takes clicks; the cursor says so: it goes before the
      // dialog shows, so that a longer busy step's guard held still (an
      // open, mitcad#5211) puts the arrow over it (WaitCursor.hpp).
      cursor.release();
      dialog->showProgress(stageNow(), job.control().progress(), timeShown());
      // Without the keyboard while the user types in another application
      // (mitcad#8091).
      JobDialogFocus& focus = batch ? batch->focus : ownFocus;
      focus.show(dialog);
      qDebug().noquote() << QStringLiteral("Progress dialog shown: %1%2").arg(label, focus.logNote());
    }
#ifdef MITCAD_MACOS_NATIVE_UI
    if (m_nativeUi) {
      waitNativeUntil([&] { return m_worker->waitFor(milliseconds(0)) || (dialog == nullptr && due()); });
    } else
#endif
    {
      // Without the dialog the input waits, the test driver's too.
      const bool takes = dialog != nullptr || beside;
      const TestSync::InputHeld held(!takes);
      loop.exec(takes ? QEventLoop::AllEvents : QEventLoop::ExcludeUserInputEvents);
    }
    // A loop returns at once while the application quits: wait a little.
    m_worker->waitFor(milliseconds(dialog != nullptr || beside ? 10 : 0));
  }
  disconnect(done);
  cursor.release();
  beside.reset();
  if (own) {
    // The input goes back to the window that had it (or the one the dialog
    // blocked) while the application is in front: without a window
    // manager, as on a test's X server, nothing else gives it back. When
    // another application had it, no window of MitCad is activated. A
    // batch's dialog stays (endJobBatch gives the input back).
    const bool front = QApplication::activeWindow() == own.get();
    QPointer<QWidget> back = ownFocus.back(own.get());
    own.reset();
    if (!m_nativeUi && front && back && back->isVisible()) {
      back->activateWindow();
    }
  }
}

void MainWindow::whenIdle(QObject* context, std::function<void()> call) {
  m_documentSession->whenIdle(context, std::move(call));
}

// ---------------------------------------------------------------------------
// Model commands and previews as jobs

QJsonObject MainWindow::command(const QJsonObject& command) {
  Q_ASSERT(!m_viewer->isPainting());
  const QString name = command.value(QStringLiteral("cmd")).toString();
  // Every change of the document passes here: a read-only window
  // (mitcad#89) refuses what would change the design, and so does the Mode
  // Play, which keeps no change; the Mode Joints poses nothing
  // (mitcad#5279).
  if (keepsNoChange() && !m_writeAnyway && !readOnlyModelCommand(name)) {
    throw ReadOnlyError(keepsNoChangeReason().toStdString());
  }
  if (!m_writeAnyway &&
      (name == QLatin1String("pose_occurrence") || name == QLatin1String("pose_by_move") ||
       name == QLatin1String("pose_occurrences") || name == QLatin1String("redo_pose")) &&
      !posingRefusal().isEmpty()) {
    throw ReadOnlyError(posingRefusal().toStdString());
  }
  // The open drawing sketch's own steps are told from the others by the
  // depth each command ran at (mitcad#6820).
  const int sketchDepth = m_drawingWorkspace != nullptr ? m_drawingWorkspace->sketchUndoDepth() : -1;
  QJsonObject answer = m_documentSession->command(command);
  if (sketchDepth >= 0) {
    m_drawingWorkspace->sketchStepDone(name, sketchDepth);
  }
  // Edit in Place (mitcad#2321): what the command picked on the assembly,
  // frozen, in the message band.
  if (m_inPlaceHolder && answer.contains(QStringLiteral("in_place_notices"))) {
    showInPlaceNotices(answer);
  }
  return answer;
}

bool MainWindow::queryWithProgress(const QString& label, const QString& stage, const QJsonObject& query,
                                   QJsonObject& answer) {
  Q_ASSERT(!m_viewer->isPainting());
  Document& document = *m_document;
  const QByteArray request = compactJson(query);
  QJsonObject read;
  const bool done = m_documentSession->runReadJob(
      label, stage,
      [&document, &request, &read](ModelJob& job) {
        const AttachedJob attached(document, job);
        read = parseObject(document.query(rustStr(request)));
      },
      JobLog::WhenSlow);
  if (done) {
    answer = read;
  }
  return done;
}

bool MainWindow::queryKeepingWindow(const QString& label, const QString& stage, const QJsonObject& query,
                                    const BackgroundRead& read) {
  if (m_viewer->isPainting()) {
    read(this->query(query)); // no event loop inside a frame of the view
    return true;
  }
  Document& document = *m_document;
  const QByteArray request = compactJson(query);
  return m_documentSession->runReadJob(
      label, stage,
      [&document, &request, &read](ModelJob& job) {
        const AttachedJob attached(document, job);
        const QJsonDocument answer = parseJson(document.query(rustStr(request)));
        if (job.control().is_cancelled()) {
          throw ComputationCancelled();
        }
        read(answer.isArray() ? QJsonValue(answer.array()) : QJsonValue(answer.object()));
      },
      JobLog::WhenSlow);
}

QJsonObject MainWindow::modelPreview(const QByteArray& command, const QString& name) {
  Q_ASSERT(!m_viewer->isPainting());
  return m_documentSession->preview(command, name);
}

bool MainWindow::modelPreviewAsync(const QByteArray& request, const QString& name, QObject* context,
                                  AsyncCompletion completion) {
  Q_ASSERT(!m_viewer->isPainting());
  return m_documentSession->previewAsync(request, name, context, [completion = std::move(completion)](
                                                                       const DocumentSession::AsyncResult& result) {
    completion({result.answer, result.error, result.cancelled});
  });
}

QJsonObject MainWindow::modelFinalPreview(const QByteArray& command, const QString& name) {
  Q_ASSERT(!m_viewer->isPainting());
  return m_documentSession->preview(command, name, DisplayTier::Final);
}

bool MainWindow::modelFinalPreviewAsync(const QByteArray& request, const QString& name, QObject* context,
                                        AsyncCompletion completion) {
  Q_ASSERT(!m_viewer->isPainting());
  return m_documentSession->previewAsync(
      request, name, context,
      [completion = std::move(completion)](const DocumentSession::AsyncResult& result) {
        completion({result.answer, result.error, result.cancelled});
      },
      DisplayTier::Final);
}

bool MainWindow::modelRuntimeCommandAsync(const QJsonObject& request, QObject* context, AsyncCompletion completion) {
  Q_ASSERT(!m_viewer->isPainting());
  const QString name = request.value(QStringLiteral("cmd")).toString();
  // A read-only window and the Mode Play (mitcad#5279): refused as
  // command() refuses it, by the caller's command.
  if (keepsNoChange() && !m_writeAnyway && !readOnlyModelCommand(name)) {
    return false;
  }
  return m_documentSession->runtimeCommandAsync(request, context, [completion = std::move(completion)](
                                                                       const DocumentSession::AsyncResult& result) {
    completion({result.answer, result.error, result.cancelled});
  });
}

// ---------------------------------------------------------------------------
// The wait cursor's idle recovery (mitcad#268)

void MainWindow::createWaitCursorRecovery() {
  // Right after each job, and every second for a cursor left on otherwise.
  connect(m_documentSession, &DocumentSession::busyChanged, this, [this](bool busy) {
    if (!busy) {
      TestSync::singleShot(0, this, [this] {
        if (!modelBusy()) {
          WaitCursor::recoverIfIdle();
        }
      });
    }
  });
  auto* timer = new QTimer(this);
  timer->setInterval(1000);
  connect(timer, &QTimer::timeout, this, [this] {
    if (!modelBusy()) {
      WaitCursor::recoverIfIdle();
    }
  });
  timer->start();
}

void MainWindow::registerWaitCursorTestCommands() {
  if (!WaitCursor::testHooks()) {
    return;
  }
  CommandDef leave;
  leave.id = QStringLiteral("test.leave_wait_cursor");
  leave.name = QStringLiteral("Leave Wait Cursor On (Test)");
  leave.icon = QStringLiteral("warning");
  leave.kind = CommandDef::Kind::Action;
  leave.mode = CommandDef::Mode::Any;
  leave.tooltip = QStringLiteral("For tests: an override cursor set and left on, which the idle recovery clears");
  leave.run = [] { WaitCursor::leaveOnForTest(QStringLiteral("test hook")); };
  m_registry->add(leave);
  CommandDef nested = leave;
  nested.id = QStringLiteral("test.nested_wait");
  nested.name = QStringLiteral("Nested Wait (Test)");
  nested.mode = CommandDef::Mode::Model;
  nested.tooltip = QStringLiteral("For tests: a job of two seconds whose wait is waited for again inside it");
  nested.run = [this] { nestedWaitForTest(); };
  m_registry->add(nested);
}

void MainWindow::nestedWaitForTest() {
  const QString label = QStringLiteral("nested wait test");
  // While the job runs and its wait holds the cursor, a second wait for
  // the same job starts inside the first one's event loop: it shows the
  // progress dialog (its cursor goes then), and the first wait ends with
  // the job once the second has returned.
  TestSync::singleShot(200, this, [this, label] {
    if (ModelJob* job = m_documentSession->activeJob()) {
      QElapsedTimer clock;
      clock.start();
      bool logged = true;
      waitForJob(label + QStringLiteral(" (nested)"), *job, clock, logged);
    }
  });
  try {
    runJob(label, tr("Waiting for a test"),
           [](ModelJob&) { std::this_thread::sleep_for(milliseconds(2000)); }, JobLog::Always);
  } catch (const std::exception& error) {
    showError(errorText(error));
  }
}

} // namespace mitcad
