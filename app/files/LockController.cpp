// SPDX-License-Identifier: MIT
#include "LockController.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <optional>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QMainWindow>
#include <QMessageBox>
#include <QPointer>
#include <QProgressDialog>
#include <QPushButton>
#include <QScopedValueRollback>
#include <QTimer>
#include <QToolBar>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/AppSettings.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Icons.hpp"
#include "../framework/Json.hpp"
#include "../framework/TestSync.hpp"
#include "ProjectIndicator.hpp"
#include "RemoteController.hpp"
#include "RemoteTask.hpp"
#include "VersionQueue.hpp"
#include "mitcad_bridge/lib.h"
#include "../framework/UiSizes.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// MITCAD_LOCK_TIME_SCALE speeds the timers up as it does the core's lock
// clock (a factor from 1 to 10000; UI tests).
double timeScale() {
  static const double scale = [] {
    bool ok = false;
    const double value = qEnvironmentVariable("MITCAD_LOCK_TIME_SCALE").trimmed().toDouble(&ok);
    return ok && std::isfinite(value) && value >= 1.0 && value <= 10000.0 ? value : 1.0;
  }();
  return scale;
}

// A timer's milliseconds for `seconds` of the lock clock.
int scaledMs(double seconds) {
  return static_cast<int>(std::clamp(std::lround(seconds * 1000.0 / timeScale()), 50L, 24L * 3600L * 1000L));
}

QJsonObject obj(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toObject(); }

QString ownerName(const QJsonObject& lock) {
  const QString name = str(obj(lock, "owner"), "name");
  return name.isEmpty() ? LockController::tr("someone") : name;
}

QString requesterName(const QJsonObject& request) {
  const QString name = str(obj(request, "requester"), "name");
  return name.isEmpty() ? LockController::tr("someone") : name;
}

QDateTime timeOf(const QJsonValue& value) { return QDateTime::fromString(value.toString(), Qt::ISODate); }

// "14:02" today, else "2026-10-05 14:02" (another computer's clock: only
// shown).
QString clockText(const QDateTime& time) {
  if (!time.isValid()) {
    return LockController::tr("an unknown time");
  }
  const QDateTime local = time.toLocalTime();
  return local.date() == QDate::currentDate() ? local.toString(QStringLiteral("HH:mm"))
                                              : local.toString(QStringLiteral("yyyy-MM-dd HH:mm"));
}

// "just now", "2 min ago", "3 h ago".
QString agoText(const QDateTime& time) {
  if (!time.isValid()) {
    return LockController::tr("at an unknown time");
  }
  const qint64 minutes = std::max<qint64>(0, time.secsTo(QDateTime::currentDateTimeUtc()) / 60);
  if (minutes < 1) {
    return LockController::tr("just now");
  }
  if (minutes < 120) {
    return LockController::tr("%1 min ago").arg(minutes);
  }
  return LockController::tr("%1 h ago").arg(minutes / 60);
}

QString isoNow(const QDateTime& time) { return time.toUTC().toString(Qt::ISODate); }

// Failures that mean the remote could not be reached (or not signed in to):
// the lock is tried again later.
bool unreachable(const QString& cls) {
  return cls == QLatin1String("network") || cls == QLatin1String("timed_out") || cls == QLatin1String("not_found") ||
         cls == QLatin1String("auth_failed") || cls == QLatin1String("host_key_unknown") ||
         cls == QLatin1String("git_missing") || cls == QLatin1String("cancelled");
}

bool samePath(const QString& a, const QString& b) {
  if (a.isEmpty() || b.isEmpty()) {
    return a.isEmpty() && b.isEmpty();
  }
  const QString left = QDir::cleanPath(QFileInfo(a).absoluteFilePath());
  const QString right = QDir::cleanPath(QFileInfo(b).absoluteFilePath());
#ifdef _WIN32
  return left.compare(right, Qt::CaseInsensitive) == 0;
#else
  return left == right;
#endif
}

bool inside(const QString& path, const QString& folder) {
  if (path.isEmpty() || folder.isEmpty()) {
    return false;
  }
  const QString file = QDir::cleanPath(QFileInfo(path).absoluteFilePath());
  const QString root = QDir::cleanPath(folder) + QLatin1Char('/');
#ifdef _WIN32
  return file.startsWith(root, Qt::CaseInsensitive);
#else
  return file.startsWith(root);
#endif
}

// A command of the project in `root` on this thread (no network); a failure
// as {"error": {...}}.
QJsonObject localCommand(const QString& root, const QJsonObject& command) {
  try {
    const rust::Box<Project> project = open_project(rustStr(root.toUtf8()));
    return parseObject(project->command(rustStr(compactJson(command))));
  } catch (const std::exception& e) {
    return {{QStringLiteral("error"), QJsonObject{{QStringLiteral("class"), QStringLiteral("other")},
                                                  {QStringLiteral("message"), errorText(e)},
                                                  {QStringLiteral("detail"), QString()}}}};
  }
}

// The lock of a file in a view (`locks`), by its id or path; empty: none.
QJsonObject lockIn(const QJsonObject& view, const QString& id, const QString& path) {
  for (const QJsonValue& value : view.value(QStringLiteral("locks")).toArray()) {
    const QJsonObject lock = value.toObject();
    if (str(lock, "id") == id || (!path.isEmpty() && str(lock, "path") == path)) {
      return lock;
    }
  }
  return {};
}

} // namespace

// The banner under the toolbar of a read-only window: why, and what can be
// done (Request Edit Access..., Edit, Save as Copy..., Save as New
// Version). Its text and buttons are logged ("Lock banner: ..."), and where
// the buttons are, for the UI tests.
class LockBanner : public QWidget {
public:
  explicit LockBanner(QWidget* parent) : QWidget(parent) {
    setObjectName(QStringLiteral("lockBanner"));
    auto* layout = new QHBoxLayout(this);
    layout->setContentsMargins(8, 2, 8, 2);
    auto* icon = new QLabel;
    icon->setPixmap(themeIcon(QStringLiteral("lock")).pixmap(uiIconSize(20, 20)));
    layout->addWidget(icon);
    m_text = new QLabel;
    m_text->setWordWrap(true);
    m_text->setTextFormat(Qt::PlainText);
    layout->addWidget(m_text, 1);
    m_buttons = new QHBoxLayout;
    layout->addLayout(m_buttons);
  }

  // Shows `text` with buttons named as given; `clicked` gets the name.
  void present(const QString& text, const QStringList& buttons, const std::function<void(const QString&)>& clicked) {
    const QString line = QStringLiteral("%1 [%2]").arg(text, buttons.join(QStringLiteral(", ")));
    if (line == m_shown) {
      return;
    }
    m_shown = line;
    m_text->setText(text);
    for (QPushButton* button : std::as_const(m_list)) {
      button->deleteLater();
    }
    m_list.clear();
    for (const QString& name : buttons) {
      auto* button = new QPushButton(name);
      button->setAutoDefault(false);
      m_buttons->addWidget(button);
      m_list << button;
      const QString plain = QString(name).remove(QLatin1Char('&'));
      connect(button, &QPushButton::clicked, this, [clicked, plain] {
        qInfo().noquote() << QStringLiteral("Lock banner: %1").arg(plain);
        clicked(plain);
      });
    }
    qInfo().noquote() << QStringLiteral("Lock banner: %1").arg(logname::text(QString(line).remove(QLatin1Char('&'))));
    TestSync::singleShot(50, this, [this] {
      QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
      if (!isVisible() || window() == nullptr) {
        return;
      }
      for (const QPushButton* button : std::as_const(m_list)) {
        const QPoint center = button->mapTo(window(), button->rect().center());
        qDebug().noquote() << QStringLiteral("Lock banner %1 at %2,%3")
                                  .arg(button->text().remove(QLatin1Char('&')))
                                  .arg(center.x())
                                  .arg(center.y());
      }
    });
  }

  void clear() { m_shown.clear(); }

private:
  QLabel* m_text = nullptr;
  QHBoxLayout* m_buttons = nullptr;
  QList<QPushButton*> m_list;
  QString m_shown;
};

LockController::LockController(QMainWindow& window, RemoteController& remote, ProjectIndicator& indicator, Host host,
                               QObject* parent)
    : QObject(parent), m_window(window), m_remote(remote), m_indicator(indicator), m_host(std::move(host)) {
  m_pollTimer = new QTimer(this);
  m_pollTimer->setSingleShot(true);
  connect(m_pollTimer, &QTimer::timeout, this, &LockController::poll);
  m_refreshTimer = new QTimer(this);
  connect(m_refreshTimer, &QTimer::timeout, this, [this] { refresh(false); });
  m_idleTimer = new QTimer(this);
  m_idleTimer->setSingleShot(true);
  connect(m_idleTimer, &QTimer::timeout, this, &LockController::idleTimeout);
  m_keepTimer = new QTimer(this);
  m_keepTimer->setSingleShot(true);
  connect(m_keepTimer, &QTimer::timeout, this, [this] {
    // The 15 minutes are over: the request's dialog comes back.
    qInfo().noquote() << QStringLiteral("Edit lock: the time kept for the request is over");
    m_answered.remove(m_keptRequest);
    m_keptRequest.clear();
    schedulePoll(0);
  });
  m_answerTimer = new QTimer(this);
  m_answerTimer->setSingleShot(true);
  connect(m_answerTimer, &QTimer::timeout, this, [this] {
    // No answer within the idle time: released as at the idle time.
    if (m_mode != Mode::Holding || m_shownRequest.isEmpty()) {
      return;
    }
    if (m_blocking > 0 || m_host.busy() || QApplication::activeModalWidget() != nullptr) {
      m_answerTimer->start(1000); // after the job or the dialog
      return;
    }
    QJsonObject request;
    for (const QJsonValue& value : m_lock.value(QStringLiteral("requests")).toArray()) {
      if (str(value.toObject(), "id") == m_shownRequest) {
        request = value.toObject();
      }
    }
    if (request.isEmpty()) {
      return;
    }
    qInfo().noquote() << QStringLiteral("Edit lock request of %1 not answered within %2 min: handing over")
                             .arg(requesterName(request))
                             .arg(m_idleMinutes);
    if (m_lent) {
      // Edited in place in another window (mitcad#2397): that mode ends
      // first, its edits kept (saved when autosave is on).
      handOverLent(request, InPlaceEnd::Keep, QStringLiteral("no answer"));
      return;
    }
    // Autosave on: a version first; off: the changes stay in the window.
    if (m_host.modified() && m_host.autosaveOn() && m_host.canSaveNow()) {
      m_host.saveVersion(tr("Saved automatically before releasing the edit lock"));
    }
    handOver(request, true, QStringLiteral("no answer"));
  });
  m_releaseAction = new QAction(tr("&Release Edit Lock"), this);
  m_releaseAction->setMenuRole(QAction::NoRole);
  connect(m_releaseAction, &QAction::triggered, this, [this] {
    qInfo().noquote() << QStringLiteral("Project indicator menu chose Release Edit Lock");
    releaseByUser();
  });
  m_detailsAction = new QAction(tr("Edit Lock &Details…"), this);
  m_detailsAction->setMenuRole(QAction::NoRole);
  connect(m_detailsAction, &QAction::triggered, this, [this] {
    qInfo().noquote() << QStringLiteral("Project indicator menu chose Edit Lock Details");
    showDetails();
  });
  m_heldTimer = new QTimer(this);
  connect(m_heldTimer, &QTimer::timeout, this, [this] {
    // The locks held for Edit in Place (mitcad#2389), as the design's own.
    const QList<QString> paths = m_held.keys();
    for (const QString& path : paths) {
      refreshHeld(path, QString());
    }
  });
  // Their requests (mitcad#2397), as the design's own polls read them.
  m_heldPollTimer = new QTimer(this);
  m_heldPollTimer->setSingleShot(true);
  connect(m_heldPollTimer, &QTimer::timeout, this, &LockController::pollHeld);
  m_heldKeepTimer = new QTimer(this);
  m_heldKeepTimer->setSingleShot(true);
  connect(m_heldKeepTimer, &QTimer::timeout, this, [this] {
    qInfo().noquote() << QStringLiteral("Edit lock for Edit in Place: the time kept for the request is over");
    m_heldAnswered.remove(m_heldKeptRequest);
    m_heldKeptRequest.clear();
    if (!m_held.isEmpty()) {
      m_heldPollTimer->start(0);
    }
  });
  m_heldAnswerTimer = new QTimer(this);
  m_heldAnswerTimer->setSingleShot(true);
  connect(m_heldAnswerTimer, &QTimer::timeout, this, [this] {
    // No answer within the idle time: handed over as the design's own tab
    // does, the mode ended with its edits kept.
    if (m_heldShownRequest.isEmpty() || !m_held.contains(m_heldShownPath)) {
      return;
    }
    if (m_blocking > 0 || m_host.busy() || QApplication::activeModalWidget() != nullptr) {
      m_heldAnswerTimer->start(1000); // after the job or the dialog
      return;
    }
    const QJsonObject request = m_heldShown;
    const QString path = m_heldShownPath;
    qInfo().noquote() << QStringLiteral("Edit lock request of %1 not answered within %2 min: handing it over")
                             .arg(requesterName(request))
                             .arg(m_heldIdleMinutes);
    handOverHeld(path, request, InPlaceEnd::Keep, QStringLiteral("no answer"));
  });
  m_lastActivity = QDateTime::currentDateTimeUtc();
  connect(&m_remote, &RemoteController::stateChanged, this, &LockController::finishSavedTransition,
          Qt::QueuedConnection);
  // A design outside projects (mitcad#5170). What changes in the window
  // waits until the model's worker is idle, as a task's answer does.
  m_fileLock = new DesignFileLock([](double seconds) { return scaledMs(seconds); }, this);
  connect(m_fileLock, &DesignFileLock::changed, this, [this](DesignFileLock::State before) {
    m_host.whenIdle([this, before, generation = m_generation] {
      if (generation == m_generation) { // else another design
        fileLockChanged(before);
      }
    });
  });
}

LockController::~LockController() {
  m_queue.clear();
  delete m_task;
}

void LockController::startUp() {
  m_bar = new QToolBar(tr("Edit Lock"), &m_window);
  m_bar->setObjectName(QStringLiteral("lockBar"));
  m_bar->setMovable(false);
  m_bar->setFloatable(false);
  m_bar->toggleViewAction()->setVisible(false);
  m_banner = new LockBanner(m_bar);
  m_bar->addWidget(m_banner);
  m_window.addToolBarBreak(Qt::TopToolBarArea);
  m_window.addToolBar(Qt::TopToolBarArea, m_bar);
  m_bar->hide();
  updateIndicator();
}

void LockController::setLiveLink(LiveLink* link) {
  m_live = link;
  publishOpen();
}

bool LockController::isReadOnly() const { return m_mode == Mode::ReadOnly; }

QString LockController::readOnlyReason() const {
  if (!isReadOnly()) {
    return {};
  }
  if (!m_lock.isEmpty() && !m_lock.value(QStringLiteral("mine")).toBool()) {
    return tr("%1 is read-only: %2 is editing it.").arg(fileName(), ownerName(m_lock));
  }
  if (m_why == Why::Opened) {
    return tr("%1 is read-only: it was opened without an edit lock.").arg(fileName());
  }
  return tr("%1 is read-only: it has no edit lock of yours.").arg(fileName());
}

QString LockController::fileName() const {
  return m_path.isEmpty() ? tr("The design") : QFileInfo(m_path).fileName();
}

QString LockController::relativeOf(const QString& path) const {
  return QDir::fromNativeSeparators(QDir(m_root).relativeFilePath(path));
}

QList<QAction*> LockController::actions() const {
  QList<QAction*> list;
  if (m_mode == Mode::Holding) {
    list << m_releaseAction;
  }
  if (m_mode != Mode::None) {
    list << m_detailsAction;
  }
  return list;
}

// ---------------------------------------------------------------------------
// Tasks

QJsonObject LockController::lockCommand(const char* name, QJsonObject fields) const {
  fields.insert(QStringLiteral("cmd"), QLatin1String(name));
  fields.insert(QStringLiteral("session"), m_host.session().toLower());
  // The holder or requester is the project's author, as for versions;
  // Preferences' default author when the project has none.
  const VersionSettings defaults = VersionSettings::load();
  if (defaults.complete()) {
    fields.insert(QStringLiteral("fallback_author"), defaults.author());
  }
  return fields;
}

RemoteTask* LockController::lockTask(const QString& name, const QList<QJsonObject>& commands,
                                     const QString& in) {
  QList<QByteArray> jsons;
  for (const QJsonObject& command : commands) {
    jsons << compactJson(command);
  }
  const QString folder = in.isEmpty() ? m_root : in;
  const QByteArray root = folder.toUtf8();
  RemoteTask* task = RemoteTask::custom(
      name,
      [root, jsons](const SyncControl& control) {
        // A project of the thread's own; the core shares what it saw of the
        // lock refs between the projects of a folder.
        const rust::Box<Project> project = open_project(rustStr(root));
        QJsonObject answer = parseObject(project->command_with(rustStr(jsons.first()), control));
        if (jsons.size() > 1 && errorClassOf(answer).isEmpty()) {
          // The view after it (lock_status without the network).
          answer.insert(QStringLiteral("view"), parseObject(project->command_with(rustStr(jsons.at(1)), control)));
        }
        return answer;
      },
      this);
  // In the project's version queue (mitcad#1895): never beside its push,
  // fetch or sync.
  task->setProject(folder);
  return task;
}

void LockController::startTask(RemoteTask* task, std::function<void(const QJsonObject&)> done) {
  if (m_task != nullptr || m_blocking > 0) {
    // After the running one (or the blocking flow).
    QPointer<RemoteTask> pending(task);
    const quint64 generation = m_generation;
    m_queue.push_back([this, pending, generation, done = std::move(done)]() mutable {
      if (pending == nullptr) {
        return;
      }
      if (generation != m_generation) {
        pending->deleteLater();
        return;
      }
      startTask(pending, std::move(done));
    });
    return;
  }
  m_task = task;
  m_taskDone = std::move(done);
  m_taskGeneration = m_generation;
  connect(task, &RemoteTask::finished, this, &LockController::taskFinished);
  task->start();
}

void LockController::taskFinished() {
  RemoteTask* task = m_task;
  if (task == nullptr) {
    return;
  }
  m_task = nullptr;
  const QJsonObject answer = task->answer();
  std::function<void(const QJsonObject&)> done = std::move(m_taskDone);
  m_taskDone = nullptr;
  const quint64 generation = m_taskGeneration;
  task->deleteLater();
  // The window's document may be the model worker's now: after its job.
  m_host.whenIdle([this, generation, done = std::move(done), answer] {
    if (generation == m_generation && done) {
      done(answer);
    }
    if (m_task == nullptr && m_blocking == 0 && !m_queue.empty()) {
      std::function<void()> next = std::move(m_queue.front());
      m_queue.pop_front();
      next();
    }
  });
}

void LockController::dropRunning() {
  ++m_generation;
  m_queue.clear();
  if (m_task != nullptr) {
    QObject waiting;
    bool finished = false;
    const QPointer<RemoteTask> pending = m_task;
    connect(m_task, &RemoteTask::finished, &waiting, [&finished] { finished = true; });
    m_task->cancel();
    waitDialogUntil([&] { return finished || pending == nullptr; });
  }
}

