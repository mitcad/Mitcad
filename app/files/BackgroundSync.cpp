// SPDX-License-Identifier: MIT
#include "BackgroundSync.hpp"

#include <algorithm>
#include <utility>

#include <QCoreApplication>
#include <QTimer>
#include <QtLogging>

#include "../framework/AppSettings.hpp"
#include "../framework/Json.hpp"
#include "BackgroundSyncText.hpp"
#include "ProjectSettings.hpp"
#include "RemoteTask.hpp"
#include "VersionQueue.hpp"
#include "mitcad_bridge/lib.h"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// How often the listed projects are looked at for one that is due.
constexpr int kTickMs = 60 * 1000;

// MITCAD_TEST_BACKGROUND_SYNC_SECONDS: every project's interval in tests.
int testSeconds() {
  bool ok = false;
  const int seconds = qEnvironmentVariableIntValue("MITCAD_TEST_BACKGROUND_SYNC_SECONDS", &ok);
  return ok && seconds > 0 ? seconds : 0;
}

} // namespace

BackgroundSync& BackgroundSync::instance() {
  static QPointer<BackgroundSync> one;
  if (one == nullptr) {
    one = new BackgroundSync(QCoreApplication::instance());
  }
  return *one;
}

BackgroundSync::BackgroundSync(QObject* parent) : QObject(parent) {
  m_tick = new QTimer(this);
  const int seconds = testSeconds();
  m_tick->setInterval(seconds > 0 ? std::min(seconds * 1000, kTickMs) : kTickMs);
  connect(m_tick, &QTimer::timeout, this, [this] {
    queueDue();
    runNext();
  });
  m_tick->start();
}

void BackgroundSync::addWindow(QObject* window, std::function<QString()> currentRoot) {
  m_windows.erase(std::remove_if(m_windows.begin(), m_windows.end(),
                                 [](const auto& entry) { return entry.first == nullptr; }),
                  m_windows.end());
  m_windows.emplace_back(window, std::move(currentRoot));
}

bool BackgroundSync::isOpen(const QString& root) const {
  const QString key = VersionQueue::keyOf(root);
  return std::any_of(m_windows.begin(), m_windows.end(), [&key](const auto& entry) {
    return entry.first != nullptr && entry.second && VersionQueue::keyOf(entry.second()) == key;
  });
}

void BackgroundSync::setProjects(const QVector<ProjectRow>& projects, bool shown) {
  QHash<QString, Entry> listed;
  QStringList order;
  for (const ProjectRow& row : projects) {
    if (row.kind != ProjectRow::Kind::Cloud || row.noRemoteChosen) {
      continue;
    }
    const QString key = VersionQueue::keyOf(row.root);
    if (key.isEmpty() || listed.contains(key)) {
      continue;
    }
    Entry entry = m_entries.value(key);
    entry.root = row.root;
    // The log names the folder, as the remote work's lines do.
    entry.name = row.folderName.isEmpty() ? row.name : row.folderName;
    listed.insert(key, entry);
    order << key;
  }
  m_entries = std::move(listed);
  m_line.erase(std::remove_if(m_line.begin(), m_line.end(),
                              [this](const QString& key) { return !m_entries.contains(key); }),
               m_line.end());
  if (shown) {
    // The Start page's show: every git project now, but those a window has
    // (its own remote work's).
    int queued = 0;
    for (const QString& key : order) {
      if (key != m_running && !m_line.contains(key) && !isOpen(m_entries.value(key).root)) {
        m_line << key;
        ++queued;
      }
    }
    if (queued > 0) {
      qInfo().noquote() << QStringLiteral("Background sync: %1 git project(s) at the Start page's show").arg(queued);
    }
  } else {
    queueDue();
  }
  runNext();
}

