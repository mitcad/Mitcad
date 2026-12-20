// SPDX-License-Identifier: MIT
#include "OpenToRead.hpp"

#include <QFile>
#include <QtGlobal>

#ifdef Q_OS_WIN
#include <QDir>
#include <QString>

#include <cstdint>

#include <fcntl.h>
#include <io.h>
#include <windows.h>
#endif

namespace mitcad {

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

} // namespace mitcad
