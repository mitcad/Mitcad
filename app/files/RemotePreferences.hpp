// SPDX-License-Identifier: MIT
#pragma once

// The Cloud page of Preferences (P12 remote, mitcad#89): the git program
// that Cloud projects use (found automatically, or chosen), with the
// version found; the default author of versions, used when git has none;
// the defaults of projects for sending each saved version at once and for
// how often the remote is checked for newer versions and whether its newer
// versions are taken automatically (mitcad#2348); whether live updates
// (MQTT) are allowed, and the broker New Project offers; the known brokers
// (the trust question's answers, LiveBrokers.hpp, with the user signed in
// as): Sign Out removes a broker's credentials from the keychain, Forget its
// answer too, both at once.

#include <QGroupBox>

#include "../framework/AppSettings.hpp"
#include "../framework/BackgroundCheck.hpp"

class QCheckBox;
class QLabel;
class QLineEdit;
class QPushButton;
class QResizeEvent;
class QShowEvent;
class QSpinBox;
class QTreeWidget;

namespace mitcad {

class RemotePreferencesBox : public QGroupBox {
  Q_OBJECT

public:
  explicit RemotePreferencesBox(QWidget* parent = nullptr);

  // The found-git line for git_info_at's JSON answer: the program, its
  // version and git-lfs's, or why there is none (a timeout too).
  static QString foundText(const QString& json);

  // The settings with the box's choices, to save when Preferences is
  // accepted.
  RemoteSettings chosen() const;
  // The default author with the box's choices.
  VersionSettings chosenAuthor() const;

protected:
  void showEvent(QShowEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;

private:
  // Once the layout has settled after a show or a resize (UI tests,
  // mitcad#1394): the known brokers list's height and how far it ends
  // above the bottom of the area its window gives the page.
  void logGeometry();
  // Shows the git program the field names (or the one found) and its
  // version, looked for off the UI thread (mitcad#5518): "Looking…" until
  // the check answers; a newer check's answer wins.
  void detect();
  void showFound(const QString& json);
  // Lists the known brokers (users from this session or the keychain).
  void listBrokers();
  void signOut();
  void forget();

  RemoteSettings m_settings;
  VersionSettings m_author;
  QLineEdit* m_git = nullptr;
  QLabel* m_found = nullptr;
  QLineEdit* m_name = nullptr;
  QLineEdit* m_email = nullptr;
  QSpinBox* m_minutes = nullptr;
  QCheckBox* m_push = nullptr;
  QCheckBox* m_take = nullptr; // Get newer versions automatically (mitcad#2348)
  QCheckBox* m_live = nullptr;
  QLineEdit* m_broker = nullptr;
  QTreeWidget* m_brokers = nullptr;
  QPushButton* m_signOut = nullptr;
  QPushButton* m_forget = nullptr;
  bool m_geometryLogPending = false;
  BackgroundChecks m_checks;
};

} // namespace mitcad
