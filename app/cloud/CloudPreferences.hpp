// SPDX-License-Identifier: MIT
#pragma once

// The MitCad Cloud page of Preferences (mitcad#2322): Connect to MitCad
// Cloud (CloudConsent's preference), and under it the account (or Not
// signed in with Sign In…, only while it is on), the service's address
// (and its note when it is not the default) and the terms: when they were
// accepted, with links to the Terms of Service and the Privacy Notice.
//
// Turning it on is the one step that connects: checking the box starts the
// sign-in in the browser (the window's CloudController::signIn), which
// accepts the terms; no tick box and no second question. A sign-in that
// does not finish leaves it off, and the box follows. Unchecking it signs
// this computer out and turns the cloud off. Both act at once, in the
// dialog and in the Settings window alike; the box follows a change made
// elsewhere (the start page, File › Turn on MitCad Cloud…).
//
// Object names for the UI tests: preferencesCloudEnabled (the box),
// preferencesCloudAccount, preferencesCloudSignIn, preferencesCloudService,
// preferencesCloudTerms. Logs "Preferences: MitCad Cloud on|off".

#include <functional>

#include <QGroupBox>
#include <QString>

class QCheckBox;
class QFormLayout;
class QLabel;
class QPushButton;

namespace mitcad {

class CloudPreferencesBox : public QGroupBox {
  Q_OBJECT

public:
  struct Host {
    // The account signed in for projects ("" none).
    std::function<QString()> account;
    // The connecting sign-in, and signing out (turned off).
    std::function<void()> turnOn;
    std::function<void()> turnOff;
  };

  explicit CloudPreferencesBox(Host host, QWidget* parent = nullptr);

  // The account changed (the window's controller).
  void accountChanged();

signals:
  // Turned on or off here.
  void changed();

private:
  void toggled(bool on);
  void refresh();

  Host m_host;
  QCheckBox* m_enabled = nullptr;
  QFormLayout* m_rows = nullptr;
  QLabel* m_account = nullptr;
  QPushButton* m_signIn = nullptr;
  QWidget* m_accountRow = nullptr;
  QLabel* m_terms = nullptr;
};

} // namespace mitcad
