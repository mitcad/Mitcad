// SPDX-License-Identifier: MIT
#include "files/ExportOnSaveWriter.hpp"

#include <exception>
#include <utility>

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QJsonArray>
#include <QThread>
#include <QtLogging>

#include "framework/Diagnostics.hpp"
#include "framework/Json.hpp"
#include "framework/ModelWorker.hpp"
#include "mcp/LogNames.hpp"
#include "platform/MacChrome.hpp"

namespace mitcad {
namespace {

bool hasForeign(const QJsonObject& answer) {
  const QJsonArray files = answer.value(QStringLiteral("files")).toArray();
  for (const QJsonValue& value : files) {
    if (value.toObject().value(QStringLiteral("status")).toString() == QLatin1String("foreign")) {
      return true;
    }
  }
  return false;
}

} // namespace

// One save's files. The worker has `run` and `answer` while it runs.
struct ExportOnSaveWriter::Files {
  Files(const Document& document, QString file, const QByteArray& request)
      : design(std::move(file)), run(document.export_on_save_run(rustStr(request), job.control())) {}
  QString design;
  ModelJob job;
  rust::Box<ExportRun> run;
  rust::String answer;
  QElapsedTimer clock;
};

ExportOnSaveWriter::ExportOnSaveWriter(Written written, QObject* parent)
    : QObject(parent), m_written(std::move(written)) {}

ExportOnSaveWriter::~ExportOnSaveWriter() {
  if (m_running != nullptr) {
    m_running->job.control().cancel();
  }
  // Its destructor waits for the job, which uses m_running.
  delete m_worker;
}

void ExportOnSaveWriter::write(const Document& document, const QString& design, QJsonObject request) {
  // A newer state: the older one's files are not written over any more.
  m_offered.reset();
  request.insert(QStringLiteral("design"), design);
  // While a run writes, what is known of the files is about to change: the
  // waiting save learns it when its turn comes (runEnded).
  const bool waits = m_running != nullptr;
  if (!waits && m_written) {
    request.insert(QStringLiteral("written"), m_written(design));
  }
  auto files = std::make_unique<Files>(document, design, compactJson(request));
  if (waits) {
    qInfo().noquote() << QStringLiteral("Export on Save: waits for the files being written");
    m_waiting = std::move(files);
    return;
  }
  start(std::move(files));
}

void ExportOnSaveWriter::start(std::unique_ptr<Files> files) {
  if (files->run->is_settled()) {
    qInfo().noquote() << QStringLiteral("Export on Save: nothing changed");
    return;
  }
  if (m_worker == nullptr) {
    m_worker = new ModelWorker;
    m_worker->setObjectName(QStringLiteral("export on save"));
    connect(m_worker, &ModelWorker::jobDone, this, &ExportOnSaveWriter::runEnded);
  }
  m_running = std::move(files);
  m_running->clock.start();
  Files* running = m_running.get();
  const int delay = testJobSleep(QStringLiteral("export on save"));
  try {
    m_worker->post([running, delay, before = m_beforeRun] {
      // Below the user's work, as the background evaluation.
      const mac::ThreadQualityScope quality(mac::ThreadQuality::Utility);
      if (before) {
        before();
      }
      for (int waited = 0; waited < delay && !running->job.control().is_cancelled(); waited += 20) {
        QThread::msleep(20);
      }
      running->answer = running->run->run();
    });
  } catch (...) {
    m_running.reset(); // no thread: said by the caller
    throw;
  }
  qInfo().noquote() << QStringLiteral("Export on Save: writing in the background");
}

void ExportOnSaveWriter::runEnded() {
  if (m_running == nullptr) {
    return;
  }
  const std::exception_ptr error = m_worker->take();
  std::unique_ptr<Files> ended = std::move(m_running);
  if (m_letGo) {
    deleteLater();
    return;
  }
  QJsonObject answer;
  if (error) {
    // The run catches what goes wrong with a file; this is the program's.
    try {
      std::rethrow_exception(error);
    } catch (const std::exception& exception) {
      qWarning().noquote() << QStringLiteral("Export on Save stopped: %1").arg(logname::text(modelText(exception)));
    } catch (...) {
      qWarning().noquote() << QStringLiteral("Export on Save stopped");
    }
  } else {
    answer = parseObject(ended->answer);
  }
  qInfo().noquote() << QStringLiteral("Export on Save: done in %1 ms").arg(ended->clock.elapsed());
  const QString design = ended->design;
  if (m_waiting == nullptr && hasForeign(answer)) {
    m_offered = std::move(ended);
  }
  ended.reset();
  emit finished(design, answer);
  if (m_running != nullptr || m_waiting == nullptr) {
    return;
  }
  std::unique_ptr<Files> next = std::move(m_waiting);
  try {
    if (m_written) {
      next->run->know(rustStr(compactJson(m_written(next->design))));
    }
    start(std::move(next));
  } catch (const std::exception& exception) {
    qWarning().noquote() << QStringLiteral("Export on Save: %1").arg(logname::text(modelText(exception)));
  }
}

void ExportOnSaveWriter::stop() {
  m_waiting.reset();
  if (m_running != nullptr) {
    m_running->job.control().cancel();
    qInfo().noquote() << QStringLiteral("Export on Save: stopped");
  }
}

bool ExportOnSaveWriter::replaceForeign(const QString& design) {
  if (m_offered == nullptr || m_offered->design != design || running()) {
    return false;
  }
  std::unique_ptr<Files> files = std::move(m_offered);
  files->run->replace();
  start(std::move(files));
  return true;
}

void ExportOnSaveWriter::letGo() {
  m_letGo = true;
  disconnect(this, &ExportOnSaveWriter::finished, nullptr, nullptr);
  m_offered.reset();
  stop();
  if (m_running == nullptr) {
    deleteLater();
    return;
  }
  // The program's end waits for it: its children go before the program does.
  setParent(QCoreApplication::instance());
}

} // namespace mitcad
