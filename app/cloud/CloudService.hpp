// SPDX-License-Identifier: MIT
#pragma once

// MitCad Cloud's address in the application (mitcad-cloud#36): which one a
// run uses, how it is shown when it is not the default, and the keychain
// entries kept per address. Plain Qt Core, without the settings or the
// environment, so that the unit tests check the rules themselves
// (tests/cloud_identity.cpp); CloudClient.cpp reads them.
//
// - The order: the command-line option --cloud-service <url>, else
//   MITCAD_CLOUD_SERVICE, else the preference cloud/service, else
//   https://cloud.mitcad.org; the address without trailing slashes (the
//   form the service signs and the key of its sign-ins).
// - Not the default (a test build talking to staging): the address is
//   shown in the cloud dialogs, My Reports and About ("MitCad Cloud:
//   https://cloud-staging.mitcad.org").
// - The keychain (QtKeychain's service "MitCad Cloud") keeps one entry per
//   address and secret: the sign-in's refresh token under the address
//   itself (as before), the app's own key (the installation's identity)
//   under "<address> installation key", so staging's and production's
//   never mix.

#include <QString>

namespace mitcad {

// https://cloud.mitcad.org.
QString cloudDefaultService();

// The address a run uses: the first of `option`, `environment` and
// `preference` that is not blank, else the default; trimmed, without
// trailing slashes.
QString cloudServiceAddressFrom(const QString& option, const QString& environment, const QString& preference);

// Whether `service` is the default address (trailing slashes and case of
// the scheme and host aside).
bool cloudServiceIsDefault(const QString& service);

// "MitCad Cloud: <address>" when `service` is not the default; "" when it
// is.
QString cloudServiceNote(const QString& service);

// The keychain entries of `service`.
enum class CloudSecret { RefreshToken, InstallationKey };
QString cloudKeychainEntry(const QString& service, CloudSecret secret);

} // namespace mitcad
