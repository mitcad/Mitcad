// SPDX-License-Identifier: MIT
#include "DesignFileLock.hpp"

#include <utility>

#include <QDebug>
#include <QFileInfo>
#include <QtLogging>

#include "FileWorker.hpp"
#include "LinkWatcher.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// How often the owner file is read where the folder tells of no changes.
constexpr double kPollSeconds = 15;
// How long after the last write what the user did is told with another.
constexpr double kTellSeconds = 120;
// How often a lock that could not be taken is tried again.
constexpr double kFailedSeconds = 60;
// Reads and writes that fail for a moment: about 3 s in all.
constexpr int kTries = 10;

} // namespace

DesignFileLock::DesignFileLock(std::function<int(double)> milliseconds, QObject* parent)
    : QObject(parent), m_milliseconds(std::move(milliseconds)) {
  m_watcher = new LinkWatcher(this, QStringLiteral("Design lock file"));
  connect(m_watcher, &LinkWatcher::changed, this, &DesignFileLock::poll);
  connect(m_watcher, &LinkWatcher::removed, this, &DesignFileLock::poll);
  connect(&m_poll, &QTimer::timeout, this, &DesignFileLock::poll);
}

DesignFileLock::~DesignFileLock() { release(); }

void DesignFileLock::take(const QString& given, const QString& session, const QString& name, bool takeOver) {
  // The file itself, so that its owner file is found again when the design
  // is gone for a moment, and by whatever name it was opened.
  const QString canonical = QFileInfo(given).canonicalFilePath();
  const QString design = canonical.isEmpty() ? given : canonical;
  if (design != m_design) {
    release();
  }
  ++m_generation;
  m_before = m_state == State::Other ? m_other : DesignOwner();
  m_wasOurs = false;
  m_takeOverFailed = false;
  m_unread = false;
  m_design = design;
  m_mine = ownerHere(session, name);
  m_active = m_mine.active;
  m_state = State::Taking;
  m_asking = true;
  m_askAgain = false;
  qDebug().noquote() << QStringLiteral("Design lock: taking %1%2")
                            .arg(logname::file(QFileInfo(design).fileName()),
                                 takeOver ? QStringLiteral(" over") : QString());
  FileWorker::locks().run(
      this,
      [design, mine = m_mine, takeOver, retryMs = retryMilliseconds()] {
        // Held from here on as far as this process's other windows can
        // tell; let go again when it was not taken.
        holdSession(mine.session, true);
        const OwnerAnswer answer = takeOwner(design, mine, takeOver, kTries, retryMs);
        if (answer.kind != OwnerAnswer::Kind::Ours) {
          holdSession(mine.session, false);
        }
        return answer;
      },
      [this, generation = m_generation](const OwnerAnswer& answer) {
        if (generation == m_generation) {
          m_asking = false;
          answered(answer);
        }
      });
}

void DesignFileLock::release() {
  ++m_generation;
  m_poll.stop();
  m_watcher->setFiles({});
  m_asking = false;
  m_askAgain = false;
  const State before = std::exchange(m_state, State::None);
  // Failed too: the worker may have taken it on its last try.
  if (before == State::Ours || before == State::Taking || before == State::Failed) {
    qDebug().noquote() << QStringLiteral("Design lock: releasing %1")
                              .arg(logname::file(QFileInfo(m_design).fileName()));
    FileWorker::locks().run([design = m_design, session = m_mine.session] {
      releaseOwner(design, session);
      holdSession(session, false);
    });
  }
  m_design.clear();
  m_other = DesignOwner();
  m_before = DesignOwner();
  m_wasOurs = false;
  m_takeOverFailed = false;
  m_unread = false;
}

bool DesignFileLock::confirm() {
  if (m_state == State::Other) {
    return false; // the window may not have turned read-only yet
  }
  if (m_state != State::Ours && m_state != State::Failed) {
    return true;
  }
  const OwnerAnswer answer = lookAtOwner(m_design, m_mine);
  if (answer.kind != OwnerAnswer::Kind::Other) {
    return true;
  }
  m_other = answer.owner;
  enter(State::Other);
  return false;
}