QJsonObject LockController::runNow(RemoteTask* task, const QString& label, int limitSeconds) {
  ++m_blocking;
  m_pollTimer->stop();
  dropRunning();
  const QJsonObject answer = waitWithProgress(task, label, limitSeconds);
  --m_blocking;
  if (m_blocking == 0 && m_task == nullptr && !m_queue.empty()) {
    std::function<void()> next = std::move(m_queue.front());
    m_queue.pop_front();
    next();
  }
  return answer;
}

QJsonObject LockController::runAside(RemoteTask* task, const QString& label) {
  // The running task goes on, its answer taken; the new one waits for it
  // in the project's version queue, and the next ones for this one.
  ++m_blocking;
  const QJsonObject answer = waitWithProgress(task, label, 0);
  --m_blocking;
  if (m_blocking == 0 && m_task == nullptr && !m_queue.empty()) {
    std::function<void()> next = std::move(m_queue.front());
    m_queue.pop_front();
    next();
  }
  return answer;
}

QJsonObject LockController::waitWithProgress(RemoteTask* task, const QString& label, int limitSeconds) {
  QJsonObject answer;
  {
    // No dialog while the user's session ends (mitcad#5442): nothing may
    // wait for an answer then.
    std::optional<QProgressDialog> dialog;
    if (!m_sessionEnding) {
      dialog.emplace(label, tr("Cancel"), 0, 0, &m_window);
      dialog->setWindowTitle(tr("Edit Lock"));
      dialog->setWindowModality(Qt::WindowModal);
      prepareProgressDialog(&*dialog);
      dialog->setMinimumDuration(400);
      dialog->setAutoReset(false);
      dialog->setAutoClose(false);
    }
    QObject waiting;
    bool finished = false;
    const QPointer<RemoteTask> pending = task;
    if (dialog) {
      connect(&*dialog, &QProgressDialog::canceled, task, &RemoteTask::cancel);
    }
    connect(task, &RemoteTask::finished, &waiting, [&finished] { finished = true; });
    QTimer limit;
    if (limitSeconds > 0) {
      // MitCad closes (mitcad#1895): the lock is left to go stale.
      limit.setSingleShot(true);
      connect(&limit, &QTimer::timeout, task, [task, limitSeconds] {
        qInfo().noquote() << QStringLiteral("Edit lock task %1 stopped after %2 s: MitCad closes")
                                 .arg(task->name())
                                 .arg(limitSeconds);
        task->cancel();
      });
      limit.start(limitSeconds * 1000);
    }
    task->start();
    waitDialogUntil([&] { return finished || pending == nullptr; });
    if (dialog) {
      if (pending != nullptr) {
        disconnect(&*dialog, nullptr, pending.data(), nullptr);
      }
      dialog->reset();
    }
    if (pending != nullptr) {
      answer = pending->answer();
      delete pending.data();
    }
  }
  return answer;
}

bool LockController::waitUntilTaken() {
  if (m_mode != Mode::Taking) {
    return true;
  }
  QProgressDialog dialog(tr("Taking the edit lock of %1…").arg(fileName()), tr("Cancel"), 0, 0, &m_window);
  dialog.setWindowTitle(tr("Edit Lock"));
  dialog.setWindowModality(Qt::WindowModal);
  prepareProgressDialog(&dialog);
  dialog.setMinimumDuration(400);
  dialog.setAutoReset(false);
  dialog.setAutoClose(false);
  bool canceled = false;
  connect(&dialog, &QProgressDialog::canceled, &dialog, [&canceled] { canceled = true; });
  const QPointer<LockController> self(this);
  waitDialogUntil([&] { return canceled || self == nullptr || m_mode != Mode::Taking; });
  dialog.reset();
  return self != nullptr && m_mode != Mode::Taking;
}

// ---------------------------------------------------------------------------
// The design

bool LockController::lockable(QString* why) const {
  const ProjectState project = m_host.project();
  QString reason;
  if (m_path.isEmpty()) {
    reason = QStringLiteral("an untitled design");
  } else if (project.kind != ProjectState::Kind::Cloud) {
    reason = QStringLiteral("not a Cloud project");
  } else if (!inside(m_path, project.root)) {
    reason = QStringLiteral("outside the project");
  } else if (QFileInfo(m_path).suffix().compare(QLatin1String("mitcad"), Qt::CaseInsensitive) != 0) {
    reason = QStringLiteral("not a design");
  } else if (QFileInfo::exists(QDir(project.root).filePath(QStringLiteral("mitcad-library.json")))) {
    reason = QStringLiteral("a library repository");
  }
  if (why != nullptr) {
    *why = reason;
  }
  return reason.isEmpty();
}

bool LockController::remoteRefuses() const {
  const ProjectState project = m_host.project();
  const auto known = m_probes.constFind(project.root + QLatin1Char('|') + project.remoteUrl);
  return known != m_probes.constEnd() && !known->first;
}

void LockController::readSettings() {
  const QString root = m_root.isEmpty() ? m_host.project().root : m_root;
  if (root.isEmpty()) {
    return;
  }
  const QJsonObject settings = localCommand(root, {{QStringLiteral("cmd"), QStringLiteral("project_settings")}});
  const QJsonObject locks = obj(obj(settings, "shared"), "edit_locks");
  m_locksOn = locks.value(QStringLiteral("enabled")).toBool(true);
  m_idleMinutes = std::clamp(locks.value(QStringLiteral("idle_minutes")).toInt(10), 1, 120);
  m_projectPollSeconds = std::clamp(locks.value(QStringLiteral("poll_seconds")).toInt(10), 5, 600);
}

void LockController::resetDesign() {
  ++m_generation;
  m_fileLock->release();
  m_queue.clear();
  stopTimers();
  m_pollTimer->stop();
  m_keepTimer->stop();
  m_answerTimer->stop();
  if (m_dialog != nullptr) {
    m_dialog->close();
  }
  closeAnswerDialog();
  m_mode = Mode::None;
  m_why = Why::HeldByOther;
  m_root.clear();
  m_path.clear();
  m_pendingSaved.clear();
  m_relative.clear();
  m_fileId.clear();
  m_myName.clear();
  m_lock = QJsonObject();
  m_view = QJsonObject();
  m_requested = false;
  m_granted = false;
  m_requestState.clear();
  m_declined.clear();
  m_idle = false;
  m_kept = false;
  m_offline = false;
  m_following = false;
  m_lostText.clear();
  m_releasedText.clear();
  m_checkedHead.clear();
  m_syncAfterCheck = false;
  m_newerWhileTaking = false;
  m_checkedWhileTaking = false;
  m_shownRequest.clear();
  m_answered.clear();
  m_keptRequest.clear();
  m_receipts.clear();
  m_alsoOpen.clear();
  m_offlineAsked.clear();
  m_takeRetries = 0;
}

void LockController::designOpened(const QString& path, bool readOnly) {
  const QString absolute = path.isEmpty() ? QString() : QDir::cleanPath(QFileInfo(path).absoluteFilePath());
  const bool wasReadOnly = isReadOnly();
  if (!absolute.isEmpty() && samePath(absolute, m_path) && !(readOnly && !wasReadOnly)) {
    // The same file again (a sync, a restore, the editor's version shown):
    // its lock stays; changes kept from editing are gone if it was read
    // from the file (or the editor's version shown, newerVersion).
    m_kept = m_kept && m_host.modified();
    m_following = false;
    if (m_mode == Mode::None && !m_root.isEmpty() && !remoteRefuses()) {
      // A sync may have turned edit locks on for everyone.
      readSettings();
      if (m_locksOn) {
        m_path.clear();
        designOpened(absolute, false);
        return;
      }
    }
    updateBanner();
    return;
  }
  resetDesign();
  m_path = absolute;
  const ProjectState project = m_host.project();
  QString why;
  const bool canLock = lockable(&why);
  if (canLock) {
    m_root = QDir::cleanPath(project.root);
    m_relative = relativeOf(m_path);
    m_fileId = QString::fromLatin1(QCryptographicHash::hash(m_relative.toUtf8(), QCryptographicHash::Sha256).toHex());
    readSettings();
  }
  if (readOnly) {
    m_mode = Mode::ReadOnly;
    m_why = Why::Opened;
    qInfo().noquote() << QStringLiteral("Edit lock: %1 opened read-only, without an edit lock")
                             .arg(logname::file(fileName()));
    if (!wasReadOnly) {
      m_host.readOnlyChanged();
    }
    if (canLock && m_locksOn) {
      schedulePoll(0);
    }
    publishOpen();
    updateIndicator();
    updateBanner();
    return;
  }
  if (!canLock || !m_locksOn || remoteRefuses()) {
    if (project.kind == ProjectState::Kind::Cloud && !m_path.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Edit lock: none for %1 (%2)")
                               .arg(logname::file(fileName()), !canLock   ? why
                                                : m_locksOn ? QStringLiteral("the remote does not accept lock references")
                                                            : QStringLiteral("edit locks off"));
    }
    if (wasReadOnly) {
      m_host.readOnlyChanged();
    }
    // Who has the design open is told all the same (a Cloud project's).
    publishOpen();
    updateIndicator();
    updateBanner();
    if (!canLock && fileLockable()) {
      takeFile(); // outside projects: its owner file (mitcad#5170)
    }
    return;
  }
  m_mode = Mode::Taking;
  m_lastActivity = QDateTime::currentDateTimeUtc();
  if (wasReadOnly) {
    m_host.readOnlyChanged();
  }
  updateIndicator();
  updateBanner();
  take();
}

bool LockController::designClosing(const QString& next, bool readOnly) {
  if (!next.isEmpty() && samePath(next, m_path) && !(readOnly && !isReadOnly())) {
    return true; // the same design again
  }
  if (syncNeedsChoice()) {
    // What the project is known to be in decides, not a server answer still
    // to come (mitcad#1916): its sync stopped for choices, or its versions
    // and the remote's newer ones need a replay that may. The choice is
    // asked before the lock goes, and Resolve Sync keeps the design
    // (mitcad#131); the sync waits in the project's version queue under a
    // progress that keeps the window painting.
    if (!closeLock(false)) {
      return false;
    }
  } else {
    // Its versions sent and its lock released in the project's version
    // queue (mitcad#1895): Save As, Save to Project, New Design and Open go
    // on at once, however slow the server is.
    closeInBackground();
  }
  // The design is gone: what follows (its project, the next design) starts
  // afresh.
  const bool wasReadOnly = isReadOnly();
  resetDesign();
  if (wasReadOnly) {
    m_host.readOnlyChanged();
  }
  updateIndicator();
  updateBanner();
  return true;
}

bool LockController::syncNeedsChoice() const {
  if (m_mode != Mode::Holding || !sameFolderPath(m_host.project().root, m_root)) {
    return false;
  }
  // The remote controller's state is the current project's (the last
  // check, sync or push), read from the repository without the server.
  const ProjectIndicator::Remote remote = m_remote.indicatorState();
  return remote.conflict || (remote.ahead > 0 && remote.behind > 0);
}

void LockController::designSaved(const QString& path) {
  if (samePath(path, m_path)) {
    // Save As may have returned to the still-held original after a
    // cancelled sync. The latest saved name supersedes that pending move.
    if (!m_pendingSaved.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Edit lock: Save As returned to %1, cancelling pending transfer to %2")
                               .arg(logname::file(fileName()), logname::file(QFileInfo(m_pendingSaved).fileName()));
      m_pendingSaved.clear();
    }
    if (m_mode == Mode::Holding) {
      // Its base is the version just recorded.
      const QString head =
          str(localCommand(m_root, {{QStringLiteral("cmd"), QStringLiteral("info")}}), "head");
      refresh(false, head);
    }
    return;
  }
  // Saved under another name: that file is the window's design now.
  if (!m_path.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Edit lock: %1 saved as %2")
                             .arg(logname::file(fileName()), logname::file(QFileInfo(path).fileName()));
  }
  if (!designClosing(path, false)) {
    // The window has already saved under its new name. Resolve Sync kept
    // the original design's lock alive; do not reset that controller and
    // abandon its refresh/poll timers before the conflict is resolved.
    m_pendingSaved = path;
    qInfo().noquote() << QStringLiteral("Edit lock: keeping %1 until sync completes for Save As %2")
                             .arg(logname::file(fileName()), logname::file(QFileInfo(path).fileName()));
    return;
  }
  designOpened(path, false);
}

void LockController::finishSavedTransition() {
  if (m_pendingSaved.isEmpty() || !sameFolderPath(m_host.project().root, m_root)) {
    return;
  }
  const ProjectIndicator::Remote remote = m_remote.indicatorState();
  if (!remote.busy.isEmpty() || remote.conflict || !remote.problem.isEmpty() ||
      remote.ahead != 0 || remote.behind != 0) {
    return;
  }
  if (m_blocking > 0 || m_host.busy() || QApplication::activeModalWidget() != nullptr) {
    QTimer::singleShot(100, this, &LockController::finishSavedTransition);
    return;
  }
  const QString saved = m_pendingSaved;
  qInfo().noquote() << QStringLiteral("Edit lock: sync complete, finishing Save As %1")
                           .arg(logname::file(QFileInfo(saved).fileName()));
  designSaved(saved);
}

void LockController::projectChanged() {
  if (m_path.isEmpty()) {
    return;
  }
  if (m_fileLock->active() && !fileLockable()) {
    // Its folder became a project: no owner file there (mitcad#5170).
    const bool wasReadOnly = fileReadOnly();
    m_fileLock->release();
    if (wasReadOnly) {
      editableAgain();
    }
  }
  const ProjectState project = m_host.project();
  const bool sameProject = !m_root.isEmpty() && project.kind == ProjectState::Kind::Cloud &&
                           sameFolderPath(project.root, m_root);
  if (sameProject || (m_root.isEmpty() && m_mode == Mode::ReadOnly)) {
    return;
  }
  if (!m_root.isEmpty() && !sameFolderPath(project.root, m_root)) {
    // Another project is the current one before the design goes (New
    // Project, Open from Cloud): its lock goes when it closes
    // (designClosing).
    return;
  }
  if (!m_root.isEmpty()) {
    // No longer a Cloud project (stopped syncing).
    const QString path = m_path;
    const bool wasReadOnly = isReadOnly();
    resetDesign();
    m_path = path;
    qInfo().noquote() << QStringLiteral("Edit lock: none for %1 (the project changed)").arg(logname::file(fileName()));
    if (wasReadOnly) {
      m_host.readOnlyChanged();
    }
    updateIndicator();
    updateBanner();
    return;
  }
  if (m_mode == Mode::None && lockable()) {
    // Shared (Local -> Cloud): the open design takes its lock.
    const QString path = m_path;
    m_path.clear();
    designOpened(path, false);
  }
}

bool LockController::quitting() {
  if (!closeLock(true)) {
    return false;
  }
  resetDesign();
  return true;
}

void LockController::sessionEnding() {
  if (!m_root.isEmpty() && m_mode != Mode::None) {
    m_pollTimer->stop();
    stopTimers();
    closeAnswerDialog();
    if (m_dialog != nullptr) {
      m_dialog->close();
    }
    if (m_mode == Mode::Holding || m_mode == Mode::Unconfirmed || m_mode == Mode::Taking || m_requested) {
      // No sync first: a conflict would need a choice; the versions wait in
      // the project and go the next time it opens.
      constexpr int kSessionEndSeconds = 2;
      const QScopedValueRollback<bool> quiet(m_sessionEnding, true);
      qInfo().noquote() << QStringLiteral("Edit lock: the session ends: %1's lock released, versions sent later")
                               .arg(logname::file(fileName()));
      releaseAll(QString(), kSessionEndSeconds);
      if (m_mode == Mode::Holding) {
        publishLock(QJsonObject());
      }
    }
  }
  if (!m_root.isEmpty() && m_live != nullptr) {
    m_live->publishOpen(m_root, m_relative, QString());
  }
  resetDesign();
}

void LockController::settingsChanged() {
  if (m_path.isEmpty() || m_fileLock->active()) {
    return; // no design, or one outside projects (mitcad#5170)
  }
  const bool wasOn = m_locksOn;
  readSettings();
  if (!m_locksOn && m_mode != Mode::None && wasOn) {
    locksTurnedOff();
  } else if (m_locksOn && m_mode == Mode::None && lockable()) {
    const QString path = m_path;
    m_path.clear();
    designOpened(path, false);
  } else if (m_mode == Mode::Holding) {
    startHoldingTimers();
    refresh(true);
  }
}

void LockController::stoppingSync() {
  if (m_mode == Mode::None || m_root.isEmpty()) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Edit lock: the project stops syncing");
  releaseAll(tr("Releasing the edit lock of %1…").arg(fileName()));
  const QString path = m_path;
  const bool wasReadOnly = isReadOnly();
  publishLock(QJsonObject());
  if (m_live != nullptr) {
    m_live->publishOpen(m_root, m_relative, QString());
  }
  resetDesign();
  m_path = path;
  if (wasReadOnly) {
    m_host.readOnlyChanged();
  }
  updateIndicator();
  updateBanner();
}

void LockController::changesSaved() {
  m_kept = false;
  updateBanner();
}

// ---------------------------------------------------------------------------
// A design outside projects: its owner file (mitcad#5170)

bool LockController::fileLockable() const {
  return !m_path.isEmpty() && m_root.isEmpty() &&
         QFileInfo(m_path).suffix().compare(QLatin1String("mitcad"), Qt::CaseInsensitive) == 0 &&
         m_host.locksFiles() && find_project(rustStr(m_path.toUtf8())).empty();
}

void LockController::takeFile(bool takeOver) {
  m_fileLock->take(m_path, m_host.session(), VersionSettings::load().name, takeOver);
}

bool LockController::fileReadOnly() const {
  return isReadOnly() && m_root.isEmpty() && (m_why == Why::HeldByOther || m_why == Why::Lost);
}

void LockController::editableAgain() {
  if (m_dialog != nullptr) {
    m_dialog->close();
  }
  m_mode = Mode::None;
  m_lock = QJsonObject();
  m_kept = false;
  m_lostText.clear();
  m_host.readOnlyChanged();
  updateIndicator();
  updateBanner();
}

// The owner as this controller keeps a lock (the banner, the indicator,
// what refuses an edit): its name with its computer's, unless both are the
// user's own here.
QJsonObject LockController::fileLockJson(bool takenOver) const {
  return fileLockJson(m_fileLock->other(), m_fileLock->mine(), takenOver);
}

QJsonObject LockController::fileLockJson(const DesignOwner& owner, const DesignOwner& self, bool takenOver) const {
  const bool mine = sameUser(owner, self);
  QString name = owner.name.isEmpty() ? LockController::tr("someone") : owner.name;
  if (!owner.computer.isEmpty() && !(mine && sameComputer(owner, self))) {
    name = tr("%1 on %2").arg(name, owner.computer);
  }
  QJsonObject lock{{QStringLiteral("owner"), QJsonObject{{QStringLiteral("name"), name}}},
                   {QStringLiteral("mine"), false},
                   {QStringLiteral("same_owner"), mine},
                   {QStringLiteral("state"), QStringLiteral("held")},
                   {QStringLiteral("taken_at"), isoNow(owner.since)},
                   {QStringLiteral("active_at"), isoNow(owner.active)}};
  if (takenOver) {
    lock.insert(QStringLiteral("taken_from"), QJsonObject{{QStringLiteral("reason"), QStringLiteral("take_over")}});
  }
  return lock;
}

