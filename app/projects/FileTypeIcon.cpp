// SPDX-License-Identifier: MIT
#include "FileTypeIcon.hpp"

#include <QFileIconProvider>
#include <QFileInfo>
#include <QHash>
#include <QSet>
#include <QString>

namespace mitcad {

QIcon fileTypeIcon(const QFileInfo& file) {
  // Types whose files carry an icon of their own.
  static const QSet<QString> own{QStringLiteral("exe"), QStringLiteral("lnk"), QStringLiteral("ico"),
                                 QStringLiteral("url"), QStringLiteral("cur"), QStringLiteral("ani"),
                                 QStringLiteral("msi"), QStringLiteral("scr"), QStringLiteral("desktop"),
                                 QStringLiteral("icns"), QStringLiteral("app")};
  const QString suffix = file.suffix().toLower();
  if (suffix.isEmpty() || own.contains(suffix)) {
    return QFileIconProvider().icon(file);
  }
  static QHash<QString, QIcon> kept;
  const auto found = kept.constFind(suffix);
  if (found != kept.cend()) {
    return found.value();
  }
  const QIcon icon = QFileIconProvider().icon(file);
  kept.insert(suffix, icon);
  return icon;
}

} // namespace mitcad
