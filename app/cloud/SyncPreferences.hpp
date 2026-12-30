// SPDX-License-Identifier: MIT
#pragma once

// The Sync page of Preferences (mitcad#1959): settings sync through MitCad
// Cloud on this computer (SettingsSync.hpp).
//
// - Sync this computer's settings, off until it is turned on here; a
//   sign-in leaves it off. Turning it on asks first what to do: this
//   computer's settings as a new profile, or an existing profile, whose
//   changes are shown before they are made (SyncPreviewDialog.hpp).
// - While on: this computer's name, the profile it follows, the
//   organization's profile it is based on, the profiles (new, rename,
//   duplicate, make default, delete, copy an organization's), what is
//   synced, what the organization locks, the last sync, and Undo of a
//   switch made on the web.
//
// The page's choices act at once, as MitCad Cloud's do. One that changes
// this computer's settings asks for applyNow: Preferences closes as OK
// closes it, the settings are applied, and it opens on this page again, so
// that its other pages show them.
//
// The box checked without Turn on Sync… turns nothing on: a line under it
// says so, and Preferences asks at OK and Apply then (askNotTurnedOn).
//
// Object names for the UI tests: preferencesSync… (below). Nothing is
// asked of the service before the page is shown and sync is on or being
// set up.

#include <functional>

#include <QGroupBox>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>

class QCheckBox;
class QComboBox;
class QFormLayout;
class QLabel;
class QLineEdit;
class QMenu;
class QPushButton;
class QRadioButton;

namespace mitcad {

class SyncPreferencesBox : public QGroupBox {
  Q_OBJECT

public:
  struct Host {
    // The sign-in in the browser (it turns MitCad Cloud on).
    std::function<void()> signIn;
    // Preferences closes, the waiting settings are applied, it opens again.
    std::function<void()> applyNow;
    // The profiles' page of the service in the browser.
    std::function<void()> manageOnWeb;
  };

  explicit SyncPreferencesBox(Host host, QWidget* parent = nullptr);

  // Sync this computer's settings is checked, but Turn on Sync… was not
  // clicked: sync is off.
  bool notTurnedOn() const;
  // What OK and Apply do then.
  enum class NotTurnedOn { TurnOn, LeaveOff, Cancel };
  NotTurnedOn askNotTurnedOn();
  // Leave Sync Off: the box unchecked, so that a page left open by Apply
  // shows sync as it is and the next save does not ask again.
  void leaveOff();
  // As Turn on Sync… clicked, once the page shows.
  void turnOnSync();

signals:
  // Something was changed here (the Settings window's saved note).
  void changed();

protected:
  void showEvent(QShowEvent* event) override;

private:
  QWidget* setupPart();
  QWidget* syncPart();
  void refresh();
  // The three lists of profiles; one the user has open keeps its rows, and
  // the lists are filled once it has closed.
  void showProfiles();
  void loadProfiles();
  void toggled(bool on);
  void turnOn();
  void chooseProfile(int index);
  void chooseBase(int index);
  void chooseCategories();
  void newProfile();
  void fillManageMenu();
  // A command's end: its failure shown, or the settings applied and the
  // profiles read again.
  void finished(const QJsonObject& answer);
  void working(const QString& what);
  // The preview of a profile (or its new base) asked, then `take`.
  void previewThen(const QString& profile, const QString& base, bool clearBase, const QString& title,
                   const QString& accept, std::function<void()> take);
  QJsonObject profileOf(const QString& id) const;
  // The profile this computer follows in the list: the organization's for
  // the layer over it.
  QString followed() const;
  bool own(const QJsonObject& profile) const;
  QString askName(const QString& title, const QString& label, const QString& name, const QString& accept);

  Host m_host;
  QJsonArray m_profiles;
  bool m_loaded = false;
  bool m_loading = false;
  bool m_working = false;
  bool m_listsWait = false; // an open list closes first
  QString m_error;

  QCheckBox* m_on = nullptr;
  QWidget* m_signIn = nullptr;
  QWidget* m_setup = nullptr;
  QRadioButton* m_new = nullptr;
  QLineEdit* m_newName = nullptr;
  QRadioButton* m_existing = nullptr;
  QComboBox* m_existingProfile = nullptr;
  QPushButton* m_turnOn = nullptr;
  QWidget* m_sync = nullptr;
  QFormLayout* m_rows = nullptr;
  QLineEdit* m_computer = nullptr;
  QComboBox* m_profile = nullptr;
  QComboBox* m_base = nullptr;
  QWidget* m_switched = nullptr;
  QLabel* m_switchedText = nullptr;
  QMenu* m_manage = nullptr;
  QHash<QString, QCheckBox*> m_categories;
  QCheckBox* m_ownShortcuts = nullptr;
  QLabel* m_locked = nullptr;
  QLabel* m_last = nullptr;
  QLabel* m_message = nullptr;
};

} // namespace mitcad