// The lock was in the state `before` and changed; it may have changed again
// since (the model was busy), so what it is now decides.
void LockController::fileLockChanged(DesignFileLock::State before) {
  using State = DesignFileLock::State;
  switch (m_fileLock->state()) {
  case State::Ours:
  case State::Failed:
    if (isReadOnly()) { // Edit or Take Over
      const bool kept = m_kept;
      const QString who = m_lock.isEmpty() ? QString() : ownerName(m_lock);
      editableAgain();
      if (!kept) {
        bringFileUpToDate(who);
      }
    }
    if (m_fileLock->state() == State::Failed) {
      if (m_fileLock->unread()) {
        m_host.inform(tr("Someone may be editing %1: MitCad cannot read the lock file beside it.").arg(fileName()),
                      true);
      } else {
        m_host.inform(tr("%1 is not locked while you edit it: MitCad cannot write its lock file beside it.")
                          .arg(fileName()),
                      false);
      }
    }
    return;
  case State::Other:
    if (before == State::Taking && m_fileLock->takeOverFailed()) {
      // The one who has it does not know: the window stays read-only.
      const QJsonObject lock = fileLockJson(false);
      turnReadOnly(Why::HeldByOther, lock);
      m_host.status(tr("Could not take over %1: MitCad cannot write its lock file. %2 still has the design.")
                        .arg(fileName(), ownerName(lock)),
                    true);
    } else if (before == State::Taking || (before == State::Failed && !isReadOnly())) {
      const QJsonObject lock = fileLockJson(false);
      qInfo().noquote() << QStringLiteral("Edit lock held: %1 by %2 (since %3)")
                               .arg(logname::file(fileName()), ownerName(lock), str(lock, "taken_at"));
      turnReadOnly(Why::HeldByOther, lock);
      showFileLockDialog();
    } else if (fileReadOnly()) {
      m_lock = fileLockJson(false); // last active, or the next one who has it
      updateIndicator();
      updateBanner();
    } else if (!isReadOnly()) {
      lost(fileLockJson(true));
    }
    return;
  case State::Free:
    if (fileReadOnly()) {
      m_lock = QJsonObject();
      updateIndicator();
      updateBanner();
    } else if (!isReadOnly()) {
      takeFile(); // gone again before this window turned read-only
    }
    return;
  case State::None:
  case State::Taking:
    return;
  }
}

void LockController::showFileLockDialog() {
  if (m_dialog != nullptr) {
    m_dialog->close();
  }
  const DesignOwner& owner = m_fileLock->other();
  const bool mine = sameUser(owner, m_fileLock->mine());
  const bool here = sameComputer(owner, m_fileLock->mine());
  const QString since = clockText(owner.since);
  const QString active = agoText(owner.active);
  QString text;
  if (mine && here) {
    text = tr("You have this design open elsewhere (since %1, last active %2).").arg(since, active);
  } else if (mine) {
    text = tr("You have this design open on %1 (since %2, last active %3).").arg(owner.computer, since, active);
  } else {
    text = heldText(m_lock);
  }
  // Another computer's MitCad may have ended without this one seeing it: the
  // time since it was active says how likely that is.
  const bool away = !here && owner.active.isValid() &&
                    owner.active.secsTo(QDateTime::currentDateTimeUtc()) > 60 * m_idleMinutes;
  QString details = tr("Take Over makes %1 editable here at once; the other window turns read-only and keeps its "
                       "unsaved changes.")
                        .arg(fileName());
  if (away) {
    details += QLatin1Char(' ') + tr("It was not used there for a while: that MitCad may no longer run.");
  }
  auto* box = new QMessageBox(mine ? QMessageBox::Question : QMessageBox::Information, tr("Edit Lock"), text,
                              QMessageBox::NoButton, &m_window);
  box->setAttribute(Qt::WA_DeleteOnClose);
  box->setTextFormat(Qt::PlainText);
  box->setInformativeText(details);
  QPushButton* takeOver = box->addButton(tr("&Take Over"), QMessageBox::AcceptRole);
  QPushButton* readOnly = box->addButton(mine ? tr("&Open Read-Only") : tr("&Continue Read-Only"),
                                         QMessageBox::RejectRole);
  box->setDefaultButton(readOnly);
  const QString stay = mine ? QStringLiteral("Open Read-Only") : QStringLiteral("Continue Read-Only");
  qInfo().noquote() << QStringLiteral("Edit lock dialog: %1 [Take Over, %2]").arg(logname::text(text), stay);
  connect(box, &QMessageBox::finished, this, [this, box, takeOver, stay, generation = m_generation] {
    if (generation != m_generation) {
      return;
    }
    if (box->clickedButton() == takeOver) {
      qInfo().noquote() << QStringLiteral("Edit lock dialog: Take Over");
      takeFile(true);
    } else {
      qInfo().noquote() << QStringLiteral("Edit lock dialog: %1").arg(stay);
    }
  });
  m_dialog = box;
  prepareModal(box);
  showDialog(box);
}

bool LockController::confirmFileLock() {
  if (m_fileLock->confirm()) {
    return true;
  }
  if (!isReadOnly()) {
    // The lock's own event (fileLockChanged) may still wait for the model.
    if (m_fileLock->wasOurs()) {
      lost(fileLockJson(true));
    } else {
      turnReadOnly(Why::HeldByOther, fileLockJson(false));
      m_host.status(readOnlyReason(), true);
    }
  }
  return false;
}

void LockController::bringFileUpToDate(const QString& who) {
  // As the lock of a project's design brings it up to date when it is
  // taken: what the one before saved is what is edited from here on. Once
  // the window has turned editable.
  QTimer::singleShot(0, this, [this, who, generation = m_generation] {
    if (generation != m_generation || isReadOnly() || m_host.busy()) {
      return;
    }
    const QString at = clockText(QFileInfo(m_path).lastModified());
    QString error;
    if (!m_host.readAgain(error)) {
      if (!error.isEmpty()) {
        m_host.status(tr("Could not read %1 again: %2").arg(QDir::toNativeSeparators(m_path), error), true);
      }
      return; // as it was: Save compares the file
    }
    qInfo().noquote() << QStringLiteral("Edit lock: %1 brought up to date (read again)").arg(logname::file(fileName()));
    m_host.status(who.isEmpty() ? tr("Updated to the version saved at %1.").arg(at)
                                : tr("Updated to %1's version saved at %2.").arg(who, at),
                  false);
  });
}

LockController::WriteLock LockController::lookAside(const QString& absolute, bool forMode) const {
  WriteLock result;
  if (!m_host.locksFiles() || !find_project(rustStr(absolute.toUtf8())).empty()) {
    return result;
  }
  const DesignOwner self = ownerHere(m_host.session(), VersionSettings::load().name);
  const OwnerAnswer answer = lookAtOwner(absolute, self);
  if (answer.kind != OwnerAnswer::Kind::Other) {
    return result;
  }
  const QString name = QFileInfo(absolute).fileName();
  const QJsonObject lock = fileLockJson(answer.owner, self, false);
  const QString since = clockText(answer.owner.since);
  result.allowed = false;
  if (sameUser(answer.owner, self)) {
    result.refusal = forMode ? tr("You are editing %1 in another window or on another computer (since %2): it "
                                  "cannot be edited in place here. Close it there first.")
                                   .arg(name, since)
                             : tr("You are editing %1 in another window or on another computer (since %2): the "
                                  "changes made in place are not saved to it. Close it there first.")
                                   .arg(name, since);
  } else {
    result.refusal = forMode ? tr("%1 is being edited by %2 (since %3): it cannot be edited in place.")
                                   .arg(name, ownerName(lock), since)
                             : tr("%1 is being edited by %2 (since %3): the changes made in place are not saved to it.")
                                   .arg(name, ownerName(lock), since);
  }
  qInfo().noquote() << QStringLiteral("Edit lock for %1: %2 held by %3: %4")
                           .arg(forMode ? QStringLiteral("Edit in Place") : QStringLiteral("writing"),
                                logname::file(name),
                                ownerName(lock), forMode ? QStringLiteral("not started") : QStringLiteral("not written"));
  return result;
}

void LockController::fileLocksChanged() {
  if (m_fileLock->active() && !m_host.locksFiles()) {
    qInfo().noquote() << QStringLiteral("Design locks off: %1").arg(logname::file(fileName()));
    const bool wasReadOnly = fileReadOnly();
    m_fileLock->release();
    if (wasReadOnly) {
      editableAgain();
    }
  } else if (!m_fileLock->active() && m_mode == Mode::None && fileLockable()) {
    takeFile();
  }
}

// ---------------------------------------------------------------------------
// Another design written from this window (Edit in Place, mitcad#2353), or
// edited in it for a whole mode (mitcad#2389)

LockController::WriteLock LockController::takeForWrite(const QString& path) { return takeAside(path, false); }

LockController::WriteLock LockController::recheckSourceWrite(const QString& path) {
  return takeAside(path, false, true);
}

void LockController::releaseAfterWrite(const QString& path) {
  const QString absolute = QDir::cleanPath(QFileInfo(path).absoluteFilePath());
  releaseAside(absolute, QDir::cleanPath(m_host.project().root), false);
}

LockController::WriteLock LockController::holdLock(const QString& path) {
  const QString absolute = QDir::cleanPath(QFileInfo(path).absoluteFilePath());
  const WriteLock result = takeAside(absolute, true);
  if (result.taken) {
    const QString root = QDir::cleanPath(m_host.project().root);
    m_held.insert(absolute, root);
    // Refreshed as the window's own design's lock is: every half idle time.
    const QJsonObject settings = localCommand(root, {{QStringLiteral("cmd"), QStringLiteral("project_settings")}});
    const QJsonObject locks = obj(obj(settings, "shared"), "edit_locks");
    m_heldIdleMinutes = std::clamp(locks.value(QStringLiteral("idle_minutes")).toInt(10), 1, 120);
    m_heldPollSeconds = std::clamp(locks.value(QStringLiteral("poll_seconds")).toInt(10), 5, 600);
    m_heldTimer->start(scaledMs(m_heldIdleMinutes * 60.0 / 2.0));
    // Its requests read as the design's own polls read them (mitcad#2397).
    m_heldOffline = false;
    m_heldPollTimer->start(scaledMs(
        m_live != nullptr && m_live->liveConnected(root) ? 120 : m_heldPollSeconds));
  }
  return result;
}

bool LockController::heldLock(const QString& path) const {
  return m_held.contains(QDir::cleanPath(QFileInfo(path).absoluteFilePath()));
}

void LockController::heldSaved(const QString& path) {
  const QString absolute = QDir::cleanPath(QFileInfo(path).absoluteFilePath());
  const auto held = m_held.constFind(absolute);
  if (held == m_held.constEnd()) {
    return;
  }
  refreshHeld(absolute, str(localCommand(*held, {{QStringLiteral("cmd"), QStringLiteral("info")}}), "head"));
}

void LockController::releaseHeld(const QString& path) {
  const QString absolute = QDir::cleanPath(QFileInfo(path).absoluteFilePath());
  const auto held = m_held.constFind(absolute);
  if (held == m_held.constEnd()) {
    return;
  }
  const QString root = *held;
  m_held.erase(held);
  if (m_held.isEmpty()) {
    m_heldTimer->stop();
    m_heldPollTimer->stop();
  }
  if (m_heldShownPath == absolute) {
    closeHeldAnswerDialog();
  }
  if (absolute == m_handingOver) {
    return; // handed over to a requester (handOverHeld), not released
  }
  releaseAside(absolute, root, true);
}

void LockController::setLent(bool lent) {
  if (m_lent == lent) {
    return;
  }
  m_lent = lent;
  if (m_mode == Mode::Holding) {
    qInfo().noquote() << QStringLiteral("Edit lock: %1 %2")
                             .arg(logname::file(fileName()), lent ? QStringLiteral("held while it is edited in place")
                                                   : QStringLiteral("back from Edit in Place"));
  }
  // Edited, in place or here again: active.
  activity();
}

void LockController::refreshHeld(const QString& absolute, const QString& base) {
  const auto held = m_held.constFind(absolute);
  if (held == m_held.constEnd()) {
    return;
  }
  const QString root = *held;
  QJsonObject fields{{QStringLiteral("path"), absolute},
                     {QStringLiteral("active_at"), QStringLiteral("now")},
                     {QStringLiteral("state"), QStringLiteral("active")},
                     {QStringLiteral("poll_seconds"), pollSeconds()}};
  if (!base.isEmpty()) {
    fields.insert(QStringLiteral("base"), base);
  }
  startTask(lockTask(QStringLiteral("lock_refresh"), {lockCommand("lock_refresh", fields)}, root),
            [this, absolute](const QJsonObject& answer) {
              if (!m_held.contains(absolute)) {
                return; // released meanwhile: the mode ended
              }
              const QString name = QFileInfo(absolute).fileName();
              const QString cls = errorClassOf(answer);
              if (!cls.isEmpty()) {
                // Out of reach: tried again at the next refresh; the lock
                // goes stale only after the idle time.
                qInfo().noquote() << QStringLiteral("Edit lock for Edit in Place: %1 refresh failed (%2): %3")
                                         .arg(logname::file(name), cls, logname::text(errorMessageOf(answer)));
                return;
              }
              if (str(answer, "outcome") != QLatin1String("lost")) {
                return;
              }
              heldLost(absolute, obj(answer, "lock"));
            });
}

void LockController::heldLost(const QString& absolute, const QJsonObject& lock) {
  // Taken by someone else (or removed): not held any more; Save in the mode
  // takes it again and is refused in words.
  if (!m_held.remove(absolute)) {
    return;
  }
  if (m_held.isEmpty()) {
    m_heldTimer->stop();
    m_heldPollTimer->stop();
  }
  if (m_heldShownPath == absolute) {
    closeHeldAnswerDialog();
  }
  const QString name = QFileInfo(absolute).fileName();
  const QString holder = lock.isEmpty() ? QString() : ownerName(lock);
  qInfo().noquote() << QStringLiteral("Edit lock for Edit in Place: %1 lost%2")
                           .arg(logname::file(name), holder.isEmpty() ? QString() : QStringLiteral(" to %1")
                           .arg(holder));
  m_host.status(holder.isEmpty()
                    ? tr("The edit lock of %1 was removed: the changes made in place may not be saved to it.").arg(name)
                    : tr("%1 took the edit lock of %2: the changes made in place cannot be saved to it.")
                          .arg(holder, name),
                true);
}

// ---------------------------------------------------------------------------
// Requests for a lock held for Edit in Place, or lent to it (mitcad#2397)

QString LockController::inPlaceRequestText(const QString& name, const QJsonObject& request) const {
  const QString message = str(request, "message");
  return message.isEmpty()
             ? tr("%1 asks to edit %2, which you are editing in place.").arg(requesterName(request), name)
             : tr("%1 asks to edit %2, which you are editing in place: \"%3\"")
                   .arg(requesterName(request), name, message);
}

void LockController::pollHeld() {
  if (m_held.isEmpty()) {
    return;
  }
  if (m_task != nullptr || m_blocking > 0) {
    m_heldPollTimer->start(500); // after the running work
    return;
  }
  // One poll per project (the mode holds one design; its project is the
  // window's): receipts written for the requests to this session's locks.
  QSet<QString> roots;
  for (auto it = m_held.cbegin(); it != m_held.cend(); ++it) {
    roots.insert(it.value());
  }
  for (const QString& root : std::as_const(roots)) {
    const bool live = m_live != nullptr && m_live->liveConnected(root);
    const QJsonObject fields{{QStringLiteral("mqtt"), live},
                             {QStringLiteral("poll_seconds"), live ? 120 : m_heldPollSeconds},
                             {QStringLiteral("tidy"), false}};
    startTask(lockTask(QStringLiteral("lock_poll"), {lockCommand("lock_poll", fields)}, root),
              [this, root](const QJsonObject& view) { handleHeldView(root, view); });
  }
}

void LockController::handleHeldView(const QString& root, const QJsonObject& view) {
  const bool live = m_live != nullptr && m_live->liveConnected(root);
  const auto again = [this, live] {
    if (!m_held.isEmpty()) {
      m_heldPollTimer->start(scaledMs(live ? 120 : m_heldPollSeconds));
    }
  };
  const QString cls = errorClassOf(view);
  if (!cls.isEmpty()) {
    if (!m_heldOffline) {
      qInfo().noquote() << QStringLiteral("Edit lock for Edit in Place: poll failed (%1): %2")
                               .arg(cls, logname::text(errorMessageOf(view)));
    }
    m_heldOffline = unreachable(cls);
    again();
    return;
  }
  m_heldOffline = false;
  const QJsonObject settings = obj(view, "settings");
  m_heldIdleMinutes = std::clamp(settings.value(QStringLiteral("idle_minutes")).toInt(m_heldIdleMinutes), 1, 120);
  m_heldPollSeconds = std::clamp(settings.value(QStringLiteral("poll_seconds")).toInt(m_heldPollSeconds), 5, 600);
  const QList<QString> paths = m_held.keys();
  for (const QString& absolute : paths) {
    if (!m_held.contains(absolute) || !sameFolderPath(m_held.value(absolute), root)) {
      continue;
    }
    const QString name = QFileInfo(absolute).fileName();
    const QString relative = QDir::fromNativeSeparators(QDir(root).relativeFilePath(absolute));
    const QString id =
        QString::fromLatin1(QCryptographicHash::hash(relative.toUtf8(), QCryptographicHash::Sha256).toHex());
    const QJsonObject lock = lockIn(view, id, relative);
    if (lock.isEmpty() || !lock.value(QStringLiteral("mine")).toBool()) {
      heldLost(absolute, lock);
      continue;
    }
    // Requests the poll wrote receipts for: others learn of them at once.
    QJsonArray requests;
    for (const QJsonValue& value : lock.value(QStringLiteral("requests")).toArray()) {
      const QJsonObject request = value.toObject();
      const QString requestId = str(request, "id");
      if (request.value(QStringLiteral("mine")).toBool()) {
        continue;
      }
      if (request.value(QStringLiteral("seen")).toBool() && !m_heldReceipts.contains(requestId)) {
        m_heldReceipts.insert(requestId);
        qInfo().noquote() << QStringLiteral("Edit lock receipt: %1 for %2 (edited in place)")
                                 .arg(logname::file(name), requesterName(request));
        if (m_live != nullptr) {
          m_live->publishRequest(root, {{QStringLiteral("type"), QStringLiteral("receipt")},
                                        {QStringLiteral("name"), str(localCommand(root, {{QStringLiteral("cmd"),
                                                                                           QStringLiteral("identity")}}),
                                                                     "name")},
                                        {QStringLiteral("path"), relative},
                                        {QStringLiteral("for"), str(request, "session")}});
        }
      }
      // Waiting, in the order served: readable, not stale, not declined.
      if (request.value(QStringLiteral("readable")).toBool() && !request.value(QStringLiteral("stale")).isString() &&
          str(obj(request, "answer"), "answer") != QLatin1String("declined")) {
        requests.append(request);
      }
    }
    if (requests.isEmpty()) {
      if (m_heldShownPath == absolute && !m_heldShownRequest.isEmpty()) {
        qInfo().noquote() << QStringLiteral("Edit lock request withdrawn: %1 (edited in place)")
                                 .arg(logname::file(name));
        closeHeldAnswerDialog();
      }
      continue;
    }
    const QJsonObject first = requests.first().toObject();
    const QString firstId = str(first, "id");
    if (m_heldAnswered.contains(firstId) || m_heldShownRequest == firstId) {
      continue;
    }
    showHeldAnswerDialog(absolute, first, requests);
  }
  again();
}

