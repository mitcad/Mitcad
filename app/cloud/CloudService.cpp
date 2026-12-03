// SPDX-License-Identifier: MIT
#include "CloudService.hpp"

#include <QCoreApplication>
#include <QUrl>

namespace mitcad {
namespace {

// The file's texts in the context CloudService (lupdate records them).
struct Text {
  Q_DECLARE_TR_FUNCTIONS(CloudService)
};

QString withoutTrailingSlashes(QString address) {
  address = address.trimmed();
  while (address.endsWith(QLatin1Char('/'))) {
    address.chop(1);
  }
  return address;
}

} // namespace

QString cloudDefaultService() { return QStringLiteral("https://cloud.mitcad.org"); }

QString cloudServiceAddressFrom(const QString& option, const QString& environment, const QString& preference) {
  for (const QString& given : {option, environment, preference}) {
    const QString address = withoutTrailingSlashes(given);
    if (!address.isEmpty()) {
      return address;
    }
  }
  return cloudDefaultService();
}

bool cloudServiceIsDefault(const QString& service) {
  const QUrl given(withoutTrailingSlashes(service));
  const QUrl standard(cloudDefaultService());
  // QUrl keeps the scheme and the host in lower case.
  return given.scheme() == standard.scheme() && given.host() == standard.host() && given.port() == standard.port() &&
         given.path().isEmpty() && given.userInfo().isEmpty();
}

QString cloudServiceNote(const QString& service) {
  return cloudServiceIsDefault(service) ? QString() : Text::tr("MitCad Cloud: %1").arg(withoutTrailingSlashes(service));
}

QString cloudKeychainEntry(const QString& service, CloudSecret secret) {
  const QString address = withoutTrailingSlashes(service);
  switch (secret) {
  case CloudSecret::RefreshToken:
    // As the sign-in kept it before the app's own key existed.
    return address;
  case CloudSecret::InstallationKey:
    return address + QStringLiteral(" installation key");
  }
  return address;
}

} // namespace mitcad
