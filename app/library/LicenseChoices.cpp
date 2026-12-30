// SPDX-License-Identifier: MIT
#include "LicenseChoices.hpp"

namespace mitcad {

QString noLicense() { return QStringLiteral(":none"); }

QStringList licenseChoices(const QStringList& known, const QStringList& found, const QString& chosen) {
  QStringList others;
  for (const QString& license : found + QStringList{chosen}) {
    if (!license.isEmpty() && license != noLicense() && !known.contains(license, Qt::CaseInsensitive) &&
        !others.contains(license, Qt::CaseInsensitive)) {
      others << license;
    }
  }
  others.sort(Qt::CaseInsensitive);
  return QStringList{QString()} + known + others + QStringList{noLicense()};
}

bool licenseShows(const QString& chosen, const QString& license) {
  if (chosen.isEmpty()) {
    return true;
  }
  return chosen == noLicense() ? license.isEmpty() : license.compare(chosen, Qt::CaseInsensitive) == 0;
}

} // namespace mitcad
