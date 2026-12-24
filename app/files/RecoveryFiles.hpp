// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <memory>
#include <mutex>
#include <optional>

#include <QByteArray>
#include <QJsonObject>
#include <QString>
#include <QtGlobal>

#include "Autosave.hpp"

class QLockFile;

namespace mitcad {

// The recovery files of one design (Autosave.hpp's lock, snapshot and
// metadata), and the last finished state of it, held for a window that does
// not answer (mitcad#5863).
//
// The files are written from three threads: the autosave's own, the UI
// thread (AutosaveManager::writeNow: a graphics reset, the end of the user's
// session), and the hang watchdog's when the UI thread hangs
// (writeAllHeld). Each write is of a state taken on the UI thread, with a
// ticket that tells their order: an older state never replaces a newer one,
// and nothing is written of a design whose files were removed meanwhile.
//
// The held state is not the document: it is a copy the model shares nothing
// changeable with (the bridge's RecoveryState), taken after a finished
// change. So the write of a hang never reads a document in the middle of a
// change, or one its worker has.
//
// Every function may be called on any thread. None waits for the UI thread
// or for the graphics card.
class RecoveryFiles {
public:
  // A finished state of the design.
  struct Held {
    quint64 revision = 0;
    // Where an open edit puts the timeline marker back, -1 for none: the
    // same revision with another marker is another state.
    int marker = -1;
    QString name;
    QJsonObject about; // the metadata (AutosaveManager::aboutOf)
    // The design file, made when it is written, on the thread that writes.
    std::function<QByteArray()> design;
  };
  // What writeHeld found or did.
  enum class Copy {
    None,    // nothing held and nothing written: the design is as on disk
    Stands,  // the held state was written already, or only a copy is there
    Written, // it is written now
    Failed,  // it could not be; what was written before stays
  };
  // What writeAllHeld gave: the designs with changes, and those of them
  // whose recovery copy holds their last finished state.
  struct Outcome {
    int changed = 0;
    int standing = 0;
    // Every changed design has its copy, and there is one.
    bool offered() const { return changed > 0 && standing == changed; }
  };

  // Made known to writeAllHeld until it goes. `writer`: tests only.
  static std::shared_ptr<RecoveryFiles> make(const QString& directory, const QString& session,
                                             const AutosaveWriter& writer = {});
  ~RecoveryFiles();
  RecoveryFiles(const RecoveryFiles&) = delete;
  RecoveryFiles& operator=(const RecoveryFiles&) = delete;

  // The session's lock file, taken before its first file; false when it
  // cannot be.
  bool lock();
  // Removes the lock file.
  void unlock();

  // The order of the states taken: a state's ticket, on the UI thread as it
  // is taken.
  quint64 ticket();
  void hold(Held held);
  // Whether that state is the one held.
  bool holds(quint64 revision, int marker) const;
  // The held state goes, the files stay.
  void release();
  // The design is as on disk, or another one: the held state and the files
  // go, and a write under way for them writes nothing. The name they were
  // written as, or nothing when there were none.
  std::optional<QString> remove();

  // Writes a state taken with `ticket`; true also when a newer one stands.
  bool publish(quint64 ticket, quint64 revision, const QString& name, const QByteArray& design,
               const QJsonObject& about, QString& error);
  // The revision written last, or nothing.
  std::optional<quint64> publishedRevision() const;
  QString publishedName() const;

  // Writes the held state unless it is written already.
  Copy writeHeld();
  // Whether what is held is written (also when nothing is held).
  bool current() const;
  // The held states of every design of the process.
  static Outcome writeAllHeld();

private:
  RecoveryFiles(QString directory, QString session, AutosaveWriter writer);
  // Under m_fileMutex.
  bool takeLock();
  // Under m_mutex, with a state held: it is written, or a newer one is (the
  // autosave writes a document whose command is open, which holds none).
  bool heldStands() const;

  const QString m_directory;
  const QString m_session;
  const AutosaveWriter m_writer;
  // Held while the files are written or removed; taken before m_mutex. So
  // the UI thread that holds a state does not wait for the disk.
  std::mutex m_fileMutex;
  std::unique_ptr<QLockFile> m_lock;
  bool m_haveFiles = false;
  // The members below, for a moment only.
  mutable std::mutex m_mutex;
  quint64 m_ticket = 0;
  std::optional<Held> m_held;
  quint64 m_heldTicket = 0;
  // States up to this ticket are of files removed since.
  quint64 m_removedTicket = 0;
  // What is on disk.
  std::optional<quint64> m_published;
  quint64 m_publishedTicket = 0;
  QString m_publishedName;
};

} // namespace mitcad
