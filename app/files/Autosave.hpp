// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <memory>
#include <optional>

#include <QByteArray>
#include <QByteArrayView>
#include <QObject>
#include <QString>
#include <QThreadPool>
#include <QTimer>

class QLockFile;
class QJsonObject;

namespace mitcad {

struct GeneralSettings;

// Autosave (P8): a modified document is written now and then to the
// recovery folder (recoveryDirectory(): the user's local application data,
// never a project's folder, so nothing of it reaches a project's version
// control), from where it can be recovered after a crash (P8c).
//
// Every document window has a recovery session with its own UUID, even
// when several windows share a process. The folder holds per session:
//
// - `<id>.lock`: a QLockFile held while the session runs, from its first
//   autosave to its end. A lock whose process is gone (QLockFile checks the
//   process id and the application's name) marks a session that crashed.
// - `<id>.<generation UUID>.mitcad`: an immutable design snapshot (the
//   same format as a saved one), written before publishing its metadata.
// - `<id>.json`: what it is, written last, so that it marks a complete
//   generation: {"format": "mitcad-autosave", "version": 2, "session", "pid",
//   "application", "application_version", "document" (the window's name for
//   it), "path" (the file it was opened from or saved to, or empty),
//   "base_digest" (that file's content as opened or saved, or empty),
//   "saved_at" (UTC, ISO 8601), "revision" (the model's), "project" (the
//   design file's name; the key keeps its old name), "size" and "digest"
//   (the design file's)}.
//   Digests are FNV-1a 64 of the bytes, 16 hex digits (fileDigest).
//
// A document is written only when the model says it is modified and its
// revision is not the one written last, so an unchanged document is not
// written again, and none that is as on disk (saved, or undone back to
// it): its files are removed then, as after Save and when the window takes
// another document. A normal end removes the session's files and its lock;
// the end of the user's session (writeNow, mitcad#5442) writes the document
// at once and leaves its files, its lock removed, for the next start.
// The design file is made on the UI thread when the model is not busy (the
// window's `blocked` says why not; it is tried again a little later), and
// both files are written on a thread of the manager's own. QSaveFile
// atomically publishes the metadata pointer only after its new snapshot
// is complete; the prior snapshot stays until that publication succeeds.
// Recovery also reads version 1's fixed `<id>.mitcad` snapshots.
//
// With each design file the results computed since the last save go to
// the result store (P7d, mitcad#1796): the window's `results` takes them
// from the model with the snapshot (their shapes' bytes, on the UI thread
// while the model is idle) and the manager's thread writes them after the
// design file, so that a design recovered after the program was killed
// opens from the store instead of computing them again (they are written
// at Save and after an open too). `resultsStored` gets what was written,
// on the UI thread.
//
// A session that ended without removing its files left work to recover
// (Recovery.hpp). A document recovered from them is this session's then
// (recovered()): the earlier session's files stay, under the lock this
// session took of them, until this session has written the document, or it
// is saved or replaced.
class AutosaveManager : public QObject {
  Q_OBJECT

public:
  // The window's document as the model tells.
  struct State {
    bool modified = false;
    quint64 revision = 0;
  };
  // What is written.
  struct Snapshot {
    QByteArray design;  // the design file
    QString name;       // the window's name of the document
    QString path;       // the file it was opened from or saved to, or empty
  };

  explicit AutosaveManager(QObject* parent = nullptr);
  // A normal end: waits for a write, removes the session's files and
  // unlocks it.
  ~AutosaveManager() override;
  AutosaveManager(const AutosaveManager&) = delete;
  AutosaveManager& operator=(const AutosaveManager&) = delete;

  // The window answers these on the UI thread when the timer asks. Why the
  // document cannot be written now ("busy": a job computes it), or empty.
  std::function<QString()> blocked;
  std::function<State()> state;
  std::function<Snapshot()> snapshot;
  // Optional: takes the results to store with a snapshot and returns what
  // writes them (on the manager's thread; its answer is the result store's
  // report as JSON), or nothing when there are none.
  std::function<std::function<QByteArray()>()> results;
  // Optional: what writing the results gave (results' answer), on the UI
  // thread.
  std::function<void(const QByteArray&)> resultsStored;

