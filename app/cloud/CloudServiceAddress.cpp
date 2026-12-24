// SPDX-License-Identifier: MIT
// The address of MitCad Cloud this run uses (CloudClient.hpp), apart from
// the rest of CloudClient.cpp, which needs the bridge: plain Qt Core, so
// that the library sources' settings know a Community library's address in
// the unit tests too (mitcad#6099).
#include "CloudClient.hpp"

#include <QSettings>

#include "CloudService.hpp"
#include "framework/TrialIdentity.hpp"

namespace mitcad {
namespace {

// The address given with --cloud-service for this run ("" none).
QString& serviceOption() {
  static QString option;
  return option;
}

} // namespace

void setCloudServiceOption(const QString& address) { serviceOption() = address.trimmed(); }

QString cloudServiceAddress() {
  // A trial's is the one its package names, built in (mitcad#5973): no
  // option, environment or preference sends its sign-in elsewhere.
  if (trialIdentity()) {
    return trialIdentity()->cloudAddress;
  }
  return cloudServiceAddressFrom(serviceOption(), qEnvironmentVariable("MITCAD_CLOUD_SERVICE"),
                                 QSettings().value(QStringLiteral("cloud/service")).toString());
}

} // namespace mitcad
