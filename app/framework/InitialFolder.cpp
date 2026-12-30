// SPDX-License-Identifier: MIT
#include "framework/InitialFolder.hpp"

#include "framework/DesignTags.hpp"

#include <QFileInfo>
#include <QSettings>

namespace mitcad::initial_folder {
namespace {

constexpr const char* kGroup = "initialFolders";

QString key(const QString& file) {
  return QStringLiteral("%1/%2").arg(QLatin1String(kGroup), designSettingsKey(file));
}

QString kept(const QSettings& settings, const QString& file) {
  return file.isEmpty() ? QString() : settings.value(key(file)).toString();
}

// The folder of a file whose folder the user sees; empty for any other.
QString ownFolder(const DesignPlace& design) {
  return design.file.isEmpty() || !design.local ? QString() : QFileInfo(design.file).absolutePath();
}

// The design's first folder as far as it is known, there or not.
QString originOf(const QSettings& settings, const DesignPlace& design) {
  const QString record = kept(settings, design.file);
  return record.isEmpty() ? ownFolder(design) : record;
}

} // namespace

QString startFolder(const QSettings& settings, const DesignPlace& design) {
  if (design.file.isEmpty() || !design.local) {
    return {};
  }
  const QString origin = originOf(settings, design);
  return QFileInfo(origin).isDir() ? origin : QString();
}

void noteSaved(QSettings& settings, const DesignPlace& previous, const DesignPlace& saved) {
  if (saved.file.isEmpty() ||
      (!previous.file.isEmpty() && designSettingsKey(previous.file) == designSettingsKey(saved.file))) {
    return; // Save: the origin stays as it is
  }
  QString origin = originOf(settings, previous);
  if (origin.isEmpty()) {
    origin = ownFolder(saved);
  }
  if (origin.isEmpty()) {
    forget(settings, saved.file);
  } else {
    settings.setValue(key(saved.file), origin);
  }
}

void noteMoved(QSettings& settings, const QString& from, const QString& to) {
  const QString record = kept(settings, from);
  if (to.isEmpty() || designSettingsKey(from) == designSettingsKey(to)) {
    return;
  }
  if (record.isEmpty()) {
    forget(settings, to);
    return;
  }
  settings.setValue(key(to), record);
  forget(settings, from);
}

void forget(QSettings& settings, const QString& file) {
  if (!file.isEmpty()) {
    settings.remove(key(file));
  }
}

} // namespace mitcad::initial_folder