void LockController::showHeldAnswerDialog(const QString& absolute, const QJsonObject& request,
                                          const QJsonArray& requests) {
  closeHeldAnswerDialog();
  m_heldShownRequest = str(request, "id");
  m_heldShownPath = absolute;
  m_heldShown = request;
  const QString name = QFileInfo(absolute).fileName();
  const QString text = inPlaceRequestText(name, request);
  QStringList waiting;
  for (int i = 1; i < requests.size(); ++i) {
    waiting << requesterName(requests.at(i).toObject());
  }
  const bool modified = m_host.inPlaceModified && m_host.inPlaceModified(absolute);
  auto* box = new QMessageBox(QMessageBox::Question, tr("Edit Access Request"), text, QMessageBox::NoButton, &m_window);
  box->setAttribute(Qt::WA_DeleteOnClose);
  box->setTextFormat(Qt::PlainText);
  box->setWindowModality(Qt::NonModal);
  QString details = tr("Releasing finishes Edit in Place and hands the edit lock over.");
  if (!waiting.isEmpty()) {
    details += QLatin1Char(' ') + tr("Also waiting: %1.").arg(waiting.join(QStringLiteral(", ")));
  }
  box->setInformativeText(details);
  QPushButton* release =
      box->addButton(modified ? tr("&Save, Finish and Release") : tr("&Finish and Release"), QMessageBox::AcceptRole);
  QPushButton* without = modified ? box->addButton(tr("Release &Without Saving"), QMessageBox::ActionRole) : nullptr;
  QPushButton* keep = box->addButton(tr("&Keep 15 More Minutes"), QMessageBox::ActionRole);
  QPushButton* decline = box->addButton(tr("&Decline…"), QMessageBox::ActionRole);
  box->setDefaultButton(release);
  QStringList names{release->text().remove(QLatin1Char('&'))};
  if (without != nullptr) {
    names << without->text().remove(QLatin1Char('&'));
  }
  names << keep->text().remove(QLatin1Char('&')) << decline->text().remove(QLatin1Char('&'));
  qInfo().noquote() << QStringLiteral("Edit lock request: %1 [%2]")
                           .arg(logname::text(text), names.join(QStringLiteral(", ")));
  if (!waiting.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Edit lock request: also waiting %1").arg(waiting.join(QStringLiteral(", ")));
  }
  connect(box, &QMessageBox::buttonClicked, this,
          [this, absolute, request, release, without, keep, decline](QAbstractButton* clicked) {
            if (!m_held.contains(absolute)) {
              return; // the mode ended meanwhile
            }
            m_heldAnswerTimer->stop();
            if (clicked == release || (without != nullptr && clicked == without)) {
              const bool withoutSaving = without != nullptr && clicked == without;
              qInfo().noquote() << QStringLiteral("Edit lock request: %1")
                                       .arg(withoutSaving ? QStringLiteral("Release Without Saving")
                                                          : QStringLiteral("Finish and Release"));
              QTimer::singleShot(0, this, [this, absolute, request, withoutSaving] {
                handOverHeld(absolute, request, withoutSaving ? InPlaceEnd::Discard : InPlaceEnd::Save,
                             QStringLiteral("released"));
              });
            } else if (clicked == keep) {
              qInfo().noquote() << QStringLiteral("Edit lock request: Keep 15 More Minutes");
              m_heldShownRequest.clear();
              sendHeldAnswer(absolute, request, QStringLiteral("keep"), QString());
            } else if (clicked == decline) {
              qInfo().noquote() << QStringLiteral("Edit lock request: Decline");
              m_heldShownRequest.clear();
              QTimer::singleShot(0, this, [this, absolute, request] {
                bool ok = false;
                qInfo().noquote() << QStringLiteral("Decline dialog: %1").arg(requesterName(request));
                const QString why = dialogText(&m_window, tr("Decline"),
                                                tr("Decline %1's request (a message, optional):")
                                                    .arg(requesterName(request)),
                                                QString(), &ok);
                sendHeldAnswer(absolute, request, QStringLiteral("declined"), ok ? why.left(200).trimmed() : QString());
              });
            }
          });
  m_heldAnswerDialog = box;
  showDialog(box);
  m_heldAnswerTimer->start(scaledMs(m_heldIdleMinutes * 60.0));
}

void LockController::closeHeldAnswerDialog() {
  if (m_heldAnswerDialog != nullptr) {
    m_heldAnswerDialog->close();
  }
  m_heldAnswerDialog = nullptr;
  m_heldShownRequest.clear();
  m_heldShownPath.clear();
  m_heldShown = QJsonObject();
  m_heldAnswerTimer->stop();
}

void LockController::sendHeldAnswer(const QString& absolute, const QJsonObject& request, const QString& kind,
                                    const QString& message) {
  const QString root = m_held.value(absolute);
  if (root.isEmpty()) {
    return;
  }
  const QString id = str(request, "id");
  m_heldAnswered.insert(id);
  QJsonObject fields{{QStringLiteral("path"), absolute},
                     {QStringLiteral("request"), id},
                     {QStringLiteral("answer"), kind}};
  if (kind == QLatin1String("keep")) {
    fields.insert(QStringLiteral("minutes"), 15);
  }
  if (!message.isEmpty()) {
    fields.insert(QStringLiteral("message"), message);
  }
  startTask(lockTask(QStringLiteral("lock_answer"), {lockCommand("lock_answer", fields)}, root),
            [this, absolute, root, request, kind, message, id](const QJsonObject& reply) {
              const QString cls = errorClassOf(reply);
              if (!cls.isEmpty()) {
                qInfo().noquote() << QStringLiteral("Edit lock answer failed (%1): %2")
                                         .arg(cls, logname::text(errorMessageOf(reply)));
                m_heldAnswered.remove(id);
                return;
              }
              const QString outcome = str(reply, "outcome");
              if (outcome == QLatin1String("lost")) {
                heldLost(absolute, obj(reply, "lock"));
                return;
              }
              if (outcome != QLatin1String("answered")) {
                qInfo().noquote() << QStringLiteral("Edit lock answer: %1").arg(outcome);
                return;
              }
              QString until;
              for (const QJsonValue& value : obj(reply, "lock").value(QStringLiteral("requests")).toArray()) {
                if (str(value.toObject(), "id") == id) {
                  until = str(obj(value.toObject(), "answer"), "until");
                }
              }
              if (kind == QLatin1String("keep")) {
                m_heldKeptRequest = id;
                m_heldKeepTimer->start(scaledMs(15 * 60.0));
                qInfo().noquote() << QStringLiteral("Edit lock request of %1: kept until %2 (edited in place)")
                                         .arg(requesterName(request), until);
              } else {
                qInfo().noquote() << QStringLiteral("Edit lock request of %1 declined%2 (edited in place)")
                                         .arg(requesterName(request),
                                              message.isEmpty() ? QString() : QStringLiteral(": ") + logname::text(message));
              }
              if (m_live != nullptr) {
                QJsonObject published{
                    {QStringLiteral("type"), QStringLiteral("answer")},
                    {QStringLiteral("name"),
                     str(localCommand(root, {{QStringLiteral("cmd"), QStringLiteral("identity")}}), "name")},
                    {QStringLiteral("path"), QDir::fromNativeSeparators(QDir(root).relativeFilePath(absolute))},
                    {QStringLiteral("for"), str(request, "session")},
                    {QStringLiteral("answer"), kind}};
                if (!until.isEmpty()) {
                  published.insert(QStringLiteral("until"), until);
                }
                if (!message.isEmpty()) {
                  published.insert(QStringLiteral("message"), message);
                }
                m_live->publishRequest(root, published);
              }
            });
}

void LockController::handOverHeld(const QString& absolute, const QJsonObject& request, InPlaceEnd how,
                                  const QString& why) {
  const QString root = m_held.value(absolute);
  if (root.isEmpty()) {
    return;
  }
  closeHeldAnswerDialog();
  const QString name = QFileInfo(absolute).fileName();
  const QString to = requesterName(request);
  qInfo().noquote() << QStringLiteral("Edit lock for Edit in Place: handing %1 over to %2 (%3)")
                           .arg(logname::file(name), to, why);
  // The mode ends first (saved, its edits dropped or kept); its end does not
  // release the lock, which goes to the requester below.
  m_handingOver = absolute;
  const bool ended = m_host.endInPlace && m_host.endInPlace(absolute, how);
  m_handingOver.clear();
  if (!ended) {
    if (m_held.contains(absolute)) {
      qInfo().noquote() << QStringLiteral("Edit lock for Edit in Place: hand-over of %1 cancelled: the mode goes on")
                               .arg(logname::file(name));
      m_host.status(tr("%1 was not released: Edit in Place goes on, and the edit lock stays yours.").arg(name), true);
      m_heldPollTimer->start(scaledMs(m_heldPollSeconds));
      return;
    }
    // The mode ended all the same (its end failed after leaving it): the
    // lock is handed over as asked.
  }
  if (m_held.remove(absolute) && m_held.isEmpty()) {
    m_heldTimer->stop();
    m_heldPollTimer->stop();
  }
  // The versions sent, as before a design's own tab hands its lock over: the
  // requester's MitCad brings the design up to date when it takes the lock.
  if (sameFolderPath(m_host.project().root, root)) {
    const QJsonObject synced = m_remote.syncNow(tr("Sending the versions of %1 to %2…").arg(name, to));
    const QString cls = errorClassOf(synced);
    if (!cls.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Edit lock for Edit in Place: the versions of %1 were not sent (%2)")
                               .arg(logname::file(name), cls);
      m_host.status(tr("The versions of %1 could not be sent: %2. Sync sends them later.")
                        .arg(name, errorMessageOf(synced)),
                    true);
    }
  }
  const QJsonObject handed =
      runAside(lockTask(QStringLiteral("lock_hand_over"),
                        {lockCommand("lock_hand_over", {{QStringLiteral("path"), absolute},
                                                        {QStringLiteral("to"), str(request, "session")}})},
                        root),
               tr("Handing the edit lock of %1 over to %2…").arg(name, to));
  const QString failure = errorClassOf(handed);
  const QString outcome = str(handed, "outcome");
  if (failure.isEmpty() && outcome == QLatin1String("handed_over")) {
    qInfo().noquote() << QStringLiteral("Edit lock for Edit in Place: %1 handed over to %2")
                             .arg(logname::file(name), to);
    if (m_live != nullptr) {
      const QString relative = QDir::fromNativeSeparators(QDir(root).relativeFilePath(absolute));
      m_live->publishRequest(
          root, {{QStringLiteral("type"), QStringLiteral("answer")},
                 {QStringLiteral("name"),
                  str(localCommand(root, {{QStringLiteral("cmd"), QStringLiteral("identity")}}), "name")},
                 {QStringLiteral("path"), relative},
                 {QStringLiteral("for"), str(request, "session")},
                 {QStringLiteral("answer"), QStringLiteral("released")}});
      m_live->publishLock(root, relative, obj(handed, "lock"));
    }
    m_host.status(tr("You handed the edit lock of %1 to %2.").arg(name, to), false);
    return;
  }
  // Not handed over (the request is gone, the lock changed): the mode has
  // ended, so its lock goes.
  qInfo().noquote() << QStringLiteral("Edit lock for Edit in Place: %1 not handed over (%2)")
                           .arg(logname::file(name), failure.isEmpty() ? outcome : failure);
  if (outcome != QLatin1String("lost") && outcome != QLatin1String("free")) {
    releaseAside(absolute, root, true);
  }
}

void LockController::handOverLent(const QJsonObject& request, InPlaceEnd how, const QString& why) {
  if (m_mode != Mode::Holding || !m_lent) {
    return;
  }
  closeAnswerDialog();
  const QString to = requesterName(request);
  qInfo().noquote() << QStringLiteral("Edit lock: %1 is edited in place: ending that for %2 (%3)")
                           .arg(logname::file(fileName()), to, why);
  if (!m_host.endInPlace || !m_host.endInPlace(m_path, how) || m_lent) {
    qInfo().noquote() << QStringLiteral("Edit lock hand-over cancelled: %1 is still edited in place")
                             .arg(logname::file(fileName()));
    m_host.status(tr("%1 was not released: Edit in Place goes on, and the edit lock stays yours.").arg(fileName()),
                  true);
    schedulePoll();
    return;
  }
  // Back in this window: saved in place (or its edits dropped there), or
  // kept unsaved here, as Release Without Saving keeps them.
  handOver(request, true, why);
}

LockController::WriteLock LockController::takeAside(const QString& path, bool forMode, bool strict) {
  WriteLock result;
  const QString absolute = QDir::cleanPath(QFileInfo(path).absoluteFilePath());
  const QString name = QFileInfo(absolute).fileName();
  const QString prefix =
      forMode ? QStringLiteral("Edit lock for Edit in Place") : QStringLiteral("Edit lock for writing");
  const ProjectState project = m_host.project();
  if (project.kind != ProjectState::Kind::Cloud || !inside(absolute, project.root) || remoteRefuses()) {
    return lookAside(absolute, forMode); // no edit locks there; outside projects an owner file (mitcad#5170)
  }
  const QString root = QDir::cleanPath(project.root);
  const QJsonObject settings = localCommand(root, {{QStringLiteral("cmd"), QStringLiteral("project_settings")}});
  if (!obj(obj(settings, "shared"), "edit_locks").value(QStringLiteral("enabled")).toBool(true)) {
    qInfo().noquote() << QStringLiteral("%1: none for %2 (edit locks off)").arg(prefix, logname::file(name));
    return result;
  }
  QJsonObject answer;
  // A lock that changed while it was taken is taken again, as take() does.
  for (int attempt = 0; attempt < 3; ++attempt) {
    QList<QJsonObject> commands{lockCommand("lock_take", {{QStringLiteral("path"), absolute},
                                                          {QStringLiteral("poll_seconds"), pollSeconds()}})};
    if (forMode || strict) {
      // The view after it, as a design's own tab reads it: whether the
      // remote has newer versions (mitcad#2397).
      commands << lockCommand("lock_status", {{QStringLiteral("network"), false}, {QStringLiteral("path"), absolute}});
    }
    answer = runAside(lockTask(QStringLiteral("lock_take"), commands, root), tr("Taking the edit lock of %1…").arg(name));
    if (!errorClassOf(answer).isEmpty() || str(answer, "outcome") != QLatin1String("changed")) {
      break;
    }
  }
  const QString cls = errorClassOf(answer);
  if (cls == QLatin1String("cancelled")) {
    qInfo().noquote() << QStringLiteral("%1: %2 cancelled").arg(prefix, logname::file(name));
    result.allowed = false;
    return result;
  }
  if (!cls.isEmpty()) {
    if (strict) {
      result.allowed = false;
      result.refusal = tr("Could not verify write access to %1: %2").arg(name, errorMessageOf(answer));
      return result;
    }
    // As a design opened while the remote is out of reach: written (or
    // edited), the lock not confirmed.
    qInfo().noquote() << QStringLiteral("%1: %2 not confirmed (%3): %4")
                             .arg(prefix, logname::file(name), cls, logname::text(errorMessageOf(answer)));
    return result;
  }
  const QString outcome = str(answer, "outcome");
  const QJsonObject lock = obj(answer, "lock");
  if (outcome == QLatin1String("taken") || outcome == QLatin1String("refreshed")) {
    result.taken = true;
    result.newer = obj(answer, "view").value(QStringLiteral("newer")).toBool();
    qInfo().noquote() << QStringLiteral("%1: %2 %3").arg(prefix, logname::file(name), outcome);
    return result;
  }
  result.allowed = false;
  const QString refused = forMode ? QStringLiteral("not started") : QStringLiteral("not written");
  if (outcome == QLatin1String("held")) {
    const QString since = clockText(timeOf(lock.value(QStringLiteral("taken_at"))));
    const bool sameOwner = lock.value(QStringLiteral("same_owner")).toBool();
    if (forMode) {
      result.refusal = sameOwner ? tr("You are editing %1 in another window or on another computer (since %2): it "
                                      "cannot be edited in place here. Close it there first.")
                                       .arg(name, since)
                                 : tr("%1 is being edited by %2 (since %3): it cannot be edited in place. Ask them "
                                      "to release its edit lock first.")
                                       .arg(name, ownerName(lock), since);
    } else {
      result.refusal = sameOwner ? tr("You are editing %1 in another window or on another computer (since %2): the "
                                      "changes made in place are not saved to it. Close it there first.")
                                       .arg(name, since)
                                 : tr("%1 is being edited by %2 (since %3): the changes made in place are not saved "
                                      "to it. Ask them to release its edit lock first.")
                                       .arg(name, ownerName(lock), since);
    }
    qInfo().noquote() << QStringLiteral("%1: %2 held by %3%4: %5")
                             .arg(prefix, logname::file(name), ownerName(lock),
                                  sameOwner ? QStringLiteral(", another session") : QString(), refused);
    return result;
  }
  result.refusal = forMode ? tr("The edit lock of %1 changed while it was taken: try again.").arg(name)
                           : tr("The edit lock of %1 changed while it was taken: save again.").arg(name);
  qInfo().noquote() << QStringLiteral("%1: %2 %3: %4").arg(prefix, logname::file(name), outcome, refused);
  return result;
}

void LockController::releaseAside(const QString& absolute, const QString& root, bool forMode) {
  const QString name = QFileInfo(absolute).fileName();
  const QString prefix =
      forMode ? QStringLiteral("Edit lock for Edit in Place") : QStringLiteral("Edit lock for writing");
  if (root.isEmpty()) {
    return;
  }
  const QJsonObject answer =
      runAside(lockTask(QStringLiteral("lock_release"),
                        {lockCommand("lock_release", {{QStringLiteral("path"), absolute}})}, root),
               tr("Releasing the edit lock of %1…").arg(name));
  const QString cls = errorClassOf(answer);
  if (cls.isEmpty()) {
    qInfo().noquote() << QStringLiteral("%1: %2 released").arg(prefix, logname::file(name));
  } else {
    // Not refreshed any more, it goes stale.
    qInfo().noquote() << QStringLiteral("%1: %2 not released (%3): %4")
                             .arg(prefix, logname::file(name), cls, logname::text(errorMessageOf(answer)));
  }
}

// ---------------------------------------------------------------------------
// Taking, polling, refreshing

int LockController::pollSeconds() const { return liveConnected() ? 120 : m_projectPollSeconds; }

bool LockController::liveConnected() const {
  return m_live != nullptr && !m_root.isEmpty() && m_live->liveConnected(m_root);
}

void LockController::take(const QString& takeOver) {
  if (m_root.isEmpty() || m_relative.isEmpty()) {
    return;
  }
  QJsonObject fields{{QStringLiteral("path"), m_path},
                     {QStringLiteral("poll_seconds"), pollSeconds()},
                     {QStringLiteral("mqtt"), liveConnected()}};
  if (!takeOver.isEmpty()) {
    fields.insert(QStringLiteral("take_over"), takeOver);
  }
  qInfo().noquote() << QStringLiteral("Edit lock: taking %1%2")
                           .arg(logname::file(fileName()), takeOver.isEmpty() ? QString() : QStringLiteral(" over"));
  m_pollTimer->stop();
  startTask(lockTask(QStringLiteral("lock_take"),
                     {lockCommand("lock_take", fields),
                      lockCommand("lock_status", {{QStringLiteral("network"), false}, {QStringLiteral("path"), m_path}})}),
            [this](const QJsonObject& answer) { taken(answer); });
}

