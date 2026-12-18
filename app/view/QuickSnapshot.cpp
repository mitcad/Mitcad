// SPDX-License-Identifier: MIT
#include "view/QuickSnapshot.hpp"

#include <QCoreApplication>

#include "framework/NumberedFileName.hpp"

namespace mitcad {

namespace {
const char* const kFormatKey = "view/quick_snapshot_format";
}

QString quickSnapshotFormat(QSettings& settings) {
  return settings.value(QLatin1String(kFormatKey)).toString() == QLatin1String("jpeg") ? QStringLiteral("jpeg")
                                                                                       : QStringLiteral("png");
}

QString quickSnapshotFormat() {
  QSettings settings;
  return quickSnapshotFormat(settings);
}

void setQuickSnapshotFormat(QSettings& settings, const QString& format) {
  settings.setValue(QLatin1String(kFormatKey),
                    format == QLatin1String("jpeg") ? QStringLiteral("jpeg") : QStringLiteral("png"));
}

void setQuickSnapshotFormat(const QString& format) {
  QSettings settings;
  setQuickSnapshotFormat(settings, format);
  settings.sync();
}

QString quickSnapshotExtension(const QString& format) {
  return format == QLatin1String("jpeg") ? QStringLiteral("jpg") : QStringLiteral("png");
}

QString quickSnapshotPath(const QString& folder, const QString& designName, const QString& format) {
  const QString name = designName.trimmed().isEmpty()
                           ? QCoreApplication::translate("mitcad::ViewController", "Snapshot")
                           : designName.trimmed();
  return nextNumberedFile(folder, name, QStringLiteral("_"), quickSnapshotExtension(format));
}

} // namespace mitcad
