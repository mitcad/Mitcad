// SPDX-License-Identifier: MIT
#pragma once

// The chat's history files (mitcad#947): one JSON Lines file per design in
// a folder of the user's data (chatDataDirectory()), named by a digest of
// the design's path, so that no path shows in the file names. The lines'
// format is the chat logic's (core/mcp/src/chat/history.rs); this keeps
// the files: appends, reads the end of one, moves it with its design and
// removes them. Only the user can read them. Plain Qt Core.
//
// A design's identity for its history (mitcad#3206): the index file
// (index.json in the same folder, only the user's) records, for each
// history, its design's path and the digest of the design file as MitCad
// last opened or saved it. A design opened with no history at its path
// (moved or renamed outside MitCad, or a copy) is matched by that digest
// (find, the chat logic's history_match deciding): the history moves when
// its recorded file is verifiably gone, a copy gets a copy of it with a
// session of its own, and an unreachable or ambiguous place leaves every
// history as it is until the user attaches one (moveKey, detach). The
// transcripts never leave this folder; the design file is not changed.

#include <functional>

#include <QByteArray>
#include <QDateTime>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

namespace mitcad::agent {

class ChatHistoryStore {
public:
  // The most of a file's end read: the newest entries.
  static constexpr qint64 kReadLimit = 4LL * 1024 * 1024;

  // A history file and what the index knows of it (mitcad#3206).
  struct Record {
    QString key;
    QString path;      // its design's path when recorded; empty: not known (an older history)
    QString digest;    // designDigest of that file when recorded
    QString time;      // when recorded (ISO 8601, UTC); empty: not recorded
    bool detached = false; // set aside by Attach Conversation: no design's
    QDateTime written;     // the history file's last change
  };

  // What find did for a design with no history at its path.
  struct Found {
    enum class Action { None, Moved, Copied, Ask };
    Action action = Action::None;
    QString key;       // moved or copied from
    QString formerPath; // that history's recorded design path
    QStringList keys;  // Ask: the candidates, newest first
  };

  explicit ChatHistoryStore(QString directory);

  // A design's key: the SHA-256 of its absolute, cleaned path (letter case
  // ignored on Windows), in hex.
  static QString keyFor(const QString& designPath);
  QString fileFor(const QString& designPath) const;
  QString fileForKey(const QString& key) const;
  const QString& directory() const { return m_directory; }

  // The end of the design's file, whole lines, at most `limit` bytes;
  // empty without one.
  QByteArray read(const QString& designPath, qint64 limit = kReadLimit) const;
  QByteArray readKey(const QString& key, qint64 limit = kReadLimit) const;
  bool append(const QString& designPath, const QByteArray& lines) const;
  // Replace only the history the caller read, leaving it intact on failure.
  bool replace(const QString& designPath, const QByteArray& previous, const QByteArray& lines) const;
  // The design has a history file that is not empty.
  bool hasHistory(const QString& designPath) const;
  // The design was saved under another path (Save As, renamed): its
  // history goes with it, after what the new path already had; its index
  // record too.
  bool move(const QString& fromPath, const QString& toPath) const;
  // A history by its key onto a design's path, after what that path
  // already had; the record follows with the new path.
  bool moveKey(const QString& key, const QString& toPath) const;
  // A copy of the history of `fromPath` for the design at `toPath`, with
  // `lines` after it (the chat's notice that starts a new session).
  bool copy(const QString& fromPath, const QString& toPath, const QByteArray& lines) const;
  // The design's history set aside under a key of its own, recorded as
  // detached (Attach Conversation lists it); the new key, empty when it
  // could not be moved or there was none.
  QString detach(const QString& designPath) const;
  bool clear(const QString& designPath) const;
  // Every design's history, and the index.
  bool clearAll() const;

  // The index (mitcad#3206). `record`: the design's path and its file's
  // digest for its history (no detached mark); nothing without a digest.
  bool record(const QString& designPath, const QString& digest) const;
  // Every history file with what the index knows of it, the newest first.
  QList<Record> histories() const;

  // The SHA-256 of a design file's bytes in hex; empty when it cannot be
  // read.
  static QString designDigest(const QString& designPath);
  // A recorded path's state for the design `digest` opened at `openPath`,
  // as history_match reads it: "gone", "alias", "same", "changed" or
  // "unreachable" (core/mcp/src/chat/history_match.rs).
  static QString placeState(const QString& recordedPath, const QString& digest, const QString& openPath);
  // The folder of a file that is not there can be read, so that its
  // absence is verified: the folder itself, or the nearest one above it
  // that is there when that one is neither a root, a folder that holds
  // removable or network volumes, nor empty (a mount point with nothing
  // mounted).
  static bool reachableFolder(const QString& folder);

  // For a design opened at `designPath` (file digest `digest`) with no
  // history there: the histories recorded with that digest elsewhere, their
  // places' states, and the decision of `decide` (the candidates as
  // history_match takes them → its answer) carried out: Moved, Copied (with
  // `copyLines` after the copy) or Ask (nothing changed).
  Found find(const QString& designPath, const QString& digest,
             const std::function<QJsonObject(const QJsonArray& candidates)>& decide,
             const QByteArray& copyLines) const;

private:
  QJsonObject readIndex() const;
  bool writeIndex(const QJsonObject& index) const;
  // The index's entry of `key` moved to `toKey` with its path set to
  // `toPath` (dropped when `toPath` is empty).
  bool moveRecord(const QString& key, const QString& toKey, const QString& toPath) const;
  bool appendKey(const QString& key, const QByteArray& lines) const;

  QString m_directory;
};

} // namespace mitcad::agent
