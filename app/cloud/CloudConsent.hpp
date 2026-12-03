// SPDX-License-Identifier: MIT
#pragma once

// MitCad Cloud is off until the person turns it on (mitcad#2322, owner
// 23.11.2026): while it is off the app never contacts the service: no
// sign-in kept is resumed, no report goes there and no cloud command is
// offered. Turning it on (the start page's card, Send Feedback's strip,
// Preferences › MitCad Cloud) is the acceptance of the service's Terms of
// Service: no tick box and no second confirmation; the terms' version and
// the date are kept.
//
// Turning it on is the one step that connects (owner 23.11.2026): the
// sign-in, or the app's own identity registered from Send Feedback; the
// window's CloudController does it (signIn() while off,
// registerInstallation()) and calls setCloudEnabled(true) once it
// succeeds, so "on" means "connected". Signing out turns it off, and so
// does a sign-in the service ends. Callers that turn it on should go
// through the controller rather than call setCloudEnabled(true) alone.
//
// Preferences: cloud/enabled (bool, default false), cloud/termsVersion
// (the version accepted, kCloudTermsVersion), cloud/termsAccepted (the
// date, ISO 8601).
//
// Test hook (environment): MITCAD_TEST_CLOUD_ENABLED=1 turns it on for the
// run without writing the preference, =0 off (the UI tests of the cloud
// journeys, which start with a fresh preference file).
//
// MitCad Cloud can be hidden on a computer (mitcad#2988): available by
// default (mitcad#3094, owner 3.12.2026), the preference cloud/available
// (bool, default true, read at the start; set to false in the settings
// file) hides it, and for one run the environment MITCAD_CLOUD_AVAILABLE=0
// hides it and =1 shows it, whatever the preference says. A run with
// MITCAD_TEST_CLOUD_ENABLED set (0 or 1: a UI test of the cloud) has it
// available unless MITCAD_CLOUD_AVAILABLE=0. Being available is not the
// person's consent: cloud/enabled stays off until turned on. Not available,
// cloudEnabled() is false whatever cloud/enabled says (so nothing reaches
// the service), no cloud.* command is offered, Turn on MitCad Cloud…
// neither, and nothing offers to turn it on: no start page card, no
// strip in Send Feedback, no MitCad Cloud or Links page in Preferences, no
// account indicator, no Library Manager or Submit to Community Library,
// no Publish in Publish to Library.

#include <QDate>
#include <QObject>
#include <QString>

class QSettings;

namespace mitcad {

// The version of the service's Terms of Service the card accepts: the
// terms' effective date (legal/terms-of-service.md of mitcad-cloud).
inline constexpr const char* kCloudTermsVersion = "2026-11-23";

// Whether MitCad Cloud is available on this computer (mitcad#2988; by
// default since mitcad#3094): read once for the run (from QSettings and the environment).
bool cloudAvailable();
// From these settings (the unit tests); the environment too.
bool cloudAvailableIn(const QSettings& settings);

// Whether MitCad Cloud is on for this computer; never while it is not
// available.
bool cloudEnabled();
// From these settings (the unit tests); the test hook too.
bool cloudEnabledIn(const QSettings& settings);

// Turns it on (and records the terms' version and today's date) or off.
// Emits CloudConsent::enabledChanged when it changes.
void setCloudEnabled(bool on);
void setCloudEnabledIn(QSettings& settings, bool on, const QDate& today);

// When the terms were accepted (null when never) and which version.
QDate cloudTermsAccepted();
QString cloudTermsVersion();

// The service's pages of its Terms of Service and its Privacy Notice.
QString cloudTermsUrl(const QString& service);
QString cloudPrivacyUrl(const QString& service);

// Existing users of the cloud's test builds keep it on (mitcad#2322): on
// the first start with this code, when cloud/enabled has never been
// written and a sign-in or the app's own key exists, it is set on. Called
// once the keychain's answer is known; true when it turned the cloud on.
bool migrateCloudEnabled(QSettings& settings, bool hasKeptSignIn, const QDate& today);
// Whether cloud/enabled has been written (on or off): the keychain is
// asked for the migration only while it has not (CloudController; once
// the keychain has answered that nothing is kept, it is written off).
bool cloudEnabledWritten(const QSettings& settings);

// Whether the window offers a cloud.* command (shows it in the menus and
// the ribbon, enables it in the command search): Turn on MitCad Cloud…
// only while off; Sign In… only while on and no account is signed in (the
// app's own identity from Send Without an Account is not an account,
// mitcad#2334); every other one, Sign Out included, whenever on. None at
// all while MitCad Cloud is not available (`available`, mitcad#2988); the
// three-argument form asks cloudAvailable().
bool cloudCommandOffered(const QString& id, bool available, bool on, bool signedIn);
bool cloudCommandOffered(const QString& id, bool on, bool signedIn);

// The notifier: one object for the application, so that the start page,
// Send Feedback, Preferences and the cloud's controller follow a change
// made in any of them.
class CloudConsent : public QObject {
  Q_OBJECT
public:
  static CloudConsent& instance();

signals:
  void enabledChanged(bool on);

private:
  CloudConsent() = default;
};

} // namespace mitcad
