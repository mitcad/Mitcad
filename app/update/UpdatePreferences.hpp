// SPDX-License-Identifier: MIT
#pragma once

// The Updates group of Preferences (mitcad#9): whether Mitcad checks for a
// newer release at start-up (at most once a day) and on which channel;
// disabled, with the reason, when an administrator turned checks off.
//
// Check for Updates… (mitcad#3838): the application's manual check, as
// Help › Check for Updates… makes it, on the channel the page shows (a
// channel changed in the dialog and not yet accepted too, for that check
// alone: nothing is saved by it). Preferences stays open; the page shows
// the update's row as the windows' bars do (its progress, the result, an
// offer with Install), so that the result is seen behind no modal dialog.

#include <functional>

#include <QGroupBox>

#include "UpdateSettings.hpp"

class QCheckBox;
class QComboBox;
class QPushButton;

namespace mitcad {

class UpdateNotice;
class UpdateRow;

class UpdatePreferencesBox : public QGroupBox {
  Q_OBJECT

public:
  // `checkNow` makes the application's manual check on the channel given
  // (UpdateController::checkNow, which keeps the administrator's switch);
  // `row` is the application's update row, which the page's notice shows.
  // Without them (null, empty) the page has no button and no notice.
  explicit UpdatePreferencesBox(std::function<void(UpdateSettings::Channel)> checkNow = {},
                                UpdateRow* row = nullptr, QWidget* parent = nullptr);

  // The settings with the box's choices, to save when Preferences is
  // accepted.
  UpdateSettings chosen() const;
  // The channel the page shows, saved or not.
  UpdateSettings::Channel shownChannel() const;

private:
  UpdateSettings m_settings;
  QCheckBox* m_automatic = nullptr;
  QComboBox* m_channel = nullptr;
  QPushButton* m_checkNow = nullptr;
  UpdateNotice* m_notice = nullptr;
};

} // namespace mitcad
