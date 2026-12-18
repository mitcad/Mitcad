// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QDateTime>
#include <QObject>
#include <QString>
#include <QTimer>
#include <QtGlobal>

#include "DesignOwner.hpp"

namespace mitcad {

class LinkWatcher;

// The lock of the window's design outside projects (mitcad#5170): its owner
// file (DesignOwner.hpp) taken when the design opens for editing, kept
// while it is open and removed when it goes. LockController decides when
// and shows what comes of it (its read-only mode, banner and dialogs).
//
// The file is read and written on a thread of its own (FileWorker.hpp), so
// that a slow network folder does not hold the window up: the design is
// editable while its owner file is read. Another MitCad's take-over, or a
// holder that lets go, is seen at once where the folder tells of changes,
// else (a network folder) within the interval kPollSeconds.
class DesignFileLock : public QObject {
  Q_OBJECT

public:
  enum class State {
    None,    // no design, or none that is locked so
    Taking,  // its owner file is being read and written: editable
    Ours,    // held by this window
    Other,   // someone else edits it
    Free,    // someone else did, and let it go
    Failed,  // its owner file cannot be written: edited without a lock;
             // tried again now and then
  };
  Q_ENUM(State)

  // `milliseconds` of a number of seconds (LockController's, which the UI
  // tests speed up).
  explicit DesignFileLock(std::function<int(double)> milliseconds, QObject* parent = nullptr);
  ~DesignFileLock() override;

  // Takes `design` for the window `session`, known to others as `name`.
  void take(const QString& design, const QString& session, const QString& name, bool takeOver);
  // Lets it go: the owner file removed if it is this window's.
  void release();
  // The user did something: told to others with the next writes.
  void activity(const QDateTime& time) { m_active = time; }
  // Before a save, the owner file read now: false when someone else has
  // the design (State::Other, no signal).
  bool confirm();

  State state() const { return m_state; }
  bool active() const { return m_state != State::None; }
  // This window's part, and who else has it (State::Other).
  const DesignOwner& mine() const { return m_mine; }
  const DesignOwner& other() const { return m_other; }
  // This window held the design since it was last taken (State::Other:
  // someone took it over, not had it already).
  bool wasOurs() const { return m_wasOurs; }
  // State::Other: a take-over just failed, the owner file could not be
  // written. State::Failed: it is there and cannot be read, so someone may
  // be editing the design.
  bool takeOverFailed() const { return m_takeOverFailed; }
  bool unread() const { return m_unread; }

signals:
  // take() ended, or what was held changed: `before` is the state it was
  // in. Also from Other to Other, when the owner tells something new.
  void changed(mitcad::DesignFileLock::State before);

private:
  void poll();
  void answered(const OwnerAnswer& answer);
  void enter(State state);
  // The wait between the owner file's reads or writes that failed, on this
  // lock's clock (kOwnerRetryMs at the app's own speed).
  int retryMilliseconds() const;

  std::function<int(double)> m_milliseconds;
  State m_state = State::None;
  QString m_design;
  DesignOwner m_mine;
  DesignOwner m_other;
  bool m_wasOurs = false;
  bool m_takeOverFailed = false;
  bool m_unread = false;
  DesignOwner m_before; // who had it when it is taken over
  QDateTime m_active;  // the user's last action
  QTimer m_poll;
  LinkWatcher* m_watcher = nullptr; // of the owner file
  bool m_asking = false;            // an answer of the worker is to come
  bool m_askAgain = false;
  quint64 m_generation = 0; // an answer to an earlier state is dropped
};

} // namespace mitcad
