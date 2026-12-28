// SPDX-License-Identifier: MIT
#include "DiskChange.hpp"

#include <filesystem>
#include <system_error>

#include <QByteArray>
#include <QDateTime>
#include <QFile>
#include <QFileInfo>

#include "Autosave.hpp"

namespace mitcad {
namespace {

constexpr qint64 kPiece = 1024 * 1024;

} // namespace

// openToRead is in OpenToRead.cpp (mitcad#5703: mitcad-cli reads a
// design's owner file with it too).

std::optional<QString> digestOfFile(const QString& path, const std::function<bool()>& canceled,
                                    QCryptographicHash* also) {
  QFile file(path);
  if (!openToRead(file)) {
    return std::nullopt;
  }
  FileDigester digester;
  QByteArray piece;
  do {
    if (canceled && canceled()) {
      return std::nullopt;
    }
    piece = file.read(kPiece);
    digester.add(piece);
    if (also != nullptr) {
      also->addData(piece);
    }
  } while (!piece.isEmpty());
  if (file.error() != QFileDevice::NoError) {
    return std::nullopt;
  }
  return digester.digest();
}

DiskLook lookAtDisk(const QString& path, const QString& digest, bool withSha256) {
  QCryptographicHash sha256(QCryptographicHash::Sha256);
  if (const std::optional<QString> disk = digestOfFile(path, {}, withSha256 ? &sha256 : nullptr)) {
    const DiskState state = digest.isEmpty() ? DiskState::NotCompared
                            : *disk == digest ? DiskState::AsKnown
                                              : DiskState::Changed;
    return {state, *disk, withSha256 ? QString::fromLatin1(sha256.result().toHex()) : QString()};
  }
  // A file that cannot be opened may be there all the same. Only a missing
  // directory entry can be saved without asking.
  std::error_code error;
  const auto entry = std::filesystem::symlink_status(std::filesystem::u8path(path.toUtf8().toStdString()), error);
  if (entry.type() == std::filesystem::file_type::not_found &&
      (!error || error == std::errc::no_such_file_or_directory)) {
    return {DiskState::Missing, QString()};
  }
  return {DiskState::NotCompared, QString()};
}

bool OverwriteConsent::covers(const DiskLook& now) const {
  if (now.state == DiskState::AsKnown || now.state == DiskState::Missing) {
    return true;
  }
  return m_given && m_given->state == now.state && m_given->digest == now.digest;
}

void OverwriteConsent::goesOver(const DiskLook& look, const QString& known) {
  m_over = look;
  if (look.state == DiskState::Missing) {
    m_over.sha256 = m_given && !m_given->sha256.isEmpty() ? m_given->sha256 : known;
  }
}

FileStamp stampOfFile(const QString& path) {
  const QFileInfo info(path);
  FileStamp stamp;
  if (info.exists()) {
    stamp.size = info.size();
    stamp.modified = info.lastModified().toMSecsSinceEpoch();
  }
  return stamp;
}

bool ToldChanges::tell(const QString& disk, const QString& base) {
  if (disk == base) {
    m_told.clear();
    return false;
  }
  if (disk.isEmpty() || base.isEmpty() || disk == m_told) {
    return false; // nothing to compare, or told already
  }
  m_told = disk;
  return true;
}

} // namespace mitcad
