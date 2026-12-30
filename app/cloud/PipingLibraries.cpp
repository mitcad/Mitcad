// SPDX-License-Identifier: MIT
#include "PipingLibraries.hpp"

#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QPointer>
#include <QSettings>
#include <QStringList>
#include <QtLogging>

#include "../files/Libraries.hpp"
#include "../files/LibraryAutoUpdate.hpp"
#include "../files/RemoteTask.hpp"
#include "../framework/CommandLayout.hpp"
#include "../framework/Unfinished.hpp"
#include "CloudCommunity.hpp"
#include "CloudConsent.hpp"

namespace mitcad {
namespace {

// Whether a piping library for subscribers was on this computer last.
const QString kHereKey = QStringLiteral("libraryBrowser/pipingHere");
// The caller whom MitCad Cloud offered one last.
const QString kOfferedKey = QStringLiteral("libraryBrowser/pipingOffered");

bool failed(const QJsonObject& answer) { return !answer.value(QStringLiteral("error")).toObject().isEmpty(); }

} // namespace

PipingLibraries& PipingLibraries::instance() {
  static PipingLibraries* const own = new PipingLibraries(QCoreApplication::instance());
  return *own;
}

PipingLibraries::PipingLibraries(QObject* parent) : QObject(parent) {
  m_here = QSettings().value(kHereKey).toBool();
  m_offered = cloudEnabled() && !QSettings().value(kOfferedKey).toString().isEmpty();
  m_shown = m_here || m_offered || unfinished::shownByOption(QStringLiteral("piping"));
  if (!m_shown) {
    CommandLayoutStore::instance().setWithheld(commandIds());
  }
  connect(&LibraryAutoUpdate::instance(), &LibraryAutoUpdate::librariesChanged, this, [this] { read(); });
}

bool PipingLibraries::offeredTo(const CloudCommunity& cloud) const {
  const QString kept = QSettings().value(kOfferedKey).toString();
  // Until the account is known (the start, offline) the last answer holds.
  return cloud.enabled() && !kept.isEmpty() && (!cloud.hasAccount() || kept == cloud.subscriberCaller());
}

void PipingLibraries::follow(CloudCommunity* cloud) {
  if (cloud == nullptr) {
    return;
  }
  connect(cloud, &CloudCommunity::libraryFetched, this, [this] { read(); });
  cloudChanged(cloud);
}

void PipingLibraries::cloudChanged(CloudCommunity* cloud) {
  if (cloud == nullptr) {
    return;
  }
  if (!cloud->enabled()) {
    QSettings().remove(kOfferedKey); // signed out on this computer
  }
  m_offered = offeredTo(*cloud);
  update();
  // Without an offer, what was offered before goes from the lists too.
  read();
  ask(cloud);
}

void PipingLibraries::ask(CloudCommunity* cloud) {
  if (m_asking || cloud == nullptr || !cloud->hasAccount()) {
    return;
  }
  m_asking = true;
  const QPointer<PipingLibraries> self = this;
  const QPointer<CloudCommunity> asked = cloud;
  cloud->command({{QStringLiteral("cmd"), QStringLiteral("piping_libraries")},
                  {QStringLiteral("service"), cloud->service()},
                  {QStringLiteral("cache"), librariesDirectory()}},
                 [self, asked, caller = cloud->subscriberCaller()](const QJsonObject& answer) {
                   if (self == nullptr) {
                     return;
                   }
                   self->m_asking = false;
                   if (asked == nullptr) {
                     return;
                   }
                   if (asked->subscriberCaller() != caller) {
                     self->ask(asked); // another account signed in meanwhile
                     return;
                   }
                   // A failure (offline) leaves the last answer as it is.
                   if (failed(answer)) {
                     return;
                   }
                   qInfo().noquote() << QStringLiteral("Piping libraries offered: %1")
                                            .arg(answer.value(QStringLiteral("libraries")).toArray().size());
                   if (answer.value(QStringLiteral("shown")).toBool()) {
                     QSettings().setValue(kOfferedKey, caller);
                   } else {
                     QSettings().remove(kOfferedKey);
                   }
                   self->m_offered = self->offeredTo(*asked);
                   self->update();
                 });
}

void PipingLibraries::read() {
  if (m_reading) {
    m_readAgain = true;
    return;
  }
  m_reading = true;
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("library_piping")}};
  if (!m_offered) {
    command.insert(QStringLiteral("offers"), false);
  }
  RemoteTask* task = RemoteTask::library(command, this);
  connect(task, &RemoteTask::finished, this, [this, task] {
    const QJsonObject answer = task->answer();
    task->deleteLater();
    m_reading = false;
    readDone(answer);
    if (std::exchange(m_readAgain, false)) {
      read();
    }
  });
  task->start();
}

void PipingLibraries::readDone(const QJsonObject& answer) {
  if (failed(answer)) {
    return;
  }
  bool here = false;
  QStringList ids;
  for (const QJsonValue& value : answer.value(QStringLiteral("libraries")).toArray()) {
    const QJsonObject library = value.toObject();
    here = here || library.value(QStringLiteral("closed")).toBool();
    ids << library.value(QStringLiteral("id")).toString();
  }
  qInfo().noquote() << QStringLiteral("Piping libraries here: %1 (%2 design(s) read)")
                           .arg(ids.isEmpty() ? QStringLiteral("none") : ids.join(QStringLiteral(", ")))
                           .arg(answer.value(QStringLiteral("designs_read")).toInt());
  m_here = here;
  if (QSettings().value(kHereKey).toBool() != here) {
    QSettings().setValue(kHereKey, here);
  }
  update();
}

void PipingLibraries::update() {
  const bool shown = m_here || m_offered || unfinished::shownByOption(QStringLiteral("piping"));
  if (shown == m_shown) {
    return;
  }
  m_shown = shown;
  qInfo().noquote() << QStringLiteral("Piping: %1").arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
  // The windows' commands first: the toolbars and menus are made again with
  // the layout.
  emit shownChanged(shown);
  CommandLayoutStore::instance().setWithheld(shown ? QStringList() : commandIds());
}

} // namespace mitcad
