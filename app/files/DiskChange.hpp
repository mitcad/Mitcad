// SPDX-License-Identifier: MIT
#pragma once

// The open design's file compared with what the window knows of it
// (mitcad#5170): the digest it was opened or last saved with
// (AutosaveManager::baseDigest). No window and no thread of its own: Save
// asks on the UI thread, the watch of the file (DesignFileWatch.hpp) on a
// worker's.

#include <functional>
#include <optional>

#include <QCryptographicHash>
#include <QString>
#include <QtGlobal>

#include "OpenToRead.hpp"

namespace mitcad {

// What a file on the disk is to a digest (fileDigest).
enum class DiskState {
  AsKnown,     // the same content
  Missing,     // no such file: nothing to write over
  Changed,     // another content
  NotCompared, // it could not be read, or there is no digest to compare with
};

// What it is, and the digest of what it holds now ("" when not read).
struct DiskLook {
  DiskState state = DiskState::NotCompared;
  QString digest;
  // The SHA-256 of the same bytes in hex digits, by which MitCad Cloud
  // knows a version ("" when not asked for or not read).
  QString sha256 = {};
};
DiskLook lookAtDisk(const QString& path, const QString& digest, bool withSha256 = false);
inline DiskState diskStateOf(const QString& path, const QString& digest) { return lookAtDisk(path, digest).state; }

// What the user agreed to write over while a save asks. The question is
// open for as long as they like, and the other program may save again
// meanwhile: Overwrite is for the content that was asked about.
class OverwriteConsent {
public:
  // Whether a file that looks like this may be written over unasked.
  bool covers(const DiskLook& now) const;
  // Overwrite was chosen for a file that looked like this.
  void give(const DiskLook& asked) { m_given = asked; }

  // What the save goes over: the file as it was last looked at before the
  // write, known or agreed to (mitcad#6895). A missing file has no content
  // of its own: the SHA-256 is then that of what the user agreed to
  // overwrite before it went, else `known`, that of what the window opened
  // or last saved, so that a newer version an update puts there before the
  // write is not taken for the save's own (mitcad#7035).
  void goesOver(const DiskLook& look, const QString& known);
  const DiskLook& over() const { return m_over; }

private:
  std::optional<DiskLook> m_given;
  DiskLook m_over;
};

// openToRead(file) is in OpenToRead.hpp (included above).

// The file's digest, read piece by piece; none when it cannot be read or
// `canceled` says to stop (asked between the pieces). `also` gets the same
// bytes.
std::optional<QString> digestOfFile(const QString& path, const std::function<bool()>& canceled = {},
                                    QCryptographicHash* also = nullptr);

// What tells a file that was not touched since from one that may have been,
// without reading it: its size and time. Invalid: no such file.
struct FileStamp {
  qint64 size = -1;
  qint64 modified = 0; // ms since the epoch

  bool isValid() const { return size >= 0; }
  bool operator==(const FileStamp& other) const { return size == other.size && modified == other.modified; }
  bool operator!=(const FileStamp& other) const { return !(*this == other); }
};
FileStamp stampOfFile(const QString& path);

// Which changes of the file were told about: each content once. One that
// was told about and then came back as known can be told about again.
class ToldChanges {
public:
  // The file holds `disk` now, the window knows `base`: whether to tell.
  bool tell(const QString& disk, const QString& base);
  // The content is known to the user already (the recovery dialog said it).
  void know(const QString& disk) { m_told = disk; }
  void reset() { m_told.clear(); }

private:
  QString m_told;
};

} // namespace mitcad
