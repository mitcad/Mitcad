// SPDX-License-Identifier: MIT
// Entering sketch mode on a dense drawing (mitcad#6364, app/COMMANDS.md
// "Opening a dense sketch: progress and Cancel"). Edit Sketch reads and
// loads the sketch first, on the model's worker and with nothing changed in
// the window (prepareSketch); the change of state comes after it, in one
// piece on the window's thread (enterSketch). A dense sketch, or one that
// took long to read, shows the progress dialog through both, until the
// first frame of sketch mode. Its Cancel before the change of state leaves
// everything as it was; one pressed during the change, when the window's
// thread answers nothing, is taken right after it: the sketch is left as
// Cancel Sketch leaves an unchanged one, and the selection comes back.
#include "MainWindow.hpp"

#include <exception>
#include <memory>
#include <optional>

#include <QJsonValue>
#include <QTimer>
#include <QtLogging>

#include "OcctViewer.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/Json.hpp"
#include "framework/ModelWorker.hpp"
#include "framework/TestSync.hpp"
#include "mcp/LogNames.hpp"
#include "sketch/PreparedSketch.hpp"

namespace mitcad {
namespace {

// The dialog goes with sketch mode's first frame; without one (a window
// that draws none) after this time.
constexpr int kFirstFrameWithinMs = 1000;

} // namespace

QString MainWindow::sketchEntryJob() { return QStringLiteral("open sketch"); }

bool MainWindow::prepareSketch(const QString& uid, sketch::PreparedSketch& prepared, bool asItIs) {
  Q_ASSERT(!m_viewer->isPainting());
  ScopedTiming timing("sketch mode prepare");
  timing.setDetail(uid);
  Document& document = *m_document;
  const QByteArray request =
      compactJson(QJsonObject{{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), uid}});
  // A dense sketch's answer as the last refresh read it (mitcad#6489): the
  // model gave it and it was parsed then, and nothing may have changed the
  // model since (keptRead). Not while a background evaluation runs: the job
  // below may take its results into the model first.
  std::optional<QueryAnswer> kept;
  if (asItIs && !m_documentSession->backgroundEvaluationRunning()) {
    kept = m_documentSession->keptRead(request);
  }
  if (kept) {
    timing.setDetail(QStringLiteral("%1, as the last refresh read it").arg(uid));
  }
  try {
    const bool done = m_documentSession->runReadJob(
        sketchEntryJob(), tr("Opening %1").arg(featureName(uid)),
        [&document, &request, &prepared, &kept](ModelJob& job) {
          const auto stopIfCancelled = [&job] {
            if (job.control().is_cancelled()) {
              throw ComputationCancelled();
            }
          };
          const AttachedJob attached(document, job);
          if (kept) {
            stopIfCancelled();
            prepared.read = false;
            prepared.answer = kept->value.toObject();
            prepared.text = rust::String();
          } else {
            rust::String text = document.query(rustStr(request));
            stopIfCancelled();
            if (prepared.read && text == prepared.text) {
              return; // as it was read before the timeline marker moved
            }
            prepared.read = false;
            prepared.answer = parseObject(text);
            prepared.text = std::move(text);
          }
          stopIfCancelled();
          prepared.loaded = sketch::LoadedSketch();
          prepared.loaded.framed = prepared.loaded.model.load(prepared.answer);
          prepared.read = true;
          stopIfCancelled();
        },
        JobLog::WhenSlow);
    return done && !jobBatchCancelled();
  } catch (const std::exception& error) {
    // Not read: entered as a sketch the model cannot answer for always was.
    prepared = sketch::PreparedSketch();
    qInfo().noquote() << QStringLiteral("Sketch %1 not read before its edit: %2")
                             .arg(uid, logname::text(modelText(error)));
    return !jobBatchCancelled();
  }
}

void MainWindow::showSketchEntryProgress(const sketch::PreparedSketch& prepared) {
  if (prepared.read && prepared.items() >= sketch::kDenseSketchItems) {
    showJobBatch(sketchEntryJob());
  }
}

void MainWindow::noteSketchEntryCancelled(const QString& uid, const QString& name) {
  showHint(tr("Opening %1 canceled.").arg(name));
  qInfo().noquote() << QStringLiteral("Sketch entry cancelled: %1 (%2), before sketch mode").arg(uid, name);
}

void MainWindow::endSketchEntryAtFrame(const QString& uid, const Selection& selected) {
  const std::weak_ptr<JobBatch> entry = m_jobBatch;
  auto* end = new QTimer(this);
  end->setSingleShot(true);
  connect(end, &QTimer::timeout, this, [this, end, entry, uid, selected] {
    disconnect(m_viewer, nullptr, end, nullptr);
    end->deleteLater();
    // Once no job has the model: what it may have to take back reads it.
    whenIdle(this, [this, entry, uid, selected] {
      const std::shared_ptr<JobBatch> batch = entry.lock();
      if (batch && batch == m_jobBatch) {
        finishSketchEntry(uid, selected);
      }
    });
  });
  // At the next turn of the event loop after the frame: an Esc or a click
  // on Cancel that waited while the window's thread worked is handled by
  // then.
  connect(m_viewer, &OcctViewer::viewChanged, end, [end] {
    if (end->interval() != 0) {
      end->start(0);
    }
  });
  end->start(kFirstFrameWithinMs);
  TestSync::watch(end);
}

void MainWindow::finishSketchEntry(const QString& uid, const Selection& selected) {
  const bool cancelled = jobBatchCancelled();
  endJobBatch();
  if (!cancelled || m_mode != Mode::Sketch || !m_sketch->isActive() || m_sketch->uid() != uid ||
      documentRevision() != m_sketchEnterRevision) {
    return;
  }
  const QString name = m_sketch->model().name;
  // A command whose sketch this is comes back with its own picks
  // (leaveSketchMode).
  const bool inCommand = !m_sketchingSession.isNull();
  if (!cancelSketch()) {
    return; // the reason is shown, the sketch stays open
  }
  if (!inCommand && m_mode == Mode::Idle) {
    Selection kept;
    for (const SelectionItem& item : selected) {
      if (keepSelected(item)) {
        kept.append(item);
      }
    }
    setSelection(kept);
  }
  showHint(tr("Opening %1 canceled.").arg(name));
  qInfo().noquote() << QStringLiteral("Sketch entry cancelled: %1 (%2), sketch mode left again").arg(uid, name);
}

} // namespace mitcad
