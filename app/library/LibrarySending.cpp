// SPDX-License-Identifier: MIT
#include "LibrarySending.hpp"

#include <utility>

#include <QDir>
#include <QList>
#include <QTemporaryDir>
#include <QtLogging>

#include "../cloud/CloudClient.hpp"
#include "../cloud/CloudCommunity.hpp"
#include "../cloud/CloudLibraryData.hpp"
#include "../files/RemoteTask.hpp"
#include "../mcp/LogNames.hpp"
#include "../web/WebPage.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {
namespace {

constexpr int kTickMs = 150;

QJsonObject cancelledAnswer() {
  return {{QStringLiteral("error"), QJsonObject{{QStringLiteral("class"), QStringLiteral("cancelled")},
                                                {QStringLiteral("message"), QString()}}}};
}

// A design whose view is needed, as library_views names it.
struct Needed {
  QString component;
  QString design;
  QString key;
};

// The views as library_submit takes them, made on the task's thread; `at`:
// the one it is at.
QJsonArray viewsOf(const QList<Needed>& needed, const QString& folder, qint64 maxBytes, std::atomic<int>& at,
                   const SyncControl& control) {
  QJsonArray views;
  for (qsizetype i = 0; i < needed.size() && !control.is_cancelled(); ++i) {
    at.store(static_cast<int>(i));
    const Needed& one = needed[i];
    const QString file = QDir(folder).filePath(QStringLiteral("%1.glb").arg(i));
    const web::GltfResult made =
        web::writeComponentViewOfFile(one.design, file, maxBytes, [&control] { return control.is_cancelled(); });
    QJsonObject view{{QStringLiteral("component"), one.component}, {QStringLiteral("key"), one.key}};
    if (made.ok) {
      view.insert(QStringLiteral("file"), file);
    } else {
      view.insert(QStringLiteral("error"), made.error);
    }
    views.append(view);
  }
  return views;
}

} // namespace

LibrarySending::LibrarySending(CloudCommunity* cloud, Library library, QObject* parent)
    : QObject(parent), m_cloud(cloud), m_library(std::move(library)) {
  m_tick.setInterval(kTickMs);
  connect(&m_tick, &QTimer::timeout, this, &LibrarySending::tellView);
}

LibrarySending::~LibrarySending() {
  m_done = true;
  if (m_cancelRequest) {
    std::exchange(m_cancelRequest, {})();
  }
  if (m_task != nullptr) {
    m_task->cancel();
    m_task->endOnItsOwn(nullptr);
  }
}

void LibrarySending::request(const QJsonObject& command, std::function<void(const QJsonObject& answer)> next) {
  if (m_cloud == nullptr) {
    finish(cancelledAnswer());
    return;
  }
  const QPointer<LibrarySending> self = this;
  std::function<void()> cancel =
      m_cloud->cancellable(command, [self, next = std::move(next)](const QJsonObject& answer) {
        if (self == nullptr || self->m_done) {
          return;
        }
        self->m_cancelRequest = {};
        next(answer);
      });
  // Without one it was answered at once, and this may be gone.
  if (cancel && self != nullptr) {
    m_cancelRequest = std::move(cancel);
  }
}

void LibrarySending::start() {
  emit progressed(tr("Looking at the components of %1…").arg(m_library.name));
  const QString service = m_cloud != nullptr ? m_cloud->service() : QString();
  request(cloudlibrary::viewsCommand(service, m_library.dir, cloudlibrary::stageFolder(service, m_library.id)),
          [this](const QJsonObject& answer) { makeViews(answer); });
}

void LibrarySending::makeViews(const QJsonObject& answer) {
  if (!cloudErrorClass(answer).isEmpty()) {
    finish(answer);
    return;
  }
  QList<Needed> needed;
  for (const QJsonValue& value : answer.value(QStringLiteral("needed")).toArray()) {
    const QJsonObject one = value.toObject();
    needed.append({one.value(QStringLiteral("component")).toString(), one.value(QStringLiteral("design")).toString(),
                   one.value(QStringLiteral("key")).toString()});
    m_names << one.value(QStringLiteral("name")).toString();
  }
  const int kept = answer.value(QStringLiteral("kept")).toInt();
  const auto maxBytes = static_cast<qint64>(answer.value(QStringLiteral("max_bytes")).toDouble());
  const auto log = [this, kept](qsizetype made, qsizetype failed) {
    qInfo().noquote() << QStringLiteral("Library sending: %1: %2 3D views made, %3 not made, %4 kept")
                             .arg(m_library.id)
                             .arg(made)
                             .arg(failed)
                             .arg(kept);
  };
  if (needed.isEmpty()) {
    log(0, 0);
    submit({});
    return;
  }
  m_folder = std::make_shared<QTemporaryDir>();
  m_at = std::make_shared<std::atomic<int>>(0);
  m_task = RemoteTask::custom(
      QStringLiteral("library_component_views"),
      [needed, maxBytes, folder = m_folder, at = m_at](const SyncControl& control) {
        return QJsonObject{{QStringLiteral("views"), viewsOf(needed, folder->path(), maxBytes, *at, control)}};
      },
      this);
  connect(m_task, &RemoteTask::finished, this, [this, log] {
    m_tick.stop();
    const QJsonArray views = m_task->answer().value(QStringLiteral("views")).toArray();
    m_task->deleteLater();
    m_task.clear();
    qsizetype failed = 0;
    for (const QJsonValue& value : views) {
      const QJsonObject view = value.toObject();
      if (view.contains(QStringLiteral("error"))) {
        ++failed;
        qWarning().noquote() << QStringLiteral("Library sending: no 3D view of %1: %2")
                                    .arg(view.value(QStringLiteral("component")).toString(),
                                         logname::text(view.value(QStringLiteral("error")).toString()));
      }
    }
    log(views.size() - failed, failed);
    submit(views);
  });
  tellView();
  m_tick.start();
  m_task->start();
}

void LibrarySending::tellView() {
  const int at = m_at != nullptr ? m_at->load() : -1;
  if (at == m_told || at < 0 || at >= m_names.size()) {
    return;
  }
  m_told = at;
  emit progressed(tr("Making the 3D view of %1 (%2 of %3)…")
                      .arg(m_names.at(at), QString::number(at + 1), QString::number(m_names.size())));
}

void LibrarySending::submit(const QJsonArray& views) {
  m_submitting = true;
  emit progressed(tr("Sending %1 to MitCad Cloud…").arg(m_library.name));
  const QString service = m_cloud != nullptr ? m_cloud->service() : QString();
  request(cloudlibrary::submitCommand(service, m_library.dir, cloudlibrary::stageFolder(service, m_library.id),
                                      m_library.notes, views),
          [this](const QJsonObject& answer) { finish(answer); });
}

void LibrarySending::cancel() {
  if (m_done) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Library sending: %1: canceled").arg(m_library.id);
  if (m_submitting) {
    // Its answer says whether the version was made before it stopped.
    if (m_cancelRequest) {
      m_cancelRequest();
    }
    return;
  }
  if (m_cancelRequest) {
    std::exchange(m_cancelRequest, {})();
  }
  if (m_task != nullptr) {
    // The view it is at is made to its end by itself.
    m_task->cancel();
    m_task->endOnItsOwn(nullptr);
    m_task.clear();
  }
  finish(cancelledAnswer());
}

void LibrarySending::finish(const QJsonObject& answer) {
  if (m_done) {
    return;
  }
  m_done = true;
  m_tick.stop();
  emit finished(answer);
}

} // namespace mitcad
