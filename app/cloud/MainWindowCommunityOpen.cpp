// SPDX-License-Identifier: MIT
// Open from the Start page's Community (mitcad#2978, StartCommunity.hpp):
// a publication looked at without copying it into the account's projects.
// Its files are fetched once into this computer's cache of Community parts
// (CloudCommunity::openPart: the core's `publication_open`, mitcad#2983),
// with or without an account and without a fork: nothing is added to the
// account's projects; opened again, from the cache. Its design opens
// read-only in a tab of its own (an empty untitled window is used as it
// is): the window's read-only mode (windowReadOnly, files/MainWindowLocks.cpp,
// as for a MitCad Cloud design with the Reader right only), which refuses
// every edit where it passes, without the edit lock's banner and its Edit.
// The tab and the window title say it is a Community publication and
// read-only; an edit is refused in words with Copy to My Projects in the
// message band (the publication forked into the account's projects as the
// Start page's Copy does); the design does not join the recent designs.
//
// Logs: "Community publication opened read-only: Hex key holder" (also
// when its tab was open already: "Community publication: its tab brought
// forward" first), "Community publication tab: Hex key holder (Community,
// read-only)",
// "Community publication: edit refused (read-only)", "Community
// publication: copying p4", "Community publication: not opened: <text>".
#include "../MainWindow.hpp"

#include <utility>

#include <QFileInfo>
#include <QPointer>
#include <QtLogging>

#include "../WindowManager.hpp"
#include "CloudCommunity.hpp"
#include "CloudController.hpp"
#include "CommunityData.hpp"
#include "CommunityPart.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

void MainWindow::openCommunityPublication(const community::Publication& publication, const QString& licence,
                                          const QString& design, std::function<void(const QString&)> done) {
  if (m_cloud == nullptr || !m_cloud->enabled()) {
    done(tr("MitCad Cloud is off: the account indicator's Turn on MitCad Cloud… connects it"));
    return;
  }
  const QString title = publication.title;
  const QString ref = publication.shortId;
  showHint(tr("Getting %1 from the Community…").arg(title));
  QPointer<MainWindow> self(this);
  m_cloud->community()->openPart(
      publication,
      [self, title, ref, licence, design, done = std::move(done)](const community::Part& part, const QString& error) {
        if (self == nullptr) {
          return;
        }
        if (!error.isEmpty()) {
          qInfo().noquote() << QStringLiteral("Community publication: not opened: %1").arg(logname::text(error));
          done(error);
          return;
        }
        const QString file = community::partDesign(part, design);
        if (file.isEmpty()) {
          done(tr("It has no design to open."));
          return;
        }
        // Its own title where the publication has several designs: the
        // design's name after it.
        const QString shown = part.designs.size() > 1
                                  ? tr("%1: %2").arg(title, QFileInfo(file).completeBaseName())
                                  : title;
        QString failure;
        if (!self->openCommunityDesign(QFileInfo(file).absoluteFilePath(), shown, ref, licence, failure)) {
          const QString text = failure.isEmpty() ? tr("It was not opened.") : failure;
          qInfo().noquote() << QStringLiteral("Community publication: not opened: %1").arg(logname::text(text));
          done(text);
          return;
        }
        done(QString());
      });
}

bool MainWindow::openCommunityDesign(const QString& path, const QString& title, const QString& ref,
                                     const QString& licence, QString& error) {
  error.clear();
  // Open already: its tab comes forward.
  if (m_windowManager != nullptr) {
    if (MainWindow* existing = m_windowManager->findByPath(path)) {
      m_windowManager->present(existing);
      existing->leaveStartPageForDesign();
      qInfo().noquote() << QStringLiteral("Community publication: its tab brought forward");
      qInfo().noquote() << QStringLiteral("Community publication opened read-only: %1").arg(logname::design(title));
      return true;
    }
  }
  // A tab of its own: this window only while it has no design of its own
  // (the Start page's empty untitled one).
  QPointer<MainWindow> target = this;
  bool made = false;
  if (m_windowManager != nullptr && !m_windowManager->reusable(this)) {
    target = m_windowManager->createWindow(false, this, false);
    made = true;
  } else if (m_windowManager == nullptr && !maybeSave()) {
    return false;
  }
  if (target == nullptr) {
    error = tr("No window could be made for it.");
    return false;
  }
  // Known before it opens: the read-only mode, the titles and the recent
  // designs read it from the moment the design is installed.
  target->m_communityOpen = {path, title, ref, licence};
  const bool opened = target->openFile(path, error);
  if (target == nullptr) {
    return false;
  }
  if (!opened) {
    target->m_communityOpen = {};
    if (made && m_windowManager != nullptr) {
      m_windowManager->windowClosed(target);
    }
    return false;
  }
  if (m_windowManager != nullptr) {
    m_windowManager->present(target);
  }
  // Read-only from now on: the actions' state and the log's "Read-only: on".
  target->readOnlyChanged();
  qInfo().noquote() << QStringLiteral("Community publication opened read-only: %1").arg(logname::design(title));
  qInfo().noquote() << QStringLiteral("Community publication tab: %1")
                           .arg(logname::design(target->communityTabTitle()));
  target->showStatus(tr("%1 is open read-only. Copy to My Projects makes a copy you can change.").arg(title),
                     NoticeLevel::Information);
  return true;
}

bool MainWindow::communityReadOnly() const {
  return !m_communityOpen.path.isEmpty() && !m_filePath.isEmpty() &&
         QFileInfo(m_communityOpen.path) == QFileInfo(m_filePath);
}

QString MainWindow::communityTabTitle() const {
  return communityReadOnly() ? tr("%1 (Community, read-only)").arg(m_communityOpen.title) : QString();
}

bool MainWindow::showCommunityRefusal(const QString& message) {
  if (!communityReadOnly() || message.isEmpty() || message != readOnlyReason()) {
    return false;
  }
  qInfo().noquote() << QStringLiteral("Community publication: edit refused (read-only)");
  showActionStatus(message, NoticeLevel::Information, tr("Copy to My Projects"),
                   [this] { copyCommunityPublication(); }, QString(),
                   tr("Makes a copy of it in your MitCad Cloud projects and opens it"));
  return true;
}

void MainWindow::copyCommunityPublication() {
  if (!communityReadOnly()) {
    return;
  }
  if (m_cloud == nullptr || !m_cloud->enabled()) {
    showHint(tr("MitCad Cloud is off: the account indicator's Turn on MitCad Cloud… connects it"));
    return;
  }
  CloudCommunity* community = m_cloud->community();
  if (community == nullptr) {
    return;
  }
  if (!community->hasAccount()) {
    qInfo().noquote() << QStringLiteral("Community publication: copy needs an account");
    showHint(tr("Copying needs a MitCad Cloud account: sign in, then Copy to My Projects again."));
    community->signIn();
    return;
  }
  // The fork needs only the publication's short id (and its title for the
  // words).
  community::Publication publication;
  publication.shortId = m_communityOpen.ref;
  publication.title = m_communityOpen.title;
  const QString title = m_communityOpen.title;
  qInfo().noquote() << QStringLiteral("Community publication: copying %1").arg(publication.shortId);
  showHint(tr("Copying %1 into your projects…").arg(title));
  QPointer<MainWindow> self(this);
  community->copyToProjects(publication, m_communityOpen.licence, [self, title](const QString& error) {
    if (self != nullptr && !error.isEmpty()) {
      self->showError(tr("Could not copy %1 into your projects: %2").arg(title, error));
    }
  });
}

} // namespace mitcad