void LockController::taken(const QJsonObject& answer) {
  const QString cls = errorClassOf(answer);
  const QJsonObject view = obj(answer, "view");
  if (!cls.isEmpty()) {
    const QString message = errorMessageOf(answer);
    if (cls == QLatin1String("unsupported")) {
      // The remote refuses lock refs: no locks with it.
      qInfo().noquote() << QStringLiteral("Edit locks: %1: %2").arg(logname::file(fileName()), logname::text(message));
      const ProjectState project = m_host.project();
      m_probes.insert(project.root + QLatin1Char('|') + project.remoteUrl, {false, message});
      const bool wasReadOnly = isReadOnly();
      m_mode = Mode::None;
      if (wasReadOnly) {
        m_host.readOnlyChanged();
      }
      m_host.status(tr("This remote does not accept MitCad's lock references: %1 has no edit lock.").arg(fileName()),
                    true);
      updateIndicator();
      updateBanner();
      return;
    }
    if (cls == QLatin1String("untrusted_config")) {
      // The repository's own git configuration names programs (mitcad#920):
      // git is not run for it, so no edit lock; the project indicator says why.
      qInfo().noquote() << QStringLiteral("Edit locks: %1: %2").arg(logname::file(fileName()), logname::text(message));
      const bool wasReadOnly = isReadOnly();
      m_mode = Mode::None;
      if (wasReadOnly) {
        m_host.readOnlyChanged();
      }
      m_host.status(tr("%1 has no edit lock: %2").arg(fileName(), message), true);
      updateIndicator();
      updateBanner();
      return;
    }
    qInfo().noquote() << QStringLiteral("Edit lock not confirmed (%1): %2: %3")
                             .arg(cls, logname::file(fileName()), logname::text(message));
    if (m_mode == Mode::Taking || m_mode == Mode::Unconfirmed) {
      m_mode = Mode::Unconfirmed;
      publishOpen();
    } else {
      m_host.status(tr("The edit lock of %1 could not be taken: %2").arg(fileName(), message), true);
    }
    updateIndicator();
    updateBanner();
    schedulePoll();
    return;
  }
  if (!view.isEmpty() && errorClassOf(view).isEmpty()) {
    const QJsonObject settings = obj(view, "settings");
    m_locksOn = settings.value(QStringLiteral("enabled")).toBool(true);
  }
  const QString outcome = str(answer, "outcome");
  const QJsonObject lock = obj(answer, "lock");
  const bool granted = std::exchange(m_granted, false);
  if (outcome == QLatin1String("taken") || outcome == QLatin1String("refreshed")) {
    m_takeRetries = 0;
    QJsonObject result = answer;
    if (granted && outcome == QLatin1String("refreshed")) {
      result.insert(QStringLiteral("outcome"), QStringLiteral("granted"));
    }
    becomeHolder(result, view);
    return;
  }
  if (outcome == QLatin1String("held")) {
    m_takeRetries = 0;
    qInfo().noquote() << QStringLiteral("Edit lock held: %1 by %2%3 (since %4)")
                             .arg(logname::file(fileName()), ownerName(lock),
                                  lock.value(QStringLiteral("same_owner")).toBool() ? QStringLiteral(", another session")
                                                                                    : QString(),
                                  str(lock, "taken_at"));
    if (m_mode == Mode::Unconfirmed) {
      // Edited while the remote could not be reached: someone else holds it.
      lost(lock);
      return;
    }
    const bool first = m_mode == Mode::Taking;
    turnReadOnly(Why::HeldByOther, lock);
    if (first || !m_requested) {
      if (lock.value(QStringLiteral("same_owner")).toBool()) {
        showSameOwnerDialog(lock);
      } else {
        showHeldDialog(lock);
      }
    }
    schedulePoll();
    return;
  }
  if (outcome == QLatin1String("changed") && m_takeRetries++ < 2) {
    take();
    return;
  }
  qInfo().noquote() << QStringLiteral("Edit lock of %1 changed meanwhile: looking again")
                           .arg(logname::file(fileName()));
  if (m_mode == Mode::Taking) {
    m_mode = Mode::Unconfirmed;
  }
  schedulePoll(0);
}

void LockController::becomeHolder(const QJsonObject& answer, const QJsonObject& view) {
  const bool wasReadOnly = isReadOnly();
  const bool granted = str(answer, "outcome") == QLatin1String("granted");
  m_mode = Mode::Holding;
  m_idle = false;
  m_requested = false;
  m_requestState.clear();
  m_declined.clear();
  m_lostText.clear();
  m_releasedText.clear();
  m_offline = false;
  m_kept = false;
  m_lock = obj(answer, "lock");
  m_lastActivity = QDateTime::currentDateTimeUtc();
  const QJsonObject from = obj(answer, "taken_from");
  const QJsonObject previous = obj(answer, "previous");
  const QString reason = str(from, "reason");
  if (granted) {
    const QJsonObject handed = obj(m_lock, "handed_over_from");
    qInfo().noquote() << QStringLiteral("Edit lock granted: %1 by %2")
                             .arg(logname::file(fileName()),
                                  str(handed, "name").isEmpty() ? LockController::tr("its holder") : str(handed, "name"));
    m_host.status(tr("%1 handed you the edit lock of %2.")
                      .arg(str(handed, "name").isEmpty() ? tr("The holder") : str(handed, "name"), fileName()),
                  false);
  } else if (!str(from, "name").isEmpty()) {
    qInfo().noquote() << QStringLiteral("Edit lock taken: %1 from %2 (%3)")
                             .arg(logname::file(fileName()), str(from, "name"), reason);
    const QString name = str(from, "name");
    if (reason == QLatin1String("no_receipt") || reason == QLatin1String("unanswered")) {
      m_host.status(tr("%1's MitCad did not answer; the edit lock of %2 is yours.").arg(name, fileName()), false);
    } else if (reason == QLatin1String("take_over")) {
      m_host.status(tr("You took over the edit lock of %1.").arg(fileName()), false);
    } else {
      m_host.status(tr("%1's edit lock had expired (last active %2); it is yours now.")
                        .arg(name, clockText(timeOf(previous.value(QStringLiteral("active_at"))))),
                    false);
    }
  } else {
    qInfo().noquote() << QStringLiteral("Edit lock taken: %1").arg(logname::file(fileName()));
  }
  if (wasReadOnly) {
    m_host.readOnlyChanged();
  }
  if (m_dialog != nullptr) {
    m_dialog->close();
  }
  startHoldingTimers();
  publishLock(m_lock);
  publishOpen();
  updateIndicator();
  updateBanner();
  bringUpToDate(view);
  schedulePoll();
}

void LockController::bringUpToDate(const QJsonObject& view) {
  // The working copy follows the remote when the lock is taken: a newer
  // version of the file there is taken first (a sync; a conflict opens
  // Resolve Sync), as is the version a read-only window showed. Newer
  // versions of other files only are not (mitcad#89: the project is
  // brought up to date when the remote has a newer version of this file);
  // they wait for Sync.
  const bool checked = std::exchange(m_checkedWhileTaking, false);
  if (m_following || m_newerWhileTaking) {
    qInfo().noquote() << QStringLiteral("Edit lock: bringing %1 up to date (sync)").arg(logname::file(fileName()));
    m_following = false;
    m_newerWhileTaking = false;
    QTimer::singleShot(0, &m_remote, [remote = &m_remote] { remote->sync(); });
    return;
  }
  // Behind, but no check told whether this file changed since the lock was
  // being taken: a check tells (newerVersion).
  if (view.value(QStringLiteral("newer")).toBool() || (!checked && m_remote.indicatorState().behind > 0)) {
    qInfo().noquote() << QStringLiteral("Edit lock: the remote has newer versions: checking %1")
                             .arg(logname::file(fileName()));
    m_syncAfterCheck = true;
    m_remote.checkQuietly();
  }
}

void LockController::schedulePoll(int seconds) {
  if (m_root.isEmpty() || !m_locksOn || m_mode == Mode::None || m_mode == Mode::Taking) {
    return;
  }
  m_pollTimer->start(scaledMs(seconds < 0 ? pollSeconds() : seconds));
}

void LockController::poll() {
  if (m_root.isEmpty() || m_mode == Mode::None || m_mode == Mode::Taking) {
    return;
  }
  if (m_mode == Mode::Unconfirmed) {
    take();
    return;
  }
  if (m_task != nullptr || m_blocking > 0) {
    m_pollTimer->start(500); // after the running work
    return;
  }
  // The poll interval goes into this session's waiting requests, which the
  // poll refreshes when due (mitcad#89).
  const QJsonObject fields{{QStringLiteral("mqtt"), liveConnected()}, {QStringLiteral("poll_seconds"), pollSeconds()}};
  startTask(lockTask(QStringLiteral("lock_poll"), {lockCommand("lock_poll", fields)}),
            [this](const QJsonObject& view) { handleView(view); });
}

void LockController::handleView(const QJsonObject& view) {
  const QString cls = errorClassOf(view);
  if (!cls.isEmpty()) {
    if (!m_offline) {
      qInfo().noquote() << QStringLiteral("Edit lock poll failed (%1): %2")
                               .arg(cls, logname::text(errorMessageOf(view)));
    }
    m_offline = unreachable(cls);
    updateIndicator();
    schedulePoll();
    return;
  }
  if (m_offline) {
    qInfo().noquote() << QStringLiteral("Edit locks: the remote answers again");
    m_offline = false;
  }
  m_view = view;
  const QJsonObject settings = obj(view, "settings");
  m_locksOn = settings.value(QStringLiteral("enabled")).toBool(true);
  m_idleMinutes = std::clamp(settings.value(QStringLiteral("idle_minutes")).toInt(m_idleMinutes), 1, 120);
  m_projectPollSeconds = std::clamp(settings.value(QStringLiteral("poll_seconds")).toInt(m_projectPollSeconds), 5, 600);
  if (!m_locksOn) {
    locksTurnedOff();
    return;
  }
  m_dropped = view.value(QStringLiteral("dropped")).toInt();
  // Requests kept alive, and others' that went stale (their MitCad no
  // longer refreshes them) removed by this poll (mitcad#89).
  for (const QJsonValue& value : view.value(QStringLiteral("refreshed_requests")).toArray()) {
    qInfo().noquote() << QStringLiteral("Edit lock request refreshed: %1").arg(value.toString());
  }
  for (const QJsonValue& value : view.value(QStringLiteral("removed_requests")).toArray()) {
    const QJsonObject removed = value.toObject();
    qInfo().noquote() << QStringLiteral("Edit lock: a stale request removed: %1 by %2")
                             .arg(logname::file(str(removed, "path")), str(obj(removed, "requester"), "name"));
  }
  const QJsonObject lock = lockIn(view, m_fileId, m_relative);
  // Receipts the poll wrote (lock_poll): others learn of them at once.
  if (m_mode == Mode::Holding && lock.value(QStringLiteral("mine")).toBool()) {
    for (const QJsonValue& value : lock.value(QStringLiteral("requests")).toArray()) {
      const QJsonObject request = value.toObject();
      const QString id = str(request, "id");
      if (request.value(QStringLiteral("seen")).toBool() && !request.value(QStringLiteral("mine")).toBool() &&
          !m_receipts.contains(id)) {
        m_receipts.insert(id);
        qInfo().noquote() << QStringLiteral("Edit lock receipt: %1 for %2")
                                 .arg(logname::file(fileName()), requesterName(request));
        if (m_live != nullptr) {
          m_live->publishRequest(m_root, {{QStringLiteral("type"), QStringLiteral("receipt")},
                                          {QStringLiteral("name"), myName()},
                                          {QStringLiteral("path"), m_relative},
                                          {QStringLiteral("for"), str(request, "session")}});
        }
      }
    }
  }
  if (m_mode == Mode::Holding) {
    handleHolding(lock);
  } else if (m_mode == Mode::ReadOnly) {
    handleReadOnly(lock, view);
  }
  if (m_mode == Mode::ReadOnly && !m_kept && view.value(QStringLiteral("newer")).toBool()) {
    // The editor sent a version: the window follows it once fetched.
    const QString head = str(view, "head");
    if (head != m_checkedHead) {
      m_checkedHead = head;
      qInfo().noquote() << QStringLiteral("Edit lock: a newer version on the remote: checking %1")
                               .arg(logname::file(fileName()));
      m_remote.checkQuietly();
    }
  }
  updateIndicator();
  updateBanner();
  schedulePoll();
}

void LockController::handleHolding(const QJsonObject& lock) {
  if (lock.isEmpty() || !lock.value(QStringLiteral("mine")).toBool()) {
    lost(lock);
    return;
  }
  m_lock = lock;
  // The requests waiting, in the order served: others', readable, not
  // stale (a requester whose MitCad no longer refreshes its request), and
  // not declined already (an answer of this or an earlier run stands).
  QJsonArray requests;
  for (const QJsonValue& value : lock.value(QStringLiteral("requests")).toArray()) {
    const QJsonObject request = value.toObject();
    if (!request.value(QStringLiteral("mine")).toBool() && request.value(QStringLiteral("readable")).toBool() &&
        !request.value(QStringLiteral("stale")).isString() &&
        str(obj(request, "answer"), "answer") != QLatin1String("declined")) {
      requests.append(request);
    }
  }
  if (requests.isEmpty()) {
    if (!m_shownRequest.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Edit lock request withdrawn: %1").arg(logname::file(fileName()));
    }
    closeAnswerDialog();
    return;
  }
  const QJsonObject first = requests.first().toObject();
  const QString id = str(first, "id");
  if (m_idle) {
    // Marked idle: a request gets the lock at once, the changes stay.
    qInfo().noquote() << QStringLiteral("Edit lock: %1 asks while %2 is idle: handing it over")
                             .arg(requesterName(first), logname::file(fileName()));
    QTimer::singleShot(0, this, [this, first, generation = m_generation] {
      if (generation == m_generation && m_mode == Mode::Holding) {
        handOver(first, true, QStringLiteral("idle"));
      }
    });
    return;
  }
  if (m_answered.contains(id) || m_shownRequest == id) {
    return;
  }
  showAnswerDialog(first, requests);
}

void LockController::handleReadOnly(const QJsonObject& lock, const QJsonObject& view) {
  if (!lock.isEmpty() && lock.value(QStringLiteral("mine")).toBool()) {
    // Handed over to this session: taken as its own (lock_take writes this
    // session's values and withdraws its request).
    m_granted = true;
    take();
    return;
  }
  m_lock = lock;
  QJsonObject mine = obj(lock, "my_request");
  if (mine.isEmpty()) {
    for (const QJsonValue& value : view.value(QStringLiteral("my_requests")).toArray()) {
      if (str(value.toObject(), "file_id") == m_fileId) {
        mine = value.toObject();
      }
    }
  }
  if (m_requested) {
    const QString state = lock.isEmpty() ? QStringLiteral("free") : str(mine, "state");
    if (state == QLatin1String("free") || (lock.isEmpty() && mine.isEmpty())) {
      qInfo().noquote() << QStringLiteral("Edit lock of %1 is free: taking it").arg(logname::file(fileName()));
      take();
      return;
    }
    if (!mine.value(QStringLiteral("stale")).isNull() && mine.contains(QStringLiteral("stale"))) {
      qInfo().noquote() << QStringLiteral("Edit lock request: %1 did not answer (%2): taking the lock")
                               .arg(ownerName(lock), str(mine, "stale"));
      take();
      return;
    }
    if (mine.isEmpty()) {
      // The request is gone (removed with the lock's requests).
      m_requested = false;
      m_requestState.clear();
      return;
    }
    if (state != m_requestState) {
      m_requestState = state;
      const QJsonObject given = obj(mine, "answer");
      if (state == QLatin1String("seen")) {
        qInfo().noquote() << QStringLiteral("Edit lock request seen by %1").arg(ownerName(lock));
      } else if (state == QLatin1String("declined")) {
        m_requested = false;
        m_declined = str(given, "message");
        qInfo().noquote() << QStringLiteral("Edit lock request declined by %1%2")
                                 .arg(ownerName(lock), m_declined.isEmpty() ? QString() : QStringLiteral(": ") + m_declined);
        m_host.status(tr("%1 declined your request for %2.").arg(ownerName(lock), fileName()), false);
      } else if (state == QLatin1String("kept")) {
        qInfo().noquote() << QStringLiteral("Edit lock request: %1 keeps the edit lock until %2")
                                 .arg(ownerName(lock), str(given, "until"));
      }
    }
    return;
  }
  if (lock.isEmpty() && m_why == Why::HeldByOther) {
    qInfo().noquote() << QStringLiteral("Edit lock of %1 released by its holder").arg(logname::file(fileName()));
    m_why = Why::Free;
  } else if (!lock.isEmpty() && m_why == Why::Free) {
    m_why = Why::HeldByOther;
  }
}

void LockController::refresh(bool stateChanged, const QString& base) {
  if (m_mode != Mode::Holding || m_root.isEmpty()) {
    return;
  }
  QJsonObject fields{{QStringLiteral("path"), m_path},
                     {QStringLiteral("active_at"), isoNow(m_lastActivity)},
                     {QStringLiteral("state"), m_idle ? QStringLiteral("idle") : QStringLiteral("active")},
                     {QStringLiteral("idle_minutes"), m_idleMinutes},
                     {QStringLiteral("poll_seconds"), pollSeconds()},
                     {QStringLiteral("mqtt"), liveConnected()}};
  if (!base.isEmpty()) {
    fields.insert(QStringLiteral("base"), base);
  }
  startTask(lockTask(QStringLiteral("lock_refresh"), {lockCommand("lock_refresh", fields)}),
            [this, stateChanged](const QJsonObject& answer) {
              const QString cls = errorClassOf(answer);
              if (!cls.isEmpty()) {
                if (!m_offline) {
                  qInfo().noquote() << QStringLiteral("Edit lock refresh failed (%1): %2")
                                           .arg(cls, logname::text(errorMessageOf(answer)));
                }
                m_offline = unreachable(cls);
                updateIndicator();
                return;
              }
              if (m_mode != Mode::Holding) {
                return;
              }
              if (str(answer, "outcome") == QLatin1String("lost")) {
                lost(obj(answer, "lock"));
                return;
              }
              m_offline = false;
              m_lock = obj(answer, "lock");
              if (stateChanged) {
                qInfo().noquote() << QStringLiteral("Edit lock refreshed: %1 (%2)")
                                         .arg(logname::file(fileName()),
                                              m_idle ? QStringLiteral("idle") : QStringLiteral("active"));
                publishLock(m_lock);
              }
              updateIndicator();
            });
}

void LockController::startHoldingTimers() {
  m_refreshTimer->start(scaledMs(m_idleMinutes * 60.0 / 2.0));
  m_idleTimer->start(scaledMs(m_idleMinutes * 60.0));
}

void LockController::stopTimers() {
  m_refreshTimer->stop();
  m_idleTimer->stop();
}

void LockController::activity() {
  m_lastActivity = QDateTime::currentDateTimeUtc();
  m_fileLock->activity(m_lastActivity);
  if (m_mode != Mode::Holding) {
    return;
  }
  m_idleTimer->start(scaledMs(m_idleMinutes * 60.0));
  if (m_idle) {
    m_idle = false;
    qInfo().noquote() << QStringLiteral("Edit lock: %1 active again").arg(logname::file(fileName()));
    refresh(true);
    updateIndicator();
  }
}