  // Starts, changes or stops the timer (Preferences, General);
  // MITCAD_TEST_AUTOSAVE_SECONDS replaces the minutes for tests.
  void apply(const GeneralSettings& settings);
  // The window has another document (New, Open, Close, an import): what was
  // written of the one before goes.
  void replaced();
  // The document is as on disk now (opened or saved; `digest` is
  // fileDigest of the file's content): what was written of it goes.
  void saved(const QString& digest);
  // Writes the document at the next chance, if it is modified (an imported
  // design that is saved nowhere yet).
  void saveSoon();
  // The window's new document was recovered from the files of an earlier
  // session (P8c), whose lock `lock` holds; `baseDigest` is that session's
  // digest of the document's file. Call after replaced().
  void recovered(const QString& baseDigest, const QString& session, std::unique_ptr<QLockFile> lock);

  // The user's session ends (mitcad#5442, framework/SessionEnd.hpp): the
  // document is written now, on this thread, in the recovery folder's
  // usual format, also with autosave off; nothing when it is as on disk or
  // already written at its revision, and nothing new while `blocked` says
  // why not (what was written last stays). `keep`: the session's files stay
  // after this manager ends (the next start offers them); its lock goes.
  // True when the folder holds the document's latest revision or it is
  // not modified.
  bool writeNow(bool keep);

  // The digest of the document's file as opened or last saved; kept with
  // autosave off too, as Save compares the file with it (mitcad#5170).
  QString baseDigest() const { return m_baseDigest; }
  QString directory() const { return m_directory; }
  QString session() const { return m_session; }

signals:
  // The base digest is another one: the document was opened, saved,
  // recovered or replaced (mitcad#5170: the watch of its file follows).
  void baseChanged();

private:
  void tick();
  void retryLater();
  bool lock();
  void discard();
  // The recovered document's earlier files go: written here, saved or
  // replaced, there is nothing of it left to recover from them.
  void releaseRecovered();
  void written(quint64 generation, quint64 revision, bool ok);
  QString filePath(const char* suffix) const;
  // The metadata of a generation (Autosave.hpp's list, without what
  // publishAutosave adds).
  QJsonObject aboutOf(const Snapshot& taken, quint64 revision) const;

  QString m_directory;
  QString m_session;
  std::unique_ptr<QLockFile> m_lock;
  QTimer m_timer;
  QTimer m_retry;
  // One write at a time, off the UI thread.
  QThreadPool m_pool;
  bool m_applied = false; // settings were applied once
  bool m_enabled = false;
  QString m_baseDigest;
  // What is on disk of this document: the revision last written, and the
  // name it was written as (both empty when nothing is).
  std::optional<quint64> m_written;
  QString m_writtenName;
  bool m_writing = false;
  bool m_haveFiles = false;
  // The session ended (writeNow's keep): the files stay for recovery.
  bool m_keep = false;
  // Counts the documents' turns: a write that comes back for an earlier
  // document does not count for this one.
  quint64 m_generation = 0;
  // The earlier session the document was recovered from, and its lock.
  QString m_recoveredSession;
  std::unique_ptr<QLockFile> m_recoveredLock;
};

// FNV-1a 64 of the bytes as 16 hex digits (the model's digest of linked
// files is the same hash).
QString fileDigest(QByteArrayView data);
// The same of bytes that come in parts (a file read piece by piece).
class FileDigester {
public:
  void add(QByteArrayView data);
  QString digest() const;

private:
  quint64 m_hash = 0xcbf29ce484222325ULL;
};

// The production publication path; a writer can inject failures in tests.
// Metadata always points to a complete immutable snapshot. A failed write
// leaves the previously published generation intact.
using AutosaveWriter = std::function<bool(const QString&, const QByteArray&, QString&)>;
bool publishAutosave(const QString& directory, const QString& session, const QByteArray& data,
                     QJsonObject about, QString& error, const AutosaveWriter& writer = {});
bool validAutosaveDesign(const QString& session, const QString& design, int version);

// Removes a session's files from the recovery folder: its metadata first
// (without it, what is left is no pair to recover), then its design file
// and what an interrupted write left of either; not its lock.
void removeSessionFiles(const QString& directory, const QString& session);

} // namespace mitcad
