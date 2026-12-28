// SPDX-License-Identifier: MIT
#include "RemoteTask.hpp"

#include <algorithm>
#include <atomic>
#include <exception>
#include <stdexcept>
#include <utility>

#include <QCoreApplication>
#include <QDeadlineTimer>
#include <QEventLoop>
#include <QList>
#include <QPointer>
#include <QThread>
#include <QTimer>
#include <QtLogging>

#include "../framework/Json.hpp"
#include "VersionQueue.hpp"

namespace mitcad {
namespace {

// How often git's progress is read while a task runs.
constexpr int kPollMs = 100;

QString qstr(const rust::String& text) { return QString::fromUtf8(text.data(), static_cast<qsizetype>(text.size())); }

// A command that failed as a command, in the form of a remote failure.
QJsonObject failed(const QString& message) {
  return {{QStringLiteral("error"),
           QJsonObject{{QStringLiteral("class"), QStringLiteral("other")},
                       {QStringLiteral("message"), message},
                       {QStringLiteral("detail"), QString()}}}};
}

// A task cancelled before its turn came.
QJsonObject cancelledBeforeStart() {
  return {{QStringLiteral("error"),
           QJsonObject{{QStringLiteral("class"), QStringLiteral("cancelled")},
                       {QStringLiteral("message"), QStringLiteral("cancelled before it started")},
                       {QStringLiteral("detail"), QString()}}}};
}

// The application's own tasks (endOnItsOwn without an owner), on the UI
// thread.
QList<QPointer<RemoteTask>>& ownTasks() {
  static QList<QPointer<RemoteTask>> tasks;
  return tasks;
}

std::atomic<bool> abandoned{false};

// How many hold the end (RemoteTask::EndHold), on the UI thread.
int held = 0;

// How long finishOwn waits for one thing before it looks at the others.
constexpr int kEndTurnMs = 20;

// One turn of the event loop, at most `ms` long when nothing happens; also
// after QApplication::exec() has returned.
void turnEvents(int ms) {
  QTimer wake;
  wake.setSingleShot(true);
  wake.start(ms);
  QEventLoop loop;
  loop.processEvents(QEventLoop::ExcludeUserInputEvents | QEventLoop::WaitForMoreEvents);
}

} // namespace

RemoteTask::Work::Work(Run call) : run(std::move(call)), control(new_sync_control()) {}

RemoteTask* RemoteTask::command(const QString& path, const QJsonObject& command, QObject* parent) {
  const QByteArray where = path.toUtf8();
  const QByteArray json = compactJson(command);
  auto* task = new RemoteTask(
      command.value(QStringLiteral("cmd")).toString(),
      [where, json](const SyncControl& control) {
        // A project of the thread's own.
        const rust::Box<Project> project = open_project(rustStr(where));
        return parseObject(project->command_with(rustStr(json), control));
      },
      parent);
  task->setProject(path);
  return task;
}

RemoteTask* RemoteTask::clone(const QString& url, const QString& folder, QObject* parent) {
  const QByteArray from = url.toUtf8();
  const QByteArray into = folder.toUtf8();
  return new RemoteTask(
      QStringLiteral("clone"),
      [from, into](const SyncControl& control) {
        return parseObject(clone_project(rustStr(from), rustStr(into), control, false));
      },
      parent);
}

RemoteTask* RemoteTask::library(const QJsonObject& command, QObject* parent) {
  const QByteArray json = compactJson(command);
  return new RemoteTask(
      command.value(QStringLiteral("cmd")).toString(),
      [json](const SyncControl& control) { return parseObject(library_command(rustStr(json), control)); }, parent);
}

RemoteTask* RemoteTask::projects(const QJsonObject& command, QObject* parent) {
  const QByteArray json = compactJson(command);
  return new RemoteTask(
      command.value(QStringLiteral("cmd")).toString(),
      [json](const SyncControl& control) { return parseObject(projects_command(rustStr(json), control)); }, parent);
}

RemoteTask* RemoteTask::custom(const QString& name, Run run, QObject* parent) {
  return new RemoteTask(name, std::move(run), parent);
}

RemoteTask::RemoteTask(QString name, Run run, QObject* parent)
    : QObject(parent), m_name(std::move(name)), m_work(std::make_shared<Work>(std::move(run))) {
  m_poll = new QTimer(this);
  m_poll->setInterval(kPollMs);
  connect(m_poll, &QTimer::timeout, this, &RemoteTask::poll);
}

RemoteTask::~RemoteTask() {
  if (m_thread != nullptr) {
    m_work->control->cancel();
    m_thread->wait();
    delete m_thread;
  }
  // Waiting, or ended without its finished signal handled: its place goes.
  leaveQueue();
}

void RemoteTask::setProject(const QString& folder) {
  if (!m_started) {
    m_project = folder;
  }
}

void RemoteTask::leaveQueue() {
  const quint64 id = std::exchange(m_queueId, 0);
  if (id != 0) {
    VersionQueue::instance().finished(id);
  }
}

void RemoteTask::start() {
  if (m_started) {
    return;
  }
  m_started = true;
  if (m_project.isEmpty()) {
    begin();
    return;
  }
  const QPointer<RemoteTask> self(this);
  const quint64 id = VersionQueue::instance().submit(m_project, m_name, [self] {
    if (self != nullptr) {
      self->begin();
    }
  });
  // begin() may have run already (nothing else of the project ran); the
  // thread's finished signal comes later, through this thread's events.
  m_queueId = id;
}

void RemoteTask::begin() {
  if (m_thread != nullptr || m_finished) {
    return;
  }
  if (m_work->control->is_cancelled()) {
    // Cancelled before its turn: ends without running.
    {
      const std::lock_guard<std::mutex> lock(m_work->mutex);
      m_work->answer = cancelledBeforeStart();
    }
    m_finished = true;
    QTimer::singleShot(0, this, [this] {
      leaveQueue();
      emit finished();
    });
    return;
  }
  m_thread = QThread::create([work = m_work] {
    QJsonObject answer;
    try {
      answer = work->run(*work->control);
    } catch (const std::exception& e) {
      answer = failed(errorText(e));
    }
    const std::lock_guard<std::mutex> lock(work->mutex);
    work->answer = answer;
  });
  connect(m_thread, &QThread::finished, this, &RemoteTask::settle);
  m_poll->start();
  m_thread->start();
  // Waiting is over: what shows its state learns it.
  emit progressed(m_text, m_percent);
}

void RemoteTask::settle() {
  if (m_finished) {
    return;
  }
  m_poll->stop();
  poll();
  m_finished = true;
  // The project's next task may start before this one's answer is used.
  leaveQueue();
  emit finished();
}

void RemoteTask::cancel() {
  if (!m_work->control->is_cancelled()) {
    qInfo().noquote() << QStringLiteral("Remote task %1: cancel").arg(m_name);
  }
  m_work->control->cancel();
  if (isWaiting()) {
    // Not begun: it ends now, and its place in the queue goes.
    leaveQueue();
    begin();
  }
}

void RemoteTask::endOnItsOwn(QObject* owner) {
  while (owner != nullptr && owner->parent() != nullptr) {
    owner = owner->parent();
  }
  disconnect(this, &RemoteTask::finished, nullptr, nullptr);
  disconnect(this, &RemoteTask::progressed, nullptr, nullptr);
  if (owner == nullptr) {
    ownTasks().removeIf([](const QPointer<RemoteTask>& task) { return task == nullptr; });
    ownTasks().append(this);
  }
  setParent(owner != nullptr ? owner : QCoreApplication::instance());
  connect(this, &RemoteTask::finished, this, &QObject::deleteLater);
}

int RemoteTask::ownRunning() {
  int running = 0;
  for (const QPointer<RemoteTask>& task : std::as_const(ownTasks())) {
    running += task != nullptr && task->isRunning() ? 1 : 0;
  }
  return running;
}

RemoteTask::EndHold::EndHold() { ++held; }

RemoteTask::EndHold::~EndHold() { release(); }

void RemoteTask::EndHold::release() {
  if (std::exchange(m_held, false)) {
    --held;
  }
}

int RemoteTask::endsHeld() { return held; }

int RemoteTask::finishOwn(int ms) {
  const QDeadlineTimer deadline(ms);
  const QList<QPointer<RemoteTask>> tasks = std::exchange(ownTasks(), {});
  while (true) {
    // Every task that has ended tells it at once, so that what its end
    // starts has the time that is left, whatever else still runs.
    RemoteTask* running = nullptr;
    bool moved = false;
    for (const QPointer<RemoteTask>& task : tasks) {
      if (task == nullptr || !task->isRunning()) {
        continue;
      }
      if (task->m_thread == nullptr) {
        // Its turn in its project's queue has come; its begin() is on its
        // way through the event loop, which may turn no more (mitcad#6484).
        if (!deadline.hasExpired() && !VersionQueue::instance().isWaiting(task->m_queueId)) {
          task->begin();
          moved = true;
        }
      } else if (task->m_thread->isFinished()) {
        task->settle();
        delete task.data();
        moved = true;
      } else if (running == nullptr) {
        running = task.data();
      }
    }
    if (moved) {
      continue;
    }
    if ((running == nullptr && held == 0) || deadline.hasExpired()) {
      break;
    }
    const int turn = static_cast<int>(std::min<qint64>(deadline.remainingTime(), kEndTurnMs));
    if (held > 0) {
      // The keychain works and answers through the event loop
      // (mitcad#6839).
      turnEvents(turn);
    } else {
      running->m_thread->wait(QDeadlineTimer(turn));
    }
  }
  int givenUp = 0;
  for (const QPointer<RemoteTask>& task : tasks) {
    if (task == nullptr || !task->isRunning()) {
      continue;
    }
    if (task->m_thread == nullptr) {
      // Waiting for its turn, which does not come any more.
      task->cancel();
    } else {
      // Its thread and what it uses stay until the process ends.
      qInfo().noquote() << QStringLiteral("Remote task %1: not waited for any longer").arg(task->m_name);
      disconnect(task->m_thread, nullptr, task, nullptr);
      task->m_thread = nullptr;
      abandoned = true;
      ++givenUp;
      // Its project's next one stays away from what it still writes.
      task->m_queueId = 0;
    }
    delete task.data();
  }
  if (held > 0) {
    qInfo().noquote() << QStringLiteral("Remote tasks: %1 secret(s) or other steps after them not waited for any longer")
                             .arg(held);
  }
  return givenUp;
}

bool RemoteTask::abandonedAny() { return abandoned; }

bool RemoteTask::isRunning() const { return m_started && !m_finished; }

bool RemoteTask::isWaiting() const { return m_started && m_thread == nullptr && !m_finished; }

bool RemoteTask::isCancelled() const { return m_work->control->is_cancelled(); }

QJsonObject RemoteTask::answer() const {
  const std::lock_guard<std::mutex> lock(m_work->mutex);
  return m_work->answer;
}

void RemoteTask::poll() {
  const SyncProgress progress = m_work->control->progress();
  const QString text = qstr(progress.text);
  const int percent = static_cast<int>(progress.percent);
  if (text != m_text || percent != m_percent) {
    m_text = text;
    m_percent = percent;
    // `text`, not m_text: a modal QProgressDialog's setValue in a slot turns
    // the event loop, where this task may finish and be deleted before the
    // slot reads the text (mitcad#7095).
    emit progressed(text, percent);
  }
}

QJsonObject projectCommandAside(const QString& root, const QJsonObject& command) {
  const QByteArray where = root.toUtf8();
  const QByteArray json = compactJson(command);
  QJsonObject answer;
  QString error;
  bool failed = false;
  runAside(command.value(QStringLiteral("cmd")).toString(), [&] {
    try {
      // A project of the thread's own.
      const rust::Box<Project> project = open_project(rustStr(where));
      answer = parseObject(project->command(rustStr(json)));
    } catch (const std::exception& e) {
      failed = true;
      error = QString::fromUtf8(e.what());
    }
  });
  if (failed) {
    throw std::runtime_error(error.toStdString());
  }
  return answer;
}

} // namespace mitcad