void LockController::idleTimeout() {
  if (m_mode != Mode::Holding || m_idle) {
    return;
  }
  if (m_lent) {
    // Edited in place in another window (mitcad#2389): held for that mode,
    // as active as the editing there.
    activity();
    return;
  }
  if (m_blocking > 0 || m_host.busy() || QApplication::activeModalWidget() != nullptr ||
      QApplication::activePopupWidget() != nullptr) {
    m_idleTimer->start(1000); // after the job or the dialog
    return;
  }
  const bool modified = m_host.modified();
  qInfo().noquote() << QStringLiteral("Edit lock idle: %1 after %2 min without activity (%3)")
                           .arg(logname::file(fileName()))
                           .arg(m_idleMinutes)
                           .arg(modified ? QStringLiteral("unsaved changes") : QStringLiteral("no unsaved changes"));
  if (modified && !(m_host.autosaveOn() && m_host.canSaveNow())) {
    // The lock stays, marked idle; a request gets it at once.
    m_idle = true;
    qInfo().noquote() << QStringLiteral("Edit lock idle: %1 kept, marked idle (autosave %2)")
                             .arg(logname::file(fileName()),
                                  m_host.autosaveOn() ? QStringLiteral("waits") : QStringLiteral("off"));
    refresh(true);
    updateIndicator();
    schedulePoll(0);
    return;
  }
  if (modified) {
    qInfo().noquote() << QStringLiteral("Edit lock idle: saving %1").arg(logname::file(fileName()));
    if (!m_host.saveVersion(tr("Saved automatically before releasing the edit lock")) || m_mode != Mode::Holding) {
      m_idle = true;
      refresh(true);
      updateIndicator();
      return;
    }
  }
  const QJsonObject synced = m_remote.syncNow(tr("Sending the versions of %1…").arg(fileName()));
  const QString cls = errorClassOf(synced);
  if (cls == QLatin1String("conflict") || (!cls.isEmpty() && unreachable(cls))) {
    // A sync that needs a choice keeps the lock, marked idle, until it is
    // made; offline, the lock stays too.
    m_idle = true;
    qInfo().noquote() << QStringLiteral("Edit lock idle: %1 kept, marked idle (sync: %2)")
                             .arg(logname::file(fileName()), cls);
    refresh(true);
    updateIndicator();
    return;
  }
  if (m_mode != Mode::Holding) {
    return;
  }
  if (!releaseAll(tr("Releasing the edit lock of %1…").arg(fileName()))) {
    return;
  }
  m_releasedText = m_idleMinutes == 1
                       ? tr("Your edit lock was released after 1 minute without activity.")
                       : tr("Your edit lock was released after %1 minutes without activity.").arg(m_idleMinutes);
  publishLock(QJsonObject());
  turnReadOnly(Why::Released, QJsonObject());
  schedulePoll();
}

void LockController::lost(const QJsonObject& lock) {
  const QString name = ownerName(lock);
  const QJsonObject from = obj(lock, "taken_from");
  const QString reason = str(from, "reason");
  const QString at = clockText(timeOf(lock.value(QStringLiteral("taken_at"))));
  QString text;
  if (lock.isEmpty()) {
    text = tr("Your edit lock of %1 was removed.").arg(fileName());
  } else if (reason == QLatin1String("take_over") && lock.value(QStringLiteral("same_owner")).toBool()) {
    text = tr("You took over the edit lock of %1 in another window at %2.").arg(fileName(), at);
  } else if (reason == QLatin1String("take_over")) {
    text = tr("%1 took over the edit lock at %2.").arg(name, at);
  } else if (!reason.isEmpty()) {
    text = tr("%1 took the edit lock at %2 (your MitCad did not answer).").arg(name, at);
  } else {
    text = tr("%1 has the edit lock since %2.").arg(name, at);
  }
  qInfo().noquote() << QStringLiteral("Edit lock lost: %1 to %2 (%3)")
                           .arg(logname::file(fileName()), lock.isEmpty() ? QStringLiteral("nobody") : name,
                                reason.isEmpty() ? QStringLiteral("removed") : reason);
  closeAnswerDialog();
  m_lostText = text;
  turnReadOnly(Why::Lost, lock);
  if (m_kept) {
    qInfo().noquote() << QStringLiteral("Edit lock lost: the unsaved changes of %1 stay")
                             .arg(logname::file(fileName()));
  }
  m_host.status(text, true);
  schedulePoll();
}

void LockController::turnReadOnly(Why why, const QJsonObject& lock) {
  const bool was = isReadOnly();
  if (!was) {
    m_kept = m_host.modified();
  }
  m_mode = Mode::ReadOnly;
  m_why = why;
  m_lock = lock;
  m_idle = false;
  m_requested = false;
  m_requestState.clear();
  stopTimers();
  m_answerTimer->stop();
  m_keepTimer->stop();
  if (!was) {
    m_host.readOnlyChanged();
  }
  publishOpen();
  updateIndicator();
  updateBanner();
}

void LockController::locksTurnedOff() {
  qInfo().noquote() << QStringLiteral("Edit locks off: %1").arg(logname::file(fileName()));
  const bool had = m_mode == Mode::Holding || m_mode == Mode::Unconfirmed || m_requested;
  if (had && !m_root.isEmpty()) {
    // This session's locks and requests go.
    const QJsonObject answer =
        runNow(lockTask(QStringLiteral("lock_release"), {lockCommand("lock_release", {{QStringLiteral("all"), true}})}),
               tr("Releasing the edit lock of %1…").arg(fileName()));
    if (errorClassOf(answer).isEmpty()) {
      qInfo().noquote() << QStringLiteral("Edit locks off: released %1")
                               .arg(answer.value(QStringLiteral("released")).toVariant().toStringList().join(
                                   QStringLiteral(", ")));
    } else {
      qInfo().noquote() << QStringLiteral("Edit lock release failed (%1): %2")
                               .arg(errorClassOf(answer), logname::text(errorMessageOf(answer)));
    }
    publishLock(QJsonObject());
  }
  const bool wasReadOnly = isReadOnly();
  stopTimers();
  m_pollTimer->stop();
  closeAnswerDialog();
  if (m_dialog != nullptr) {
    m_dialog->close();
  }
  m_mode = Mode::None;
  m_lock = QJsonObject();
  m_requested = false;
  m_kept = false;
  if (wasReadOnly) {
    m_host.readOnlyChanged();
  }
  publishOpen(); // editable now
  updateIndicator();
  updateBanner();
}

// ---------------------------------------------------------------------------
// Requests and answers

QString LockController::heldText(const QJsonObject& lock) const {
  const QString name = ownerName(lock);
  if (str(lock, "state") == QLatin1String("idle")) {
    return tr("%1 is being edited by %2, who is away (idle since %3): a request gets the edit lock at once.")
        .arg(fileName(), name, clockText(timeOf(lock.value(QStringLiteral("idle_since")))));
  }
  return tr("%1 is being edited by %2 (since %3, last active %4).")
      .arg(fileName(), name, clockText(timeOf(lock.value(QStringLiteral("taken_at")))),
           agoText(timeOf(lock.value(QStringLiteral("active_at")))));
}

QString LockController::myName() {
  if (m_myName.isEmpty() && !m_root.isEmpty()) {
    m_myName = str(localCommand(m_root, {{QStringLiteral("cmd"), QStringLiteral("identity")}}), "name");
    if (m_myName.isEmpty()) {
      m_myName = VersionSettings::load().name;
    }
  }
  return m_myName.isEmpty() ? LockController::tr("someone") : m_myName;
}

QString LockController::alsoOpenText() const {
  const QString entries = alsoOpenEntries();
  return entries.isEmpty() ? QString() : tr("Also open: %1.").arg(entries);
}

QString LockController::alsoOpenEntries() const {
  QStringList entries;
  for (auto it = m_alsoOpen.cbegin(); it != m_alsoOpen.cend(); ++it) {
    const QJsonObject entry = it.value();
    const QString mode = str(entry, "mode") == QLatin1String("editing") ? tr("editing") : tr("read-only");
    const QDateTime since = timeOf(entry.value(QStringLiteral("since")));
    entries << (since.isValid() ? tr("%1 (%2, since %3)").arg(str(entry, "name"), mode, clockText(since))
                                : tr("%1 (%2)").arg(str(entry, "name"), mode));
  }
  entries.sort();
  return entries.join(QStringLiteral(", "));
}

void LockController::showHeldDialog(const QJsonObject& lock) {
  if (m_dialog != nullptr) {
    m_dialog->close();
  }
  const QString text = heldText(lock);
  auto* box = new QMessageBox(QMessageBox::Information, tr("Edit Lock"), text, QMessageBox::NoButton, &m_window);
  box->setAttribute(Qt::WA_DeleteOnClose);
  box->setTextFormat(Qt::PlainText);
  const QString also = alsoOpenText();
  if (!also.isEmpty()) {
    box->setInformativeText(also);
  }
  QPushButton* readOnly = box->addButton(tr("&Continue Read-Only"), QMessageBox::RejectRole);
  QPushButton* ask = box->addButton(tr("&Request Edit Access…"), QMessageBox::AcceptRole);
  box->setDefaultButton(readOnly);
  qInfo().noquote() << QStringLiteral("Edit lock dialog: %1 [Continue Read-Only, Request Edit Access...]")
                           .arg(logname::text(text));
  connect(box, &QMessageBox::finished, this, [this, box, ask, generation = m_generation] {
    if (generation != m_generation) {
      return;
    }
    if (box->clickedButton() == ask) {
      qInfo().noquote() << QStringLiteral("Edit lock dialog: Request Edit Access");
      QTimer::singleShot(0, this, &LockController::askForAccess);
    } else {
      qInfo().noquote() << QStringLiteral("Edit lock dialog: Continue Read-Only");
    }
  });
  m_dialog = box;
  prepareModal(box);
  showDialog(box);
}

void LockController::showSameOwnerDialog(const QJsonObject& lock) {
  if (m_dialog != nullptr) {
    m_dialog->close();
  }
  const QString text = tr("You have this design open elsewhere (since %1, last active %2).")
                           .arg(clockText(timeOf(lock.value(QStringLiteral("taken_at")))),
                                agoText(timeOf(lock.value(QStringLiteral("active_at")))));
  auto* box = new QMessageBox(QMessageBox::Question, tr("Edit Lock"), text, QMessageBox::NoButton, &m_window);
  box->setAttribute(Qt::WA_DeleteOnClose);
  box->setTextFormat(Qt::PlainText);
  box->setInformativeText(tr("Take Over makes %1 editable here at once; the other window turns read-only and keeps "
                             "its unsaved changes.")
                              .arg(fileName()));
  QPushButton* takeOver = box->addButton(tr("&Take Over"), QMessageBox::AcceptRole);
  QPushButton* readOnly = box->addButton(tr("&Open Read-Only"), QMessageBox::RejectRole);
  box->setDefaultButton(readOnly);
  qInfo().noquote() << QStringLiteral("Edit lock dialog: %1 [Take Over, Open Read-Only]").arg(logname::text(text));
  const QString commit = str(lock, "commit");
  connect(box, &QMessageBox::finished, this, [this, box, takeOver, commit, generation = m_generation] {
    if (generation != m_generation) {
      return;
    }
    if (box->clickedButton() == takeOver) {
      qInfo().noquote() << QStringLiteral("Edit lock dialog: Take Over");
      take(commit);
    } else {
      qInfo().noquote() << QStringLiteral("Edit lock dialog: Open Read-Only");
    }
  });
  m_dialog = box;
  prepareModal(box);
  showDialog(box);
}