void DesignFileLock::poll() {
  if (m_state == State::None || m_state == State::Taking) {
    return;
  }
  if (m_asking) {
    m_askAgain = true; // what changed may be later than what is being read
    return;
  }
  m_asking = true;
  const bool ours = m_state == State::Ours;
  const bool again = m_state == State::Failed;
  DesignOwner mine = m_mine;
  // What the user did since the last write, now and then (the file keeps
  // whole seconds).
  const bool tell = ours && mine.active.secsTo(m_active) >= 1 &&
                    mine.active.msecsTo(QDateTime::currentDateTimeUtc()) >= m_milliseconds(kTellSeconds);
  if (tell) {
    mine.active = m_active;
  }
  FileWorker::locks().run(
      this,
      [design = m_design, mine, ours, again, tell, retryMs = retryMilliseconds()] {
        if (ours) {
          return keepOwner(design, mine, tell, kTries, retryMs);
        }
        if (!again) {
          return lookAtOwner(design, mine);
        }
        // Once, not to hold the other windows' locks up.
        holdSession(mine.session, true);
        const OwnerAnswer answer = takeOwner(design, mine, false);
        if (answer.kind != OwnerAnswer::Kind::Ours) {
          holdSession(mine.session, false);
        }
        return answer;
      },
      [this, generation = m_generation](const OwnerAnswer& answer) {
        if (generation != m_generation) {
          return;
        }
        m_asking = false;
        answered(answer);
        if (std::exchange(m_askAgain, false)) {
          poll();
        }
      });
}

void DesignFileLock::answered(const OwnerAnswer& answer) {
  const State before = m_state;
  const QString name = QFileInfo(m_design).fileName();
  switch (answer.kind) {
  case OwnerAnswer::Kind::Ours:
    m_mine = answer.owner;
    m_wasOurs = true;
    if (before != State::Ours) {
      qInfo().noquote() << QStringLiteral("Design lock taken: %1").arg(logname::file(name));
      enter(State::Ours);
      emit changed(before);
    }
    return;
  case OwnerAnswer::Kind::Other: {
    const bool news = before != State::Other || m_other.session != answer.owner.session ||
                      m_other.active != answer.owner.active;
    m_other = answer.owner;
    if (before != State::Other) {
      enter(State::Other);
    }
    if (news) {
      emit changed(before);
    }
    return;
  }
  case OwnerAnswer::Kind::Free:
    if (before == State::Other) {
      qInfo().noquote() << QStringLiteral("Design lock: nobody holds %1 now").arg(logname::file(name));
      m_other = DesignOwner();
      enter(State::Free);
      emit changed(before);
    }
    return;
  case OwnerAnswer::Kind::Failed:
    // Held or someone else's: as it was, read again at the next poll.
    if (before == State::Taking && (answer.owner.isValid() || m_before.isValid())) {
      // A take-over that could not be written: the other one does not know
      // of it and still edits.
      m_other = answer.owner.isValid() ? answer.owner : m_before;
      m_takeOverFailed = true;
      qInfo().noquote() << QStringLiteral("Design lock: %1 not taken over (%2)")
                               .arg(logname::file(name), logname::text(answer.error));
      enter(State::Other);
      emit changed(before);
    } else if (before == State::Taking) {
      m_unread = answer.unread;
      qInfo().noquote() << QStringLiteral("Design lock: %1 is edited without one (%2)")
                               .arg(logname::file(name), logname::text(answer.error));
      enter(State::Failed);
      emit changed(before);
    } else {
      qDebug().noquote() << QStringLiteral("Design lock: not read: %1").arg(logname::text(answer.error));
    }
    return;
  }
}

void DesignFileLock::enter(State state) {
  // Answers to what was asked in the state before are dropped.
  ++m_generation;
  m_asking = false;
  if (m_state == State::Ours && state != State::Ours) {
    holdSession(m_mine.session, false);
  }
  m_state = state;
  m_watcher->setFiles({ownerFilePath(m_design)});
  m_poll.start(m_milliseconds(state == State::Failed ? kFailedSeconds : kPollSeconds));
}

int DesignFileLock::retryMilliseconds() const { return m_milliseconds(kOwnerRetryMs / 1000.0); }

} // namespace mitcad
