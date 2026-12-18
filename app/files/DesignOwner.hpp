// SPDX-License-Identifier: MIT
#pragma once

// The owner file of a design outside projects (mitcad#5170): a hidden file
// beside the design, `.<file name>.mitcad-lock`, that tells another MitCad
// who edits it, as office programs do. Here is what it holds, whether the
// one it names still runs, and reading and writing it; the window's side is
// DesignFileLock.hpp (its timers and threads) and LockController.
//
// The file is JSON:
//
//   {"format": "mitcad-design-lock", "version": 1,
//    "session" (the document window's UUID), "name" (who, for people),
//    "login" (the user's name on the computer), "computer" (its name),
//    "machine" (a hash of its id), "boot" (of this start of it),
//    "pid_space" (Linux: the process ids' namespace), "pid",
//    "pid_started" (the process's start time, so that an id given to
//    another process later is not taken for it), "application_version",
//    "since", "active" (UTC, ISO 8601)}
//
// It is advisory. Every write is whole (a temporary file renamed over it)
// and the last one holds: a MitCad that took the design over wrote its own,
// and the one before finds that and turns read-only. A folder synced
// between computers passes it on only once it syncs, so Save compares the
// design's file itself all the same (DiskChange.hpp).

#include <functional>

#include <QByteArray>
#include <QDateTime>
#include <QString>
#include <QtGlobal>

namespace mitcad {

struct DesignOwner {
  QString session;
  QString name;
  QString login;
  QString computer;
  QString machine;
  QString boot;
  QString pidSpace;
  qint64 pid = 0;
  qint64 pidStarted = 0; // 0: not known
  QString version;
  QDateTime since;  // UTC
  QDateTime active; // UTC

  bool isValid() const { return !session.isEmpty(); }

  QByteArray toJson() const;
  // Invalid when `json` is no owner file. What people are shown of it is
  // cut short and kept on one line.
  static DesignOwner fromJson(const QByteArray& json);
};

// `.<file name>.mitcad-lock` beside the design; of a link to a design,
// beside the file it leads to, so that both names have one owner file.
QString ownerFilePath(const QString& design);

// This process as an owner: the window `session`, known to people as
// `name` (empty: the user's name on the computer).
DesignOwner ownerHere(const QString& session, const QString& name);

// By the computer's id and its name: copies of one disk image share the
// id. A computer that was renamed is another one then, whose lock is asked
// about rather than taken as free.
bool sameComputer(const DesignOwner& a, const DesignOwner& b);
// The same user: by the login on one computer, by the login and the name
// on two.
bool sameUser(const DesignOwner& a, const DesignOwner& b);

// What ownerRuns asks about this computer (tests give their own).
struct OwnerProbe {
  // Whether the process runs (its start time, 0 when not known).
  std::function<bool(qint64 pid, qint64 started)> processRuns;
  // Whether a window of this process holds a design under the session.
  std::function<bool(const QString& session)> sessionHolds;
};
OwnerProbe ownerProbe();

// Whether the owner may still edit the design, as far as this computer can
// tell: false for one of this computer whose process is gone (another
// start of the computer, an ended process, a process id in use by another
// program since) and for a window of this process that let the design go;
// true for another computer's.
bool ownerRuns(const DesignOwner& owner, const DesignOwner& here, const OwnerProbe& probe = ownerProbe());

// The window sessions of this process that hold a design (any thread).
void holdSession(const QString& session, bool holds);

// An answer about the owner file of a design. They read and write the
// folder: on a worker's thread but for a save's check.
struct OwnerAnswer {
  enum class Kind {
    Ours,   // written by this session
    Other,  // someone else edits it: `owner`
    Free,   // nobody does
    Failed, // it cannot be read or written: `error`
  };
  Kind kind = Kind::Free;
  // Other: who; Ours: as written; Failed: who still has it, if anyone.
  DesignOwner owner;
  QString error;
  bool unread = false; // Failed: the file is there and cannot be read
};
// A sync client or a virus scanner may hold the file for a moment: a read
// or write that fails is tried again every `retryMs` (kOwnerRetryMs unless
// the caller's clock runs faster, as the tests' does), `tries` times in all
// (more than one only off the UI thread).
inline constexpr int kOwnerRetryMs = 300;

// What the file says, nothing written (Failed: it cannot be read now).
OwnerAnswer lookAtOwner(const QString& design, const DesignOwner& mine);
// The design taken by `mine` unless another owner runs (`takeOver`: also
// then).
OwnerAnswer takeOwner(const QString& design, const DesignOwner& mine, bool takeOver, int tries = 1,
                      int retryMs = kOwnerRetryMs);
// The design held by `mine`: still so, the file written again when it is
// gone or its `active` is to be told (`tell`); Other when it was taken
// over.
OwnerAnswer keepOwner(const QString& design, const DesignOwner& mine, bool tell, int tries = 1,
                      int retryMs = kOwnerRetryMs);
// The file removed if it is still `session`'s.
void releaseOwner(const QString& design, const QString& session);

} // namespace mitcad