void LockController::askForAccess() {
  if (m_mode != Mode::ReadOnly || m_root.isEmpty()) {
    return;
  }
  const QString holder = m_lock.isEmpty() ? tr("its holder") : ownerName(m_lock);
  QDialog dialog(&m_window);
  dialog.setWindowTitle(tr("Request Edit Access"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* label = new QLabel(tr("Ask %1 for the edit lock of %2. A message (optional):").arg(holder, fileName()));
  label->setTextFormat(Qt::PlainText);
  label->setWordWrap(true);
  layout->addWidget(label);
  auto* message = new QLineEdit;
  message->setMaxLength(200);
  message->setPlaceholderText(tr("What you would like to change"));
  layout->addWidget(message);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* send = buttons->button(QDialogButtonBox::Ok);
  send->setText(tr("&Send Request"));
  send->setDefault(true);
  buttons->button(QDialogButtonBox::Cancel)->setAutoDefault(false);
  layout->addWidget(buttons);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  connect(message, &QLineEdit::returnPressed, &dialog, &QDialog::accept);
  qInfo().noquote() << QStringLiteral("Request Edit Access dialog: %1, %2").arg(logname::file(fileName()), holder);
  prepareModal(&dialog);
  const quint64 generation = m_generation;
  const int result = execDialog(&dialog);
  if (result != QDialog::Accepted) {
    qInfo().noquote() << QStringLiteral("Request Edit Access cancelled");
    return;
  }
  if (generation != m_generation || m_mode != Mode::ReadOnly) {
    qInfo().noquote() << QStringLiteral("Request Edit Access: the design changed meanwhile");
    return;
  }
  sendRequest(message->text().trimmed());
}

void LockController::sendRequest(const QString& message) {
  QJsonObject fields{{QStringLiteral("path"), m_path},
                     {QStringLiteral("mqtt"), liveConnected()},
                     {QStringLiteral("poll_seconds"), pollSeconds()}};
  if (!message.isEmpty()) {
    fields.insert(QStringLiteral("message"), message);
  }
  m_declined.clear();
  startTask(lockTask(QStringLiteral("lock_request"), {lockCommand("lock_request", fields)}),
            [this, message](const QJsonObject& answer) {
              const QString cls = errorClassOf(answer);
              if (!cls.isEmpty()) {
                qInfo().noquote() << QStringLiteral("Edit lock request failed (%1): %2")
                                         .arg(cls, logname::text(errorMessageOf(answer)));
                m_host.status(tr("The request for %1 could not be sent: %2").arg(fileName(), errorMessageOf(answer)),
                              true);
                return;
              }
              const QString outcome = str(answer, "outcome");
              if (outcome == QLatin1String("free")) {
                take();
                return;
              }
              if (outcome == QLatin1String("mine")) {
                take();
                return;
              }
              if (outcome != QLatin1String("requested")) {
                schedulePoll(0);
                return;
              }
              m_requested = true;
              m_requestState = QStringLiteral("waiting");
              const QJsonObject lock = obj(answer, "lock");
              if (!lock.isEmpty()) {
                m_lock = lock;
              }
              qInfo().noquote() << QStringLiteral("Edit lock request sent: %1 to %2%3")
                                       .arg(logname::file(fileName()), ownerName(m_lock),
                                            message.isEmpty() ? QString() : QStringLiteral(": \"%1\"").arg(logname::text(message)));
              if (m_live != nullptr) {
                QJsonObject published{{QStringLiteral("type"), QStringLiteral("request")},
                                      {QStringLiteral("name"), myName()},
                                      {QStringLiteral("path"), m_relative}};
                if (!message.isEmpty()) {
                  published.insert(QStringLiteral("message"), message);
                }
                m_live->publishRequest(m_root, published);
              }
              updateBanner();
              updateIndicator();
              schedulePoll();
            });
}

void LockController::showAnswerDialog(const QJsonObject& request, const QJsonArray& requests) {
  closeAnswerDialog();
  m_shownRequest = str(request, "id");
  const QString name = requesterName(request);
  const QString message = str(request, "message");
  // Lent to another window that edits it in place (mitcad#2397): releasing
  // ends that mode first.
  const bool lent = m_lent;
  const QString text = lent              ? inPlaceRequestText(fileName(), request)
                       : message.isEmpty() ? tr("%1 asks to edit %2.").arg(name, fileName())
                                           : tr("%1 asks to edit %2: \"%3\"").arg(name, fileName(), message);
  QStringList waiting;
  for (int i = 1; i < requests.size(); ++i) {
    waiting << requesterName(requests.at(i).toObject());
  }
  QStringList details;
  if (lent) {
    details << tr("Releasing finishes Edit in Place and hands the edit lock over.");
  }
  if (!waiting.isEmpty()) {
    details << tr("Also waiting: %1.").arg(waiting.join(QStringLiteral(", ")));
  }
  const QString also = alsoOpenText();
  if (!also.isEmpty()) {
    details << also;
  }
  const bool modified = lent ? m_host.inPlaceModified && m_host.inPlaceModified(m_path) : m_host.modified();
  auto* box = new QMessageBox(QMessageBox::Question, tr("Edit Access Request"), text, QMessageBox::NoButton, &m_window);
  box->setAttribute(Qt::WA_DeleteOnClose);
  box->setTextFormat(Qt::PlainText);
  box->setWindowModality(Qt::NonModal);
  if (!details.isEmpty()) {
    box->setInformativeText(details.join(QLatin1Char(' ')));
  }
  const QString releaseText = lent ? (modified ? tr("&Save, Finish and Release") : tr("&Finish and Release"))
                                   : (modified ? tr("&Release (Save First)") : tr("&Release"));
  QPushButton* release = box->addButton(releaseText, QMessageBox::AcceptRole);
  QPushButton* without = modified ? box->addButton(tr("Release &Without Saving"), QMessageBox::ActionRole) : nullptr;
  QPushButton* keep = box->addButton(tr("&Keep 15 More Minutes"), QMessageBox::ActionRole);
  QPushButton* decline = box->addButton(tr("&Decline…"), QMessageBox::ActionRole);
  box->setDefaultButton(release);
  QStringList names{release->text().remove(QLatin1Char('&'))};
  if (without != nullptr) {
    names << without->text().remove(QLatin1Char('&'));
  }
  names << keep->text().remove(QLatin1Char('&')) << decline->text().remove(QLatin1Char('&'));
  qInfo().noquote() << QStringLiteral("Edit lock request: %1 [%2]")
                           .arg(logname::text(text), names.join(QStringLiteral(", ")));
  if (!waiting.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Edit lock request: also waiting %1").arg(waiting.join(QStringLiteral(", ")));
  }
  connect(box, &QMessageBox::buttonClicked, this,
          [this, request, release, without, keep, decline, generation = m_generation](QAbstractButton* clicked) {
            if (generation != m_generation || m_mode != Mode::Holding) {
              return;
            }
            m_answerTimer->stop();
            if (m_lent && (clicked == release || (without != nullptr && clicked == without))) {
              const bool withoutSaving = without != nullptr && clicked == without;
              qInfo().noquote() << QStringLiteral("Edit lock request: %1")
                                       .arg(withoutSaving ? QStringLiteral("Release Without Saving")
                                                          : QStringLiteral("Finish and Release"));
              QTimer::singleShot(0, this, [this, request, withoutSaving] {
                handOverLent(request, withoutSaving ? InPlaceEnd::Discard : InPlaceEnd::Save,
                             QStringLiteral("released"));
              });
            } else if (clicked == release || (without != nullptr && clicked == without)) {
              const bool withoutSaving = without != nullptr && clicked == without;
              qInfo().noquote() << QStringLiteral("Edit lock request: Release%1")
                                       .arg(withoutSaving ? QStringLiteral(" Without Saving") : QString());
              QTimer::singleShot(0, this, [this, request, withoutSaving] {
                handOver(request, withoutSaving, QStringLiteral("released"));
              });
            } else if (clicked == keep) {
              qInfo().noquote() << QStringLiteral("Edit lock request: Keep 15 More Minutes");
              m_shownRequest.clear();
              sendAnswer(request, QStringLiteral("keep"), QString());
            } else if (clicked == decline) {
              qInfo().noquote() << QStringLiteral("Edit lock request: Decline");
              m_shownRequest.clear();
              QTimer::singleShot(0, this, [this, request] {
                bool ok = false;
                qInfo().noquote() << QStringLiteral("Decline dialog: %1").arg(requesterName(request));
                const QString why = dialogText(&m_window, tr("Decline"),
                                                tr("Decline %1's request (a message, optional):")
                                                    .arg(requesterName(request)),
                                                QString(), &ok);
                sendAnswer(request, QStringLiteral("declined"), ok ? why.left(200).trimmed() : QString());
              });
            }
          });
  m_answerDialog = box;
  showDialog(box);
  m_answerTimer->start(scaledMs(m_idleMinutes * 60.0));
}

void LockController::closeAnswerDialog() {
  if (m_answerDialog != nullptr) {
    m_answerDialog->close();
  }
  m_answerDialog = nullptr;
  m_shownRequest.clear();
  m_answerTimer->stop();
}

void LockController::sendAnswer(const QJsonObject& request, const QString& kind, const QString& message) {
  const QString id = str(request, "id");
  m_answered.insert(id);
  QJsonObject fields{{QStringLiteral("path"), m_path},
                     {QStringLiteral("request"), id},
                     {QStringLiteral("answer"), kind}};
  if (kind == QLatin1String("keep")) {
    fields.insert(QStringLiteral("minutes"), 15);
  }
  if (!message.isEmpty()) {
    fields.insert(QStringLiteral("message"), message);
  }
  startTask(lockTask(QStringLiteral("lock_answer"), {lockCommand("lock_answer", fields)}),
            [this, request, kind, message, id](const QJsonObject& reply) {
              const QString cls = errorClassOf(reply);
              if (!cls.isEmpty()) {
                qInfo().noquote() << QStringLiteral("Edit lock answer failed (%1): %2")
                                         .arg(cls, logname::text(errorMessageOf(reply)));
                m_answered.remove(id);
                return;
              }
              const QString outcome = str(reply, "outcome");
              if (outcome == QLatin1String("lost")) {
                lost(obj(reply, "lock"));
                return;
              }
              if (outcome != QLatin1String("answered")) {
                qInfo().noquote() << QStringLiteral("Edit lock answer: %1").arg(outcome);
                return;
              }
              m_lock = obj(reply, "lock");
              QString until;
              for (const QJsonValue& value : m_lock.value(QStringLiteral("requests")).toArray()) {
                if (str(value.toObject(), "id") == id) {
                  until = str(obj(value.toObject(), "answer"), "until");
                }
              }
              if (kind == QLatin1String("keep")) {
                m_keptRequest = id;
                m_keepTimer->start(scaledMs(15 * 60.0));
                qInfo().noquote() << QStringLiteral("Edit lock request of %1: kept until %2")
                                         .arg(requesterName(request), until);
              } else {
                qInfo().noquote() << QStringLiteral("Edit lock request of %1 declined%2")
                                         .arg(requesterName(request),
                                              message.isEmpty() ? QString() : QStringLiteral(": ") + logname::text(message));
              }
              if (m_live != nullptr) {
                QJsonObject published{{QStringLiteral("type"), QStringLiteral("answer")},
                                      {QStringLiteral("name"), myName()},
                                      {QStringLiteral("path"), m_relative},
                                      {QStringLiteral("for"), str(request, "session")},
                                      {QStringLiteral("answer"), kind}};
                if (!until.isEmpty()) {
                  published.insert(QStringLiteral("until"), until);
                }
                if (!message.isEmpty()) {
                  published.insert(QStringLiteral("message"), message);
                }
                m_live->publishRequest(m_root, published);
              }
            });
}

void LockController::handOver(const QJsonObject& request, bool withoutSaving, const QString& why) {
  if (m_mode != Mode::Holding) {
    return;
  }
  closeAnswerDialog();
  const QString to = requesterName(request);
  qInfo().noquote() << QStringLiteral("Edit lock: handing %1 over to %2 (%3)").arg(logname::file(fileName()), to, why);
  if (!withoutSaving && m_host.modified()) {
    // Saved as with Save.
    if (!m_host.canSaveNow() || !m_host.saveVersion(QString()) || m_mode != Mode::Holding) {
      qInfo().noquote() << QStringLiteral("Edit lock hand-over cancelled: %1 was not saved")
                               .arg(logname::file(fileName()));
      m_host.status(tr("%1 was not saved: the edit lock stays yours.").arg(fileName()), true);
      return;
    }
  }
  const QJsonObject synced = m_remote.syncNow(tr("Sending the versions of %1 to %2…").arg(fileName(), to));
  const QString cls = errorClassOf(synced);
  if (cls == QLatin1String("conflict") || (!cls.isEmpty() && unreachable(cls))) {
    qInfo().noquote() << QStringLiteral("Edit lock hand-over stopped: the sync of %1 failed (%2)")
                             .arg(logname::file(fileName()), cls);
    m_idle = true;
    refresh(true);
    m_host.status(cls == QLatin1String("conflict")
                      ? tr("The versions of %1 could not be sent: Sync needs your choice first. The edit lock stays "
                           "yours, marked idle.")
                            .arg(fileName())
                      : tr("The versions of %1 could not be sent: %2").arg(fileName(), errorMessageOf(synced)),
                  true);
    updateIndicator();
    return;
  }
  if (m_mode != Mode::Holding) {
    return;
  }
  const QJsonObject handed =
      runNow(lockTask(QStringLiteral("lock_hand_over"),
                      {lockCommand("lock_hand_over", {{QStringLiteral("path"), m_path},
                                                  {QStringLiteral("to"), str(request, "session")}})}),
             tr("Handing the edit lock of %1 over to %2…").arg(fileName(), to));
  const QString failure = errorClassOf(handed);
  if (!failure.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Edit lock hand-over failed (%1): %2")
                             .arg(failure, logname::text(errorMessageOf(handed)));
    m_host.status(tr("The edit lock of %1 could not be handed over: %2").arg(fileName(), errorMessageOf(handed)), true);
    schedulePoll();
    return;
  }
  const QString outcome = str(handed, "outcome");
  if (outcome == QLatin1String("handed_over")) {
    qInfo().noquote() << QStringLiteral("Edit lock handed over: %1 to %2").arg(logname::file(fileName()), to);
    if (m_live != nullptr) {
      m_live->publishRequest(m_root, {{QStringLiteral("type"), QStringLiteral("answer")},
                                      {QStringLiteral("name"), myName()},
                                      {QStringLiteral("path"), m_relative},
                                      {QStringLiteral("for"), str(request, "session")},
                                      {QStringLiteral("answer"), QStringLiteral("released")}});
    }
    const QJsonObject lock = obj(handed, "lock");
    publishLock(lock);
    m_lostText = tr("You handed the edit lock of %1 to %2.").arg(fileName(), to);
    turnReadOnly(Why::HandedOver, lock);
    if (m_kept) {
      qInfo().noquote() << QStringLiteral("Edit lock handed over: the unsaved changes of %1 stay")
                               .arg(logname::file(fileName()));
    }
    updateBanner();
    schedulePoll();
    return;
  }
  if (outcome == QLatin1String("lost") || outcome == QLatin1String("free")) {
    lost(obj(handed, "lock"));
    return;
  }
  qInfo().noquote() << QStringLiteral("Edit lock hand-over: %1").arg(outcome);
  schedulePoll(0);
}

bool LockController::releaseAll(const QString& label, int limitSeconds) {
  if (m_root.isEmpty()) {
    return true;
  }
  const QJsonObject answer = runNow(
      lockTask(QStringLiteral("lock_release"), {lockCommand("lock_release", {{QStringLiteral("all"), true}})}), label,
      limitSeconds);
  const QString cls = errorClassOf(answer);
  if (!cls.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Edit lock release failed (%1): %2")
                             .arg(cls, logname::text(errorMessageOf(answer)));
    return false;
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("released")).toArray()) {
    qInfo().noquote() << QStringLiteral("Edit lock released: %1").arg(value.toString());
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("withdrawn")).toArray()) {
    qInfo().noquote() << QStringLiteral("Edit lock request withdrawn: %1").arg(value.toString());
    if (m_live != nullptr && !value.toString().isEmpty()) {
      m_live->publishRequest(m_root, {{QStringLiteral("type"), QStringLiteral("withdrawn")},
                                      {QStringLiteral("path"), value.toString()}});
    }
  }
  return true;
}

bool LockController::closeLock(bool quit) {
  if (m_root.isEmpty()) {
    return true;
  }
  if (m_mode == Mode::None) {
    // No lock (edit locks off): who has the design open is told still.
    if (m_live != nullptr) {
      m_live->publishOpen(m_root, m_relative, QString());
    }
    return true;
  }
  m_pollTimer->stop();
  stopTimers();
  closeAnswerDialog();
  if (m_dialog != nullptr) {
    m_dialog->close();
  }
  bool release = m_mode == Mode::Holding || m_mode == Mode::Unconfirmed || m_mode == Mode::Taking || m_requested;
  // The versions are sent while the design's project is the current one
  // (the remote's work is the current project's); another project opened
  // already, they wait to be sent there.
  if (m_mode == Mode::Holding && sameFolderPath(m_host.project().root, m_root)) {
    // Closing MitCad waits only briefly, saying so (mitcad#1895).
    const int seconds = quit ? closeWaitSeconds() : 0;
    const QJsonObject synced =
        quit ? m_remote.syncNow(tr("Sending the versions of %1 before MitCad closes…\nWhat is not sent within %n "
                                   "second(s) is sent the next time the project opens.",
                                   nullptr, seconds)
                                    .arg(fileName()),
                                seconds)
             : m_remote.syncNow(tr("Sending the versions of %1…").arg(fileName()));
    const QString cls = errorClassOf(synced);
    if (cls == QLatin1String("conflict")) {
      qInfo().noquote() << QStringLiteral("Edit lock: the sync of %1 needs a choice before the release: asked")
                               .arg(logname::file(fileName()));
      QMessageBox box(QMessageBox::Question, tr("Edit Lock"),
                      tr("The versions of %1 cannot be sent: the remote has newer versions of files you changed too, "
                         "and a sync needs your choice.")
                          .arg(fileName()),
                      QMessageBox::NoButton, &m_window);
      box.setInformativeText(tr("Without them sent, others do not see your changes when they get the edit lock."));
      QPushButton* resolve = box.addButton(tr("&Resolve Sync"), QMessageBox::AcceptRole);
      QPushButton* without = box.addButton(tr("Release &Without Sending"), QMessageBox::DestructiveRole);
      QPushButton* keep = box.addButton(tr("&Keep Lock"), QMessageBox::RejectRole);
      box.setDefaultButton(resolve);
      prepareModal(&box);
      execDialog(&box);
      if (box.clickedButton() == resolve) {
        qInfo().noquote() << QStringLiteral("Edit lock: Resolve Sync");
        startHoldingTimers();
        schedulePoll();
        QTimer::singleShot(0, &m_remote, [remote = &m_remote] { remote->sync(); });
        return false;
      }
      if (box.clickedButton() == without) {
        qInfo().noquote() << QStringLiteral("Edit lock: Release Without Sending");
      } else {
        qInfo().noquote() << QStringLiteral("Edit lock: Keep Lock");
        (void)keep;
        release = false;
      }
    } else if (!cls.isEmpty() && unreachable(cls)) {
      // Offline: the lock stays until it is stale.
      qInfo().noquote() << QStringLiteral("Edit lock stays: %1 (%2)").arg(logname::file(fileName()), cls);
      release = false;
    }
  }
  if (release) {
    releaseAll(quit ? tr("Releasing the edit lock of %1…").arg(fileName())
                    : tr("Closing %1: releasing its edit lock…").arg(fileName()),
               quit ? closeWaitSeconds() : 0);
    if (m_mode == Mode::Holding) {
      publishLock(QJsonObject());
    }
  }
  if (m_live != nullptr) {
    m_live->publishOpen(m_root, m_relative, QString());
  }
  return true;
}

void LockController::closeInBackground() {
  if (m_root.isEmpty()) {
    return;
  }
  if (m_mode == Mode::None) {
    // No lock (edit locks off): who has the design open is told still.
    if (m_live != nullptr) {
      m_live->publishOpen(m_root, m_relative, QString());
    }
    return;
  }
  m_pollTimer->stop();
  stopTimers();
  closeAnswerDialog();
  if (m_dialog != nullptr) {
    m_dialog->close();
  }
  // The design's running lock work is of no use now: stopped, not waited
  // for (its answer is dropped; the release waits in the queue behind it).
  ++m_generation;
  m_queue.clear();
  if (m_task != nullptr) {
    m_task->cancel();
  }
  const bool holding = m_mode == Mode::Holding;
  const bool release = holding || m_mode == Mode::Unconfirmed || m_mode == Mode::Taking || m_requested;
  // The versions are sent while the design's project is the current one,
  // as when the window closes.
  QString author;
  if (holding && sameFolderPath(m_host.project().root, m_root)) {
    const std::optional<QString> chosen = m_remote.versionAuthor(m_root);
    if (chosen) {
      author = *chosen;
    }
  }
  const QString root = m_root;
  const QString relative = m_relative;
  const QString name = fileName();
  if (!release && author.isEmpty()) {
    if (m_live != nullptr) {
      m_live->publishOpen(root, relative, QString());
    }
    return;
  }
  const QByteArray where = root.toUtf8();
  const QByteArray info = compactJson({{QStringLiteral("cmd"), QStringLiteral("remote_info")}});
  const QByteArray sync = author.isEmpty() ? QByteArray()
                                           : compactJson({{QStringLiteral("cmd"), QStringLiteral("sync")},
                                                          {QStringLiteral("author"), author},
                                                          {QStringLiteral("fetch"), true}});
  const QByteArray releaseJson =
      release ? compactJson(lockCommand("lock_release", {{QStringLiteral("all"), true}})) : QByteArray();
  RemoteTask* task = RemoteTask::custom(
      sync.isEmpty() ? QStringLiteral("lock_release") : QStringLiteral("sync"),
      [where, info, sync, releaseJson](const SyncControl& control) {
        const rust::Box<Project> project = open_project(rustStr(where));
        QJsonObject out;
        if (!sync.isEmpty()) {
          // Only when versions wait: a sync with nothing to send would
          // still reach the server.
          const QJsonObject remote = parseObject(project->command(rustStr(info)));
          if (remote.value(QStringLiteral("ahead")).toInt(0) > 0) {
            const QJsonObject synced = parseObject(project->command_with(rustStr(sync), control));
            out.insert(QStringLiteral("sync"), synced);
            const QString cls = errorClassOf(synced);
            if (cls == QLatin1String("conflict") || unreachable(cls)) {
              // The lock stays: until a sync, or until it is stale.
              out.insert(QStringLiteral("kept"), cls);
              return out;
            }
          }
        }
        if (!releaseJson.isEmpty()) {
          out.insert(QStringLiteral("release"), parseObject(project->command_with(rustStr(releaseJson), control)));
        }
        return out;
      },
      this);
  task->setProject(root);
  qInfo().noquote() << QStringLiteral("Edit lock: closing %1 in the background (%2%3)")
                           .arg(logname::file(name), sync.isEmpty() ? QString() : QStringLiteral("send, "),
                                release ? QStringLiteral("release") : QStringLiteral("keep"));
  connect(task, &RemoteTask::finished, this, [this, task, root, relative, name, holding] {
    const QJsonObject answer = task->answer();
    task->deleteLater();
    const QJsonObject synced = answer.value(QStringLiteral("sync")).toObject();
    if (!synced.isEmpty()) {
      m_remote.syncedInBackground(root, synced);
    }
    const QString kept = answer.value(QStringLiteral("kept")).toString();
    const QString cls = errorClassOf(answer);
    if (!kept.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Edit lock stays: %1 (%2)").arg(logname::file(name), kept);
      m_host.status(kept == QLatin1String("conflict")
                        ? tr("The versions of %1 were not sent: the server has newer versions of files you changed "
                             "too. Sync to choose what to keep; its edit lock stays until then.")
                              .arg(name)
                        : tr("The versions of %1 wait: the project's server could not be reached. They are sent "
                             "later; its edit lock stays until then.")
                              .arg(name),
                    true);
    } else if (!cls.isEmpty()) {
      // The task itself failed (the project could not be opened).
      qInfo().noquote() << QStringLiteral("Edit lock: closing %1 failed (%2): %3")
                               .arg(logname::file(name), cls, logname::text(errorMessageOf(answer)));
    } else {
      const QJsonObject released = answer.value(QStringLiteral("release")).toObject();
      const QString failed = errorClassOf(released);
      if (!failed.isEmpty()) {
        qInfo().noquote() << QStringLiteral("Edit lock release failed (%1): %2")
                                 .arg(failed, logname::text(errorMessageOf(released)));
      }
      for (const QJsonValue& value : released.value(QStringLiteral("released")).toArray()) {
        qInfo().noquote() << QStringLiteral("Edit lock released: %1").arg(value.toString());
      }
      for (const QJsonValue& value : released.value(QStringLiteral("withdrawn")).toArray()) {
        qInfo().noquote() << QStringLiteral("Edit lock request withdrawn: %1").arg(value.toString());
        if (m_live != nullptr && !value.toString().isEmpty()) {
          m_live->publishRequest(root, {{QStringLiteral("type"), QStringLiteral("withdrawn")},
                                        {QStringLiteral("path"), value.toString()}});
        }
      }
      if (failed.isEmpty() && holding && m_live != nullptr) {
        m_live->publishLock(root, relative, QJsonObject());
      }
    }
    if (m_live != nullptr) {
      m_live->publishOpen(root, relative, QString());
    }
  });
  task->start();
}

void LockController::releaseByUser() {
  if (m_mode != Mode::Holding) {
    return;
  }
  if (m_host.modified()) {
    QMessageBox box(QMessageBox::Question, tr("Release Edit Lock"),
                    tr("%1 has unsaved changes. Save them before releasing the edit lock?").arg(fileName()),
                    QMessageBox::Save | QMessageBox::Discard | QMessageBox::Cancel, &m_window);
    box.button(QMessageBox::Save)->setText(tr("&Save and Release"));
    box.button(QMessageBox::Discard)->setText(tr("Release &Without Saving"));
    prepareModal(&box);
    const int chosen = execDialog(&box);
    if (chosen == QMessageBox::Cancel) {
      return;
    }
    if (chosen == QMessageBox::Save && (!m_host.saveVersion(QString()) || m_mode != Mode::Holding)) {
      return;
    }
  }
  const QJsonObject synced = m_remote.syncNow(tr("Sending the versions of %1…").arg(fileName()));
  const QString cls = errorClassOf(synced);
  if (cls == QLatin1String("conflict")) {
    m_host.status(tr("The versions of %1 could not be sent: Sync needs your choice first.").arg(fileName()), true);
    return;
  }
  if (!releaseAll(tr("Releasing the edit lock of %1…").arg(fileName()))) {
    m_host.status(tr("The edit lock of %1 could not be released.").arg(fileName()), true);
    return;
  }
  m_releasedText = tr("You released the edit lock of %1.").arg(fileName());
  publishLock(QJsonObject());
  turnReadOnly(Why::Released, QJsonObject());
  schedulePoll();
}

