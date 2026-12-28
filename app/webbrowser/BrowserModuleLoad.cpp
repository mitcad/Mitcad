// SPDX-License-Identifier: MIT
// Loading the web browser component's module (mitcad#1579): see
// BrowserModuleLoad.hpp.
#include "BrowserModuleLoad.hpp"
#include "BrowserReadAhead.hpp"

#include <string>

#include <QDebug>
#include <QDir>
#include <QElapsedTimer>
#include <QFileInfo>
#include <QLibrary>

#ifdef Q_OS_WIN
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace mitcad {

QLibrary* loadBrowserModuleFile(const QString& path, QString* error) {
  // The engine comes in with the module: its files on their way before the
  // loader asks for them page by page (mitcad#7276).
  browserreadahead::start(QFileInfo(path).absolutePath());
  auto* library = new QLibrary(path);
#ifdef Q_OS_WIN
  const std::wstring folder = QDir::toNativeSeparators(QFileInfo(path).absolutePath()).toStdWString();
  SetDllDirectoryW(folder.c_str());
#endif
  QElapsedTimer clock;
  clock.start();
  const bool loaded = library->load();
  const qint64 loadMs = clock.elapsed();
#ifdef Q_OS_WIN
  SetDllDirectoryW(nullptr);
#endif
  if (!loaded) {
    *error = library->errorString();
    delete library;
    return nullptr;
  }
  qDebug().noquote() << QStringLiteral("Component browser: the module and its engine loaded in %1 ms").arg(loadMs);
  return library;
}

} // namespace mitcad
