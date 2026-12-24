// SPDX-License-Identifier: MIT
#include "UpdatePreferences.hpp"

#include <optional>
#include <utility>

#include <QCheckBox>
#include <QComboBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QLabel>
#include <QPushButton>
#include <QtLogging>

#include "UpdateNotice.hpp"
#include "UpdateRow.hpp"
#include "framework/TrialIdentity.hpp"

namespace mitcad {

UpdatePreferencesBox::UpdatePreferencesBox(std::function<void(UpdateSettings::Channel)> checkNow, UpdateRow* updateRow,
                                           QWidget* parent)
    : QGroupBox(tr("Updates"), parent), m_settings(UpdateSettings::load()) {
  auto* form = new QFormLayout(this);
  m_automatic = new QCheckBox(tr("Check for &updates at start-up, once a day"));
  m_automatic->setChecked(m_settings.automatic);
  m_automatic->setToolTip(tr("Asks MitCad's release page for a newer version; nothing is installed without asking"));
  m_channel = new QComboBox;
  m_channel->setObjectName(QStringLiteral("updatesChannel"));
  m_channel->addItem(tr("Releases"), static_cast<int>(UpdateSettings::Channel::Stable));
  m_channel->addItem(tr("Pre-releases too"), static_cast<int>(UpdateSettings::Channel::Prerelease));
  m_channel->setCurrentIndex(m_channel->findData(static_cast<int>(m_settings.channel)));
  m_channel->setToolTip(tr("Pre-releases come before a release, for trying it out"));
  auto* channelLabel = new QLabel(tr("C&hannel:"));
  channelLabel->setBuddy(m_channel);
  auto* settingsRow = new QHBoxLayout;
  settingsRow->addWidget(m_automatic);
  settingsRow->addStretch(1);
  settingsRow->addWidget(channelLabel);
  settingsRow->addWidget(m_channel);
  if (const std::optional<TrialIdentity>& trial = trialIdentity()) {
    // A trial version follows its own channel in MitCad Cloud alone
    // (mitcad#5973).
    m_automatic->setToolTip(tr("Asks MitCad Cloud with your sign-in; nothing is installed without asking"));
    channelLabel->hide();
    m_channel->hide();
    auto* trialLabel = new QLabel(tr("Trial channel: %1").arg(trial->channel));
    trialLabel->setObjectName(QStringLiteral("updatesTrialChannel"));
    trialLabel->setTextFormat(Qt::PlainText);
    settingsRow->addWidget(trialLabel);
  }
  form->addRow(settingsRow);
  if (updatesDisabledByAdministrator()) {
    m_automatic->setChecked(false);
    m_automatic->setEnabled(false);
    m_channel->setEnabled(false);
    form->addRow(new QLabel(tr("Update checks are turned off by your administrator.")));
  }
  if (!checkNow || updateRow == nullptr) {
    return;
  }
  // Check for Updates… (mitcad#3838): a secondary button (not the dialog's
  // default, Return still presses OK) under the settings. It checks with
  // the start-up check off too; with checks turned off by the administrator
  // the check itself makes no request and says why (UpdateController::
  // checkNow), as the line above does.
  m_checkNow = new QPushButton(tr("Check for Updates…"));
  m_checkNow->setObjectName(QStringLiteral("updatesCheckNow"));
  m_checkNow->setAutoDefault(false);
  m_checkNow->setDefault(false);
  m_checkNow->setToolTip(trialIdentity() ? tr("Asks now whether the trial channel has a newer version")
                                         : tr("Asks now whether a newer MitCad is out, on the channel chosen here"));
  auto* buttonRow = new QHBoxLayout;
  buttonRow->addWidget(m_checkNow);
  buttonRow->addStretch(1);
  form->addRow(buttonRow);
  // The update's row on the page: hidden until there is something to show.
  m_notice = new UpdateNotice(nullptr, UpdateNotice::Placement::Page);
  form->addRow(m_notice);
  updateRow->attachNotice(*m_notice);
  connect(m_checkNow, &QPushButton::clicked, this, [this, check = std::move(checkNow)] {
    const UpdateSettings::Channel channel = shownChannel();
    qInfo().noquote() << QStringLiteral("Preferences: Check for Updates on the channel %1")
                             .arg(channel == UpdateSettings::Channel::Prerelease ? QStringLiteral("prerelease")
                                                                                 : QStringLiteral("stable"));
    check(channel);
  });
}

UpdateSettings::Channel UpdatePreferencesBox::shownChannel() const {
  return static_cast<UpdateSettings::Channel>(m_channel->currentData().toInt());
}

UpdateSettings UpdatePreferencesBox::chosen() const {
  // As they are now: a check may have finished meanwhile.
  UpdateSettings settings = UpdateSettings::load();
  if (m_automatic->isEnabled()) {
    settings.automatic = m_automatic->isChecked();
    settings.channel = shownChannel();
  }
  return settings;
}

} // namespace mitcad