void BackgroundSync::queueDue() {
  const QDateTime now = QDateTime::currentDateTimeUtc();
  const int seconds = testSeconds();
  for (auto it = m_entries.cbegin(); it != m_entries.cend(); ++it) {
    // A project not synced yet waits for the Start page's show.
    if (it->last.isValid() && background::due(it->last, it->minutes, now, seconds) && it.key() != m_running &&
        !m_line.contains(it.key())) {
      m_line << it.key();
    }
  }
}

void BackgroundSync::runNext() {
  if (m_task != nullptr) {
    return;
  }
  while (!m_line.isEmpty()) {
    const QString key = m_line.takeFirst();
    const auto it = m_entries.find(key);
    if (it == m_entries.end()) {
      continue;
    }
    if (isOpen(it->root)) {
      // Its window's remote work checks it, and takes its newer versions
      // when its designs allow.
      it->last = QDateTime::currentDateTimeUtc();
      qDebug().noquote() << QStringLiteral("Background sync: %1 is open: its window syncs it")
                                .arg(logname::project(it->name));
      continue;
    }
    // Preferences' defaults read here; the project's own settings on the
    // task's thread.
    const RemoteSettings settings = RemoteSettings::load();
    ProjectSync defaults;
    defaults.sendAtOnce = settings.autoPush;
    defaults.checkMinutes = settings.checkMinutes;
    defaults.takeNewer = settings.takeNewer;
    const QByteArray where = it->root.toUtf8();
    RemoteTask* task = RemoteTask::custom(
        QStringLiteral("background_sync"),
        [where, defaults](const SyncControl& control) {
          // A project of the thread's own.
          const rust::Box<Project> project = open_project(rustStr(where));
          const QJsonObject read = parseObject(
              project->command(rustStr(compactJson({{QStringLiteral("cmd"), QStringLiteral("project_settings")}}))));
          const ProjectSync sync = projectSyncOf(read, defaults);
          const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("background_sync")},
                                    {QStringLiteral("take"), sync.takeNewer},
                                    {QStringLiteral("send"), sync.sendAtOnce}};
          QJsonObject answer = parseObject(project->command_with(rustStr(compactJson(command)), control));
          answer.insert(QStringLiteral("check_minutes"), sync.checkMinutes);
          return answer;
        },
        this);
    task->setProject(it->root);
    m_task = task;
    m_running = key;
    connect(task, &RemoteTask::finished, this, [this, task, key] {
      const QJsonObject answer = task->answer();
      task->deleteLater();
      m_task = nullptr;
      m_running.clear();
      finished(key, answer);
      runNext();
    });
    task->start();
    return;
  }
}

void BackgroundSync::finished(const QString& key, const QJsonObject& answer) {
  const auto it = m_entries.find(key);
  if (it == m_entries.end()) {
    return;
  }
  it->last = QDateTime::currentDateTimeUtc();
  if (answer.value(QStringLiteral("check_minutes")).isDouble()) {
    it->minutes = answer.value(QStringLiteral("check_minutes")).toInt();
  }
  it->answer = answer;
  qInfo().noquote() << QStringLiteral("Background sync: %1 %2")
                           .arg(logname::project(it->name), background::logged(answer));
  emit projectSynced(it->root, background::changed(answer));
}

BackgroundSync::State BackgroundSync::state(const QString& root) const {
  const auto it = m_entries.constFind(VersionQueue::keyOf(root));
  if (it == m_entries.cend() || it->answer.isEmpty()) {
    return {};
  }
  return {background::problem(it->answer), background::words(it->answer)};
}

RowMarks backgroundMarks(const ProjectRow& row) {
  const BackgroundSync::State state = BackgroundSync::instance().state(row.root);
  RowMarks marks = projectMarks(row, row.ahead, row.behind, state.problem, false);
  if (row.kind == ProjectRow::Kind::Cloud && !state.words.isEmpty()) {
    marks.full += QStringLiteral(" · ") + state.words;
  }
  return marks;
}

} // namespace mitcad