void LockController::showDetails() {
  QStringList lines;
  lines << tr("Design: %1").arg(m_relative.isEmpty() ? fileName() : m_relative);
  if (m_mode == Mode::Holding) {
    lines << tr("Edit lock: yours (this window), since %1%2")
                 .arg(clockText(timeOf(m_lock.value(QStringLiteral("taken_at")))),
                      m_idle ? tr(", marked idle") : QString());
  } else if (!m_lock.isEmpty()) {
    lines << tr("Edit lock: %1 <%2>, since %3, last active %4%5")
                 .arg(ownerName(m_lock), str(obj(m_lock, "owner"), "email"),
                      clockText(timeOf(m_lock.value(QStringLiteral("taken_at")))),
                      agoText(timeOf(m_lock.value(QStringLiteral("active_at")))),
                      str(m_lock, "state") == QLatin1String("idle") ? tr(" (idle)") : QString());
  } else if (m_mode == Mode::Unconfirmed) {
    lines << tr("Edit lock: not confirmed (the remote could not be reached)");
  } else {
    lines << tr("Edit lock: none");
  }
  QStringList requests;
  for (const QJsonValue& value : m_lock.value(QStringLiteral("requests")).toArray()) {
    const QJsonObject request = value.toObject();
    if (request.value(QStringLiteral("mine")).toBool()) {
      requests << tr("yours");
    } else if (request.value(QStringLiteral("stale")).isString()) {
      requests << tr("%1 (stale: their MitCad no longer asks)").arg(requesterName(request));
    } else {
      requests << requesterName(request);
    }
  }
  if (!requests.isEmpty()) {
    lines << tr("Requests: %1").arg(requests.join(QStringLiteral(", ")));
  }
  const QString also = alsoOpenText();
  lines << (also.isEmpty() ? tr("Also open: nobody else known (live updates show it)") : also);
  const QString live = m_host.liveDetails && !m_root.isEmpty() ? m_host.liveDetails(m_root) : QString();
  if (live.isEmpty()) {
    lines << tr("Live updates: not connected; the remote is read every %1 s").arg(pollSeconds());
  } else {
    lines << live << tr("The remote is read every %1 s").arg(pollSeconds());
  }
  lines << tr("Malformed lock references dropped: %1; live messages dropped: %2").arg(m_dropped).arg(m_liveDropped);
  qInfo().noquote() << QStringLiteral("Edit lock details: %1").arg(lines.join(QStringLiteral(" | ")));
  QMessageBox box(QMessageBox::Information, tr("Edit Lock Details"), lines.join(QLatin1Char('\n')), QMessageBox::Close,
                  &m_window);
  box.setTextFormat(Qt::PlainText);
  prepareModal(&box);
  execDialog(&box);
}

// ---------------------------------------------------------------------------
// Sync, newer versions, the probe

bool LockController::confirmSend() {
  const ProjectState project = m_host.project();
  if (project.kind != ProjectState::Kind::Cloud) {
    return true;
  }
  const QJsonObject plan = localCommand(project.root, {{QStringLiteral("cmd"), QStringLiteral("sync_plan")},
                                                       {QStringLiteral("fetch"), false},
                                                       {QStringLiteral("locks"), QStringLiteral("last")},
                                                       {QStringLiteral("session"), m_host.session().toLower()}});
  const QJsonArray locked = plan.value(QStringLiteral("locked")).toArray();
  if (locked.isEmpty()) {
    return true;
  }
  QStringList files;
  for (const QJsonValue& value : locked) {
    const QJsonObject entry = value.toObject();
    const QJsonObject lock = obj(entry, "lock");
    files << tr("%1 (%2)").arg(str(entry, "path"),
                               lock.value(QStringLiteral("same_owner")).toBool() ? tr("you, in another window")
                                                                                  : ownerName(lock));
  }
  qInfo().noquote() << QStringLiteral("Sync: files someone else holds the edit lock of: %1: asked")
                           .arg(logname::file(files).join(QStringLiteral(", ")));
  QMessageBox box(QMessageBox::Warning, tr("Sync"),
                  tr("Someone else holds the edit lock of %n file(s) whose versions Sync would send: %1.", nullptr,
                     static_cast<int>(files.size()))
                      .arg(files.join(QStringLiteral(", "))),
                  QMessageBox::Cancel, &m_window);
  box.setInformativeText(tr("Sent anyway, the editor's next sync asks which version to keep."));
  QPushButton* send = box.addButton(tr("Send &Anyway"), QMessageBox::AcceptRole);
  box.setDefaultButton(QMessageBox::Cancel);
  prepareModal(&box);
  execDialog(&box);
  const bool anyway = box.clickedButton() == send;
  qInfo().noquote() << (anyway ? QStringLiteral("Sync: Send Anyway") : QStringLiteral("Sync: not sent (locked files)"));
  return anyway;
}

bool LockController::newerVersion(const QString& file, const QJsonObject& incoming) {
  if (!samePath(file, m_path)) {
    return false;
  }
  const QJsonArray versions = incoming.value(QStringLiteral("file_versions")).toArray();
  const bool differs = incoming.value(QStringLiteral("differs")).toBool() && !versions.isEmpty();
  if (m_mode == Mode::Taking) {
    // Brought up to date once the lock is taken.
    m_newerWhileTaking = differs;
    m_checkedWhileTaking = true;
    return differs;
  }
  if (m_mode == Mode::Holding) {
    if (!m_syncAfterCheck) {
      return false;
    }
    m_syncAfterCheck = false;
    if (differs) {
      qInfo().noquote() << QStringLiteral("Edit lock: bringing %1 up to date (sync)").arg(logname::file(fileName()));
      QTimer::singleShot(0, &m_remote, [remote = &m_remote] { remote->sync(); });
      return true;
    }
    return false;
  }
  if (m_mode != Mode::ReadOnly || !differs || m_kept) {
    return false;
  }
  // A read-only window shows the editor's version as it comes.
  const QJsonObject newest = versions.first().toObject();
  const QString name = str(obj(newest, "author"), "name");
  const QString at = clockText(QDateTime::fromSecsSinceEpoch(newest.value(QStringLiteral("time")).toInteger()));
  QString error;
  if (!m_host.showVersion(str(newest, "id"), error)) {
    qInfo().noquote() << QStringLiteral("Edit lock: the newer version of %1 could not be shown: %2")
                             .arg(logname::file(fileName()), logname::text(error));
    return false;
  }
  m_following = true;
  const QString text = tr("Updated to %1's version saved at %2.").arg(name, at);
  qInfo().noquote() << QStringLiteral("Updated to %1's version saved at %2.").arg(name, at);
  m_host.status(text, false);
  return true;
}

void LockController::probe(QObject* context, std::function<void(bool accepted, const QString& message)> done) {
  const ProjectState project = m_host.project();
  if (project.kind != ProjectState::Kind::Cloud) {
    return;
  }
  const QString key = project.root + QLatin1Char('|') + project.remoteUrl;
  const QPointer<QObject> guard(context);
  if (m_probes.contains(key)) {
    const std::pair<bool, QString> known = m_probes.value(key);
    QTimer::singleShot(0, this, [guard, done, known] {
      if (guard != nullptr) {
        done(known.first, known.second);
      }
    });
    return;
  }
  const QByteArray root = project.root.toUtf8();
  const QByteArray json = compactJson(lockCommand("lock_probe"));
  RemoteTask* task = RemoteTask::custom(
      QStringLiteral("lock_probe"),
      [root, json](const SyncControl& control) {
        const rust::Box<Project> repository = open_project(rustStr(root));
        return parseObject(repository->command_with(rustStr(json), control));
      },
      this);
  task->setProject(project.root);
  connect(task, &RemoteTask::finished, this, [this, task, key, guard, done] {
    const QJsonObject answer = task->answer();
    task->deleteLater();
    const QString cls = errorClassOf(answer);
    if (!cls.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Edit locks probe failed (%1): %2")
                               .arg(cls, logname::text(errorMessageOf(answer)));
      return; // asked again next time
    }
    const bool accepted = answer.value(QStringLiteral("accepted")).toBool();
    const QString message = str(answer, "message");
    m_probes.insert(key, {accepted, message});
    qInfo().noquote() << (accepted ? QStringLiteral("Edit locks probe: the remote accepts MitCad's lock references")
                                   : QStringLiteral("Edit locks probe: %1 (%2)").arg(logname::text(message), str(answer, "reason")));
    if (guard != nullptr) {
      done(accepted, message);
    }
  });
  task->start();
}

// ---------------------------------------------------------------------------
// Live updates

void LockController::liveEvent(const QString& root, const QJsonObject& event) {
  const QString type = str(event, "type");
  if ((type == QLatin1String("request") || type == QLatin1String("lock")) && !event.value(QStringLiteral("own")).toBool()) {
    // A lock held for Edit in Place (mitcad#2397): its refs read at once.
    for (auto it = m_held.cbegin(); it != m_held.cend(); ++it) {
      if (sameFolderPath(it.value(), root)) {
        m_heldPollTimer->start(0);
        break;
      }
    }
  }
  if (m_root.isEmpty() || !sameFolderPath(root, m_root)) {
    return;
  }
  const QString me = m_host.session().toLower();
  if (type == QLatin1String("lock") || type == QLatin1String("request") || type == QLatin1String("version")) {
    if (!event.value(QStringLiteral("own")).toBool()) {
      schedulePoll(0); // only the refs grant a lock: read them at once
    }
    return;
  }
  if (type == QLatin1String("open")) {
    const QString session = str(event, "session");
    if (str(event, "file") != m_fileId || session == me) {
      return;
    }
    const QJsonValue entry = event.value(QStringLiteral("entry"));
    if (entry.isObject()) {
      m_alsoOpen.insert(session, entry.toObject());
    } else {
      m_alsoOpen.remove(session);
    }
    const QString entries = alsoOpenEntries();
    qInfo().noquote() << QStringLiteral("Edit lock: also open: %1")
                             .arg(entries.isEmpty() ? QStringLiteral("nobody else") : entries);
    updateBanner();
    return;
  }
  if (type == QLatin1String("session")) {
    const QString session = str(event, "session");
    const QString state = str(event, "state");
    if (state == QLatin1String("offline") || state == QLatin1String("left")) {
      m_alsoOpen.remove(session);
      updateBanner();
    }
    if (state == QLatin1String("offline") && m_mode == Mode::ReadOnly && str(m_lock, "session") == session) {
      offlineWill(session, event);
    }
    return;
  }
  if (type == QLatin1String("subscribed")) {
    m_alsoOpen.clear();
    schedulePoll(0);
    return;
  }
  if (type == QLatin1String("dropped")) {
    m_liveDropped = event.value(QStringLiteral("count")).toInt();
  }
}

void LockController::liveStateChanged(const QString& root, bool connected) {
  if (m_root.isEmpty() || !sameFolderPath(root, m_root)) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Edit locks: live updates %1: the remote is read every %2 s")
                           .arg(connected ? QStringLiteral("connected") : QStringLiteral("not connected"))
                           .arg(pollSeconds());
  if (m_mode == Mode::Holding) {
    refresh(true); // the lock's poll interval and `mqtt`
  }
  schedulePoll(0);
}

void LockController::offlineWill(const QString& session, const QJsonObject& event) {
  if (m_offlineAsked.contains(session) || m_dialog != nullptr) {
    return;
  }
  m_offlineAsked.insert(session);
  const QString name = ownerName(m_lock);
  const QString at = clockText(timeOf(event.value(QStringLiteral("since"))));
  const QString text = tr("%1's MitCad lost its connection at %2. Take the edit lock of %3?").arg(name, at, fileName());
  auto* box = new QMessageBox(QMessageBox::Question, tr("Edit Lock"), text, QMessageBox::NoButton, &m_window);
  box->setAttribute(Qt::WA_DeleteOnClose);
  box->setTextFormat(Qt::PlainText);
  QPushButton* takeIt = box->addButton(tr("&Take the Edit Lock"), QMessageBox::AcceptRole);
  box->addButton(tr("&Not Now"), QMessageBox::RejectRole);
  qInfo().noquote() << QStringLiteral("Edit lock dialog: %1 [Take the Edit Lock, Not Now]").arg(logname::text(text));
  const QString commit = str(m_lock, "commit");
  connect(box, &QMessageBox::finished, this, [this, box, takeIt, commit, generation = m_generation] {
    if (generation != m_generation) {
      return;
    }
    if (box->clickedButton() == takeIt) {
      qInfo().noquote() << QStringLiteral("Edit lock dialog: Take the Edit Lock");
      take(commit);
    } else {
      qInfo().noquote() << QStringLiteral("Edit lock dialog: Not Now");
    }
  });
  m_dialog = box;
  prepareModal(box);
  showDialog(box);
}

// ---------------------------------------------------------------------------
// What shows

void LockController::publishOpen() {
  if (m_live == nullptr || m_root.isEmpty()) {
    return;
  }
  // A design of a Cloud project (m_root) is open, editable or read-only,
  // with or without edit locks.
  m_live->publishOpen(m_root, m_relative,
                      m_mode == Mode::ReadOnly ? QStringLiteral("read-only") : QStringLiteral("editing"));
}

void LockController::publishLock(const QJsonObject& lock) {
  if (m_live != nullptr && !m_root.isEmpty()) {
    m_live->publishLock(m_root, m_relative, lock);
  }
}

void LockController::updateIndicator() {
  QString text;
  QString state;
  switch (m_mode) {
  case Mode::None:
    state = QStringLiteral("none");
    break;
  case Mode::Taking:
    // The window stays editable meanwhile (mitcad#1895: the server may be
    // slow).
    text = tr("Checking the lock…");
    state = QStringLiteral("taking");
    break;
  case Mode::Holding:
    if (m_offline) {
      text = tr("Edit lock not confirmed (offline)");
    } else {
      text = m_idle ? tr("Editing (idle)") : tr("Editing");
    }
    state = m_idle ? QStringLiteral("editing, idle") : QStringLiteral("editing");
    break;
  case Mode::Unconfirmed:
    text = tr("Edit lock not confirmed (offline)");
    state = QStringLiteral("not confirmed");
    break;
  case Mode::ReadOnly:
    if (!m_lock.isEmpty() && !m_lock.value(QStringLiteral("mine")).toBool()) {
      text = tr("Read-only (%1)").arg(ownerName(m_lock));
    } else {
      text = tr("Read-only");
    }
    state = QStringLiteral("read-only");
    break;
  }
  m_indicator.setLockText(text);
  m_indicator.setLockActions(actions());
  const QString line = QStringLiteral("%1 %2").arg(state, fileName());
  if (line != m_loggedState) {
    m_loggedState = line;
    qInfo().noquote() << QStringLiteral("Edit lock state: %1%2")
                             .arg(state,
                                  m_path.isEmpty() ? QString() : QStringLiteral(", ") + logname::file(fileName()));
  }
}

void LockController::updateBanner() {
  if (m_bar == nullptr) {
    return;
  }
  if (!isReadOnly()) {
    if (m_bar->isVisible()) {
      qInfo().noquote() << QStringLiteral("Lock banner: hidden");
    }
    m_bar->hide();
    m_banner->clear();
    return;
  }
  const QString request = tr("&Request Edit Access…");
  const QString edit = tr("&Edit");
  const QString copy = tr("Save as &Copy…");
  const QString version = tr("Save as New &Version");
  const QString takeOver = tr("&Take Over");
  QString text;
  QStringList buttons;
  const bool canRequest = !m_root.isEmpty();
  switch (m_why) {
  case Why::HeldByOther:
    if (m_lock.isEmpty()) {
      text = tr("Read-only: nobody is editing %1 now.").arg(fileName());
      buttons << edit;
    } else if (m_requested && m_requestState == QLatin1String("kept")) {
      text = tr("Read-only: %1 keeps the edit lock until %2.")
                 .arg(ownerName(m_lock),
                      clockText(timeOf(obj(obj(m_lock, "my_request"), "answer").value(QStringLiteral("until")))));
    } else if (m_requested) {
      text = tr("Read-only: waiting for %1's answer.").arg(ownerName(m_lock));
    } else if (!m_declined.isEmpty() || m_requestState == QLatin1String("declined")) {
      text = m_declined.isEmpty() ? tr("Read-only: %1 declined your request.").arg(ownerName(m_lock))
                                  : tr("Read-only: %1 declined your request: \"%2\"").arg(ownerName(m_lock), m_declined);
      buttons << request;
    } else if (str(m_lock, "state") == QLatin1String("idle")) {
      text = tr("Read-only: %1 is away (idle since %2).")
                 .arg(ownerName(m_lock), clockText(timeOf(m_lock.value(QStringLiteral("idle_since")))));
      buttons << request;
    } else {
      text = tr("Read-only: %1 is editing (since %2, last active %3).")
                 .arg(ownerName(m_lock), clockText(timeOf(m_lock.value(QStringLiteral("taken_at")))),
                      agoText(timeOf(m_lock.value(QStringLiteral("active_at")))));
      buttons << request;
    }
    break;
  case Why::Free:
    text = tr("Read-only: nobody is editing %1 now.").arg(fileName());
    buttons << edit;
    break;
  case Why::Opened:
    text = tr("Read-only: %1 was opened without an edit lock.").arg(fileName());
    buttons << edit;
    break;
  case Why::Released:
    text = m_releasedText;
    buttons << edit;
    break;
  case Why::Lost:
  case Why::HandedOver:
    text = m_lostText;
    if (m_requested) {
      text += QLatin1Char(' ') + tr("Waiting for %1's answer.").arg(ownerName(m_lock));
    } else if (!m_declined.isEmpty() || m_requestState == QLatin1String("declined")) {
      text += QLatin1Char(' ') + (m_declined.isEmpty() ? tr("%1 declined your request.").arg(ownerName(m_lock))
                                                       : tr("%1 declined your request: \"%2\"").arg(ownerName(m_lock),
                                                                                                   m_declined));
    }
    if (m_kept) {
      buttons << copy << version;
    }
    if (!m_requested) {
      buttons << (m_lock.isEmpty() ? edit : request);
    }
    break;
  }
  if (!canRequest) {
    // Outside projects nobody is asked: the lock is taken over, and no
    // version keeps the changes (mitcad#5170).
    if (buttons.removeAll(request) > 0) {
      buttons << takeOver;
    }
    buttons.removeAll(version);
  }
  if (m_kept && !buttons.contains(copy)) {
    buttons.prepend(copy);
  }
  const QString also = alsoOpenText();
  if (!also.isEmpty()) {
    text += QLatin1Char(' ') + also;
  }
  // The names as shown, in the interface language.
  m_banner->present(text, buttons, [this, request, edit, copy, version, takeOver](const QString& name) {
    const auto chose = [&name](const QString& button) { return name == QString(button).remove(QLatin1Char('&')); };
    if (chose(request)) {
      askForAccess();
    } else if (chose(edit)) {
      if (fileLockable()) {
        takeFile(); // outside projects: editable once it is taken (mitcad#5170)
      } else if (m_root.isEmpty()) {
        // No lock to take (a design opened read-only outside Cloud projects).
        m_mode = Mode::None;
        m_kept = false;
        m_host.readOnlyChanged();
        updateIndicator();
        updateBanner();
      } else {
        take();
      }
    } else if (chose(takeOver)) {
      takeFile(true);
    } else if (chose(copy)) {
      m_host.saveAsCopy();
    } else if (chose(version)) {
      m_host.saveAsNewVersion();
    }
  });
  m_bar->show();
}

} // namespace mitcad
