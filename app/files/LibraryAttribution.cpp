// SPDX-License-Identifier: MIT
#include "LibraryAttribution.hpp"

#include <QRegularExpression>
#include <QStringList>
#include <QUrl>

namespace mitcad {

QString libraryAttributionAddress(const QString& homepage, const QString& url) {
  const QString page = homepage.trimmed();
  if (!page.isEmpty()) {
    return page;
  }
  const QString address = url.trimmed();
  if (address.isEmpty()) {
    return QString();
  }
  // git's short form of an ssh address: user@host:path (not a Windows
  // drive's C:/ or C:\, which has no @ before it).
  static const QRegularExpression scp(QStringLiteral("^[A-Za-z0-9._-]+@[A-Za-z0-9.-]+:.+"));
  if (scp.match(address).hasMatch()) {
    return address;
  }
  const QUrl parsed(address, QUrl::StrictMode);
  static const QStringList remote{QStringLiteral("https"), QStringLiteral("http"), QStringLiteral("ssh"),
                                  QStringLiteral("git")};
  if (parsed.isValid() && remote.contains(parsed.scheme().toLower()) && !parsed.host().isEmpty()) {
    return address;
  }
  return QString(); // a folder on this computer
}

} // namespace mitcad
