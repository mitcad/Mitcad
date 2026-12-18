// SPDX-License-Identifier: MIT
#include "DiskChange.hpp"

#include <filesystem>
#include <system_error>

#include <QByteArray>
#include <QDateTime>
#include <QFile>
#include <QFileInfo>

#include "Autosave.hpp"

#ifdef Q_OS_WIN
#include <QDir>

#include <cstdint>

#include <fcntl.h>
#include <io.h>
#include <windows.h>
#endif

namespace mitcad {
namespace {

constexpr qint64 kPiece = 1024 * 1024;

} // namespace

bool openToRead(QFile& file) {
#ifdef Q_OS_WIN
  const QString native = QDir::toNativeSeparators(file.fileName());
  HANDLE handle = CreateFileW(reinterpret_cast<const wchar_t*>(native.utf16()), GENERIC_READ,
                              FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, nullptr, OPEN_EXISTING,
                              FILE_ATTRIBUTE_NORMAL, nullptr);
  if (handle != INVALID_HANDLE_VALUE) {
    const int descriptor = _open_osfhandle(reinterpret_cast<std::intptr_t>(handle), _O_RDONLY | _O_BINARY);
    if (descriptor < 0) {
      CloseHandle(handle);
    } else if (file.open(descriptor, QIODevice::ReadOnly, QFileDevice::AutoCloseHandle)) {
      return true;
    } else {
      _close(descriptor);
    }
  }
  // As Qt opens it (a path too long for the above), or why it cannot be.
#endif
  return file.open(QIODevice::ReadOnly);
}

std::optional<QString> digestOfFile(const QString& path, const std::function<bool()>& canceled) {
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
  } while (!piece.isEmpty());
  if (file.error() != QFileDevice::NoError) {
    return std::nullopt;
  }
  return digester.digest();
}

DiskLook lookAtDisk(const QString& path, const QString& digest) {
  if (const std::optional<QString> disk = digestOfFile(path)) {
    const DiskState state = digest.isEmpty() ? DiskState::NotCompared
                            : *disk == digest ? DiskState::AsKnown
                                              : DiskState::Changed;
    return {state, *disk};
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
