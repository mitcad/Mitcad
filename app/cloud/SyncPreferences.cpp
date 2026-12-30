// SPDX-License-Identifier: MIT
#include "SyncPreferences.hpp"

#include <algorithm>
#include <utility>

#include <QCheckBox>
#include <QComboBox>
#include <QDateTime>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QList>
#include <QLocale>
#include <QMenu>
#include <QMessageBox>
#include <QPointer>
#include <QPushButton>
#include <QRadioButton>
#include <QShowEvent>
#include <QSignalBlocker>
#include <QStringList>
#include <QTimer>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/SettingsTransfer.hpp"
#include "../framework/Theme.hpp"
#include "ChoiceList.hpp"
#include "CloudClient.hpp"
#include "SettingNames.hpp"
#include "SettingsSync.hpp"
#include "SyncPreviewDialog.hpp"

namespace mitcad {
namespace {

// The service's longest name of a profile or a computer.
constexpr int kLongestName = 120;

QLabel* noteLabel(const QString& text) {
  auto* label = new QLabel(text);
  label->setTextFormat(Qt::PlainText);
  label->setWordWrap(true);
  // A platform's placeholder text can be under 4.5:1 (mitcad#6413).
  setRoleStyleSheet(label, ColorRole::TextSecondary);
  return label;
}

QPushButton* button(const QString& text, const char* name, const QString& tip) {
  auto* made = new QPushButton(text);
  made->setObjectName(QLatin1String(name));
  made->setAutoDefault(false); // Return keeps taking the dialog's OK
  made->setToolTip(tip);
  return made;
}

QString text(const QJsonObject& object, const char* name) { return object.value(QLatin1String(name)).toString(); }

} // namespace

SyncPreferencesBox::SyncPreferencesBox(Host host, QWidget* parent)
    : QGroupBox(tr("Sync"), parent), m_host(std::move(host)) {
  auto* layout = new QVBoxLayout(this);
  m_on = new QCheckBox(tr("Sync this computer's settings"));
  m_on->setObjectName(QStringLiteral("preferencesSyncEnabled"));
  m_on->setToolTip(tr("Keeps the settings of your computers the same through a profile in MitCad Cloud"));
  layout->addWidget(m_on);
  layout->addWidget(noteLabel(tr("Off until you turn it on here, also after you sign in. Window places, recent files, "
                                 "folders, keys and passwords never leave this computer.")));

  m_signIn = new QWidget;
  auto* signInRow = new QHBoxLayout(m_signIn);
  signInRow->setContentsMargins(0, 0, 0, 0);
  auto* signInText = new QLabel(tr("Sign in to MitCad Cloud to sync settings."));
  signInText->setObjectName(QStringLiteral("preferencesSyncSignedOut"));
  signInRow->addWidget(signInText);
  QPushButton* signIn =
      button(tr("Sign In…"), "preferencesSyncSignIn", tr("Signs in to MitCad Cloud in your browser"));
  signInRow->addWidget(signIn);
  signInRow->addStretch(1);
  layout->addWidget(m_signIn);

  m_setup = setupPart();
  layout->addWidget(m_setup);
  m_sync = syncPart();
  layout->addWidget(m_sync);
  m_message = new QLabel;
  m_message->setObjectName(QStringLiteral("preferencesSyncMessage"));
  m_message->setTextFormat(Qt::PlainText);
  m_message->setWordWrap(true);
  layout->addWidget(m_message);

  connect(m_on, &QCheckBox::toggled, this, &SyncPreferencesBox::toggled);
  connect(signIn, &QPushButton::clicked, this, [this] {
    if (m_host.signIn) {
      m_host.signIn();
    }
    refresh();
  });
  connect(&SettingsSync::instance(), &SettingsSync::changed, this, &SyncPreferencesBox::refresh);
  refresh();
}

QWidget* SyncPreferencesBox::setupPart() {
  auto* part = new QWidget;
  auto* grid = new QGridLayout(part);
  grid->setContentsMargins(0, 0, 0, 0);
  m_new = new QRadioButton(tr("Upload this computer's settings as a new profile:"));
  m_new->setObjectName(QStringLiteral("preferencesSyncNew"));
  m_new->setChecked(true);
  m_newName = new QLineEdit(SettingsSync::computerName());
  m_newName->setObjectName(QStringLiteral("preferencesSyncNewName"));
  m_newName->setMaxLength(kLongestName);
  m_newName->setAccessibleName(tr("Name of the new profile"));
  m_newName->setToolTip(tr("The new profile's name in MitCad Cloud"));
  m_existing = new QRadioButton(tr("Use an existing profile on this computer:"));
  m_existing->setObjectName(QStringLiteral("preferencesSyncExisting"));
  m_existingProfile = new QComboBox;
  m_existingProfile->setObjectName(QStringLiteral("preferencesSyncExistingProfile"));
  m_existingProfile->setAccessibleName(tr("Existing profile"));
  m_existingProfile->setToolTip(tr("The profile whose settings this computer takes, after a preview"));
  m_turnOn = button(tr("Turn on Sync…"), "preferencesSyncTurnOn",
                    tr("Uploads the settings, or shows what the chosen profile changes here"));
  grid->addWidget(m_new, 0, 0);
  grid->addWidget(m_newName, 0, 1);
  grid->addWidget(m_existing, 1, 0);
  grid->addWidget(m_existingProfile, 1, 1);
  grid->addWidget(m_turnOn, 2, 1, Qt::AlignLeft);
  QLabel* off = noteLabel(tr("Sync stays off until you click Turn on Sync…"));
  off->setObjectName(QStringLiteral("preferencesSyncStillOff"));
  grid->addWidget(off, 3, 1);
  grid->setColumnStretch(1, 1);
  const auto follow = [this] {
    m_newName->setEnabled(m_new->isChecked());
    m_existingProfile->setEnabled(m_existing->isChecked());
    m_turnOn->setEnabled(m_new->isChecked() ? !m_newName->text().trimmed().isEmpty()
                                            : m_existingProfile->currentIndex() >= 0);
  };
  connect(m_new, &QRadioButton::toggled, this, follow);
  connect(m_newName, &QLineEdit::textChanged, this, follow);
  connect(m_existingProfile, &QComboBox::currentIndexChanged, this, follow);
  connect(m_turnOn, &QPushButton::clicked, this, &SyncPreferencesBox::turnOn);
  follow();
  return part;
}

QWidget* SyncPreferencesBox::syncPart() {
  auto* part = new QWidget;
  auto* column = new QVBoxLayout(part);
  column->setContentsMargins(0, 0, 0, 0);

  m_switched = new QWidget;
  auto* switchedRow = new QHBoxLayout(m_switched);
  switchedRow->setContentsMargins(0, 0, 0, 0);
  m_switchedText = new QLabel;
  m_switchedText->setObjectName(QStringLiteral("preferencesSyncSwitched"));
  m_switchedText->setTextFormat(Qt::PlainText);
  m_switchedText->setWordWrap(true);
  switchedRow->addWidget(m_switchedText, 1);
  QPushButton* undo = button(tr("Undo"), "preferencesSyncUndo", tr("Follows the earlier profile again"));
  switchedRow->addWidget(undo);
  column->addWidget(m_switched);

  m_rows = new QFormLayout;
  column->addLayout(m_rows);
  m_computer = new QLineEdit;
  m_computer->setObjectName(QStringLiteral("preferencesSyncComputer"));
  m_computer->setMaxLength(kLongestName);
  m_computer->setToolTip(tr("This computer's name in the lists of your computers"));
  m_rows->addRow(tr("This computer:"), m_computer);
  m_profile = new QComboBox;
  m_profile->setObjectName(QStringLiteral("preferencesSyncProfile"));
  m_profile->setToolTip(tr("The profile whose settings this computer has; another one is previewed first"));
  m_rows->addRow(tr("Follows the profile:"), m_profile);
  m_base = new QComboBox;
  m_base->setObjectName(QStringLiteral("preferencesSyncBase"));
  m_base->setToolTip(tr("An organization's profile under yours: its settings apply where yours has none"));
  m_rows->addRow(tr("Based on:"), m_base);

  auto* actions = new QHBoxLayout;
  QPushButton* fresh = button(tr("New Profile…"), "preferencesSyncNewProfile",
                              tr("Makes a profile from this computer's settings and follows it"));
  QPushButton* manage = button(tr("Manage Profiles"), "preferencesSyncManage",
                               tr("Renames, duplicates, copies or deletes a profile"));
  m_manage = new QMenu(manage);
  m_manage->setObjectName(QStringLiteral("preferencesSyncManageMenu"));
  manage->setMenu(m_manage);
  QPushButton* web = button(tr("Manage on the Web"), "preferencesSyncWeb",
                            tr("Opens your profiles, computers and their history in the browser"));
  actions->addWidget(fresh);
  actions->addWidget(manage);
  actions->addWidget(web);
  actions->addStretch(1);
  column->addLayout(actions);

  column->addWidget(new QLabel(tr("Synced with this profile:")));
  auto* grid = new QGridLayout;
  grid->setContentsMargins(0, 0, 0, 0);
  const QJsonArray categories = cloudCommandNow({{QStringLiteral("cmd"), QStringLiteral("settings_keys")},
                                                 {QStringLiteral("keys"), QJsonArray()}})
                                    .value(QStringLiteral("categories"))
                                    .toArray();
  const int half = int(categories.size() + 1) / 2;
  for (int i = 0; i < int(categories.size()); ++i) {
    const QJsonObject category = categories.at(i).toObject();
    const QString id = text(category, "id");
    auto* box = new QCheckBox(settingName(text(category, "name")));
    box->setObjectName(QStringLiteral("preferencesSyncCategory_") + id);
    grid->addWidget(box, i % half, i / half);
    m_categories.insert(id, box);
    connect(box, &QCheckBox::toggled, this, &SyncPreferencesBox::chooseCategories);
  }
  column->addLayout(grid);
  m_ownShortcuts = new QCheckBox(
      tr("Keep keyboard shortcuts changed here for %1 only").arg(settingsPlatformName(settingsPlatform())));
  m_ownShortcuts->setObjectName(QStringLiteral("preferencesSyncOwnShortcuts"));
  m_ownShortcuts->setToolTip(tr("Computers with another system keep the profile's common shortcuts"));
  column->addWidget(m_ownShortcuts);

  m_locked = new QLabel;
  m_locked->setObjectName(QStringLiteral("preferencesSyncLocked"));
  m_locked->setTextFormat(Qt::PlainText);
  m_locked->setWordWrap(true);
  column->addWidget(m_locked);
  auto* lastRow = new QHBoxLayout;
  m_last = new QLabel;
  m_last->setObjectName(QStringLiteral("preferencesSyncLast"));
  m_last->setTextFormat(Qt::PlainText);
  m_last->setWordWrap(true);
  lastRow->addWidget(m_last, 1);
  QPushButton* syncNow =
      button(tr("Sync Now"), "preferencesSyncNow", tr("Sends and receives changed settings now"));
  lastRow->addWidget(syncNow);
  column->addLayout(lastRow);

  connect(undo, &QPushButton::clicked, this, [this] {
    const QString before =
        text(SettingsSync::instance().state().value(QStringLiteral("before")).toObject(), "id");
    working(tr("Going back…"));
    SettingsSync::instance().follow(before, [box = QPointer<SyncPreferencesBox>(this)](const QJsonObject& answer) {
      if (box) {
        box->finished(answer);
      }
    });
  });
  connect(m_computer, &QLineEdit::editingFinished, this, [this] {
    const QString name = m_computer->text().trimmed();
    if (name.isEmpty() || name == text(SettingsSync::instance().state(), "device_name") || m_working) {
      return;
    }
    working(tr("Renaming this computer…"));
    SettingsSync::instance().renameComputer(
        name, [box = QPointer<SyncPreferencesBox>(this)](const QJsonObject& answer) {
          if (box) {
            box->finished(answer);
          }
        });
  });
  connect(m_profile, &QComboBox::activated, this, &SyncPreferencesBox::chooseProfile);
  connect(m_base, &QComboBox::activated, this, &SyncPreferencesBox::chooseBase);
  connect(fresh, &QPushButton::clicked, this, &SyncPreferencesBox::newProfile);
  connect(m_manage, &QMenu::aboutToShow, this, &SyncPreferencesBox::fillManageMenu);
  connect(web, &QPushButton::clicked, this, [this] {
    if (m_host.manageOnWeb) {
      m_host.manageOnWeb();
    }
  });
  connect(m_ownShortcuts, &QCheckBox::toggled, this, [this](bool own) {
    SettingsSync::instance().setOwnShortcuts(own);
    emit changed();
  });
  connect(syncNow, &QPushButton::clicked, this, [this] {
    working(tr("Syncing…"));
    SettingsSync::instance().syncNow([box = QPointer<SyncPreferencesBox>(this)](const QJsonObject& answer) {
      if (box) {
        box->finished(answer);
      }
    });
  });
  return part;
}

void SyncPreferencesBox::showEvent(QShowEvent* event) {
  QGroupBox::showEvent(event);
  if (!m_loaded) {
    loadProfiles();
  }
}

bool SyncPreferencesBox::own(const QJsonObject& profile) const { return text(profile, "owner") == QLatin1String("account"); }

QJsonObject SyncPreferencesBox::profileOf(const QString& id) const {
  for (const QJsonValue& value : m_profiles) {
    if (text(value.toObject(), "id") == id) {
      return value.toObject();
    }
  }
  return {};
}

QString SyncPreferencesBox::followed() const {
  const QJsonObject& state = SettingsSync::instance().state();
  if (!state.value(QStringLiteral("layer")).toBool()) {
    return text(state, "profile_id");
  }
  for (const QJsonValue& value : m_profiles) {
    const QJsonObject profile = value.toObject();
    if (!own(profile) && text(profile, "name") == text(state, "organization")) {
      return text(profile, "id");
    }
  }
  return {};
}

// ---------------------------------------------------------------------------
// What is shown

void SyncPreferencesBox::refresh() {
  SettingsSync& sync = SettingsSync::instance();
  const QJsonObject& state = sync.state();
  const bool signedIn = sync.signedIn();
  const bool on = sync.on();
  if (on || !signedIn) {
    const QSignalBlocker blocker(m_on);
    m_on->setChecked(on);
  }
  m_on->setEnabled((signedIn || on) && !m_working);
  m_signIn->setVisible(!signedIn);
  m_setup->setVisible(signedIn && !on && m_on->isChecked());
  m_setup->setEnabled(!m_working);
  m_sync->setVisible(on);
  m_sync->setEnabled(signedIn && !m_working);

  if (on) {
    if (!m_computer->hasFocus()) {
      m_computer->setText(text(state, "device_name"));
    }
    const QJsonObject before = state.value(QStringLiteral("before")).toObject();
    m_switched->setVisible(!before.isEmpty());
    m_switchedText->setText(
        tr("Switched to “%1” on the web: %n setting(s) changed here.", nullptr,
           state.value(QStringLiteral("switched_changes")).toInt())
            .arg(text(state, "profile_name")));
    const QStringList categories = state.value(QStringLiteral("categories")).toVariant().toStringList();
    for (auto it = m_categories.cbegin(); it != m_categories.cend(); ++it) {
      const QSignalBlocker blocker(it.value());
      it.value()->setChecked(categories.contains(it.key()));
    }
    {
      const QSignalBlocker blocker(m_ownShortcuts);
      m_ownShortcuts->setChecked(state.value(QStringLiteral("own_shortcuts")).toBool());
    }
    QStringList names;
    const QJsonObject locked = state.value(QStringLiteral("locked")).toObject();
    for (auto it = locked.constBegin(); it != locked.constEnd(); ++it) {
      const QString name = settingName(it.value().toString());
      if (!names.contains(name)) {
        names << name;
      }
    }
    QStringList lines;
    if (!names.isEmpty()) {
      lines << tr("Locked by “%1”: %2").arg(text(state, "organization"), names.join(QStringLiteral(", ")));
    }
    if (state.value(QStringLiteral("organization_gone")).toBool()) {
      lines << tr("The organization's profile is no longer available to you. Your settings stay as they are, and "
                  "nothing is locked.");
    }
    if (const int notHere = state.value(QStringLiteral("not_here")).toInt(); notHere > 0) {
      lines << tr("%n setting(s) of the profile do not apply on %1.", nullptr, notHere)
                   .arg(settingsPlatformName(settingsPlatform()));
    }
    m_locked->setText(lines.join(QLatin1Char('\n')));
    m_locked->setVisible(!lines.isEmpty());
    const QDateTime last = QDateTime::fromString(text(state, "last_sync"), Qt::ISODate);
    QString said = last.isValid()
                       ? tr("Last synced %1").arg(QLocale().toString(last.toLocalTime(), QLocale::ShortFormat))
                       : tr("Not synced yet");
    if (const int merged = state.value(QStringLiteral("merged_count")).toInt(); merged > 0) {
      const QString from = text(state, "merged_from");
      said += QStringLiteral(" · ");
      said += from.isEmpty() ? tr("%n change(s) merged from another computer", nullptr, merged)
                             : tr("%n change(s) merged from %1", nullptr, merged).arg(from);
    }
    m_last->setText(said);
  }
  showProfiles();

  QString message = m_error;
  if (message.isEmpty() && on) {
    const QString problem = text(state, "problem");
    if (state.value(QStringLiteral("paused")).toBool()) {
      message = tr("Sync is paused while you are signed out.");
    } else if (problem == QLatin1String("network")) {
      message = tr("MitCad Cloud is not reachable. Your changes are sent when it is.");
    } else if (problem == QLatin1String("document_too_large")) {
      message = tr("The settings are larger than one profile holds. Turn off a part of them above.");
    } else if (!problem.isEmpty()) {
      message = tr("The last sync did not finish. It is tried again in a minute.");
    }
  }
  if (!m_working) {
    m_message->setText(message);
    m_message->setVisible(!message.isEmpty());
  }
}

void SyncPreferencesBox::showProfiles() {
  if (m_listsWait) {
    return;
  }
  // A sync round ends at any time, also while the user is choosing here.
  for (const QComboBox* box : {m_profile, m_base, m_existingProfile}) {
    if (listOpen(box)) {
      m_listsWait = true;
      whenListCloses(box, this, [this] {
        m_listsWait = false;
        showProfiles();
      });
      return;
    }
  }
  const QJsonObject& state = SettingsSync::instance().state();
  const QString current = followed();
  const QString chosen = m_existingProfile->currentData().toString();
  const QSignalBlocker profileBlocker(m_profile);
  const QSignalBlocker baseBlocker(m_base);
  const QSignalBlocker existingBlocker(m_existingProfile);
  QList<ListChoice> profiles;
  QList<ListChoice> bases{{tr("None"), QString()}};
  bool followedListed = false;
  bool organizations = false;
  for (const bool mine : {true, false}) {
    for (const QJsonValue& value : m_profiles) {
      const QJsonObject profile = value.toObject();
      if (own(profile) != mine) {
        continue;
      }
      const QString id = text(profile, "id");
      const QString name = mine ? text(profile, "name")
                                : tr("%1 (%2)").arg(text(profile, "name"), text(profile, "organisation_name"));
      profiles.append({name, id});
      followedListed = followedListed || id == current;
      if (!mine) {
        organizations = true;
        bases.append({name, id});
      }
    }
  }
  setListChoices(m_existingProfile, profiles);
  setListChoices(m_base, bases);
  if (!followedListed) {
    // Not read yet: the name the last sync had.
    profiles.prepend({text(state, "profile_name"), current});
  }
  setListChoices(m_profile, profiles);
  m_profile->setCurrentIndex(m_profile->findData(current));
  m_existingProfile->setCurrentIndex(m_existingProfile->count() > 0
                                         ? std::max(0, m_existingProfile->findData(chosen))
                                         : -1);
  m_existing->setEnabled(m_existingProfile->count() > 0);
  if (!m_existing->isEnabled()) {
    m_new->setChecked(true);
  }
  const QString base = text(profileOf(current).value(QStringLiteral("base")).toObject(), "id");
  m_base->setCurrentIndex(std::max(0, m_base->findData(base)));
  m_rows->setRowVisible(m_base, organizations && !state.value(QStringLiteral("layer")).toBool());
}

void SyncPreferencesBox::working(const QString& what) {
  m_working = !what.isEmpty();
  m_error.clear();
  m_message->setText(what);
  m_message->setVisible(m_working);
  refresh();
}

void SyncPreferencesBox::loadProfiles() {
  SettingsSync& sync = SettingsSync::instance();
  if (m_loading || !isVisible() || !sync.signedIn() || (!sync.on() && !m_on->isChecked())) {
    return;
  }
  m_loading = true;
  sync.askProfiles([box = QPointer<SyncPreferencesBox>(this)](const QJsonObject& answer) {
    if (!box) {
      return;
    }
    box->m_loading = false;
    if (!cloudErrorClass(answer).isEmpty()) {
      box->m_error = cloudErrorText(answer);
    } else {
      box->m_loaded = true;
      box->m_profiles = answer.value(QStringLiteral("profiles")).toArray();
      qInfo().noquote() << QStringLiteral("Preferences sync: %1 profiles").arg(box->m_profiles.size());
    }
    box->refresh();
  });
}

void SyncPreferencesBox::finished(const QJsonObject& answer) {
  working(QString());
  if (!cloudErrorClass(answer).isEmpty()) {
    m_error = cloudErrorText(answer);
    qInfo().noquote() << QStringLiteral("Preferences sync: failed: %1").arg(cloudErrorClass(answer));
    refresh();
    return;
  }
  emit changed();
  if (SettingsSync::instance().state().value(QStringLiteral("waiting")).toInt() > 0 && m_host.applyNow) {
    // Not from inside the control's own signal.
    QTimer::singleShot(0, this, [this] { m_host.applyNow(); });
    return;
  }
  m_loaded = false;
  loadProfiles();
}

// ---------------------------------------------------------------------------
// What is done

void SyncPreferencesBox::toggled(bool on) {
  qInfo().noquote() << QStringLiteral("Preferences sync: %1").arg(on ? QStringLiteral("chosen")
                                                                    : QStringLiteral("not chosen"));
  m_error.clear();
  if (!on && SettingsSync::instance().on()) {
    SettingsSync::instance().stop();
    emit changed();
  }
  refresh();
  if (on) {
    m_loaded = false;
    loadProfiles();
  }
}

bool SyncPreferencesBox::notTurnedOn() const {
  const SettingsSync& sync = SettingsSync::instance();
  return m_on->isChecked() && sync.signedIn() && !sync.on() && !m_working;
}

SyncPreferencesBox::NotTurnedOn SyncPreferencesBox::askNotTurnedOn() {
  QMessageBox box(QMessageBox::Question, tr("Settings Sync"), tr("Sync is not turned on yet."),
                  QMessageBox::NoButton, window());
  box.setObjectName(QStringLiteral("syncNotTurnedOn"));
  box.setInformativeText(tr("“Sync this computer's settings” is checked, but sync starts only with Turn on Sync…"));
  QPushButton* on = box.addButton(tr("Turn on Sync…"), QMessageBox::ActionRole);
  QPushButton* off = box.addButton(tr("Leave Sync Off"), QMessageBox::AcceptRole);
  QPushButton* cancel = box.addButton(QMessageBox::Cancel);
  // Return alone neither sends the settings nor closes Preferences.
  box.setDefaultButton(cancel);
  box.setEscapeButton(cancel);
  prepareModal(&box);
  qInfo().noquote() << QStringLiteral("Preferences sync: asked, checked but not turned on");
  execDialog(&box);
  if (box.clickedButton() == on) {
    return NotTurnedOn::TurnOn;
  }
  return box.clickedButton() == off ? NotTurnedOn::LeaveOff : NotTurnedOn::Cancel;
}

void SyncPreferencesBox::leaveOff() { m_on->setChecked(false); }

void SyncPreferencesBox::turnOnSync() {
  // Not from inside the question; the button is off without a name.
  QTimer::singleShot(0, this, [this] { m_turnOn->click(); });
}

void SyncPreferencesBox::turnOn() {
  if (m_new->isChecked()) {
    working(tr("Uploading this computer's settings…"));
    SettingsSync::instance().startNew(m_newName->text().trimmed(),
                                      [box = QPointer<SyncPreferencesBox>(this)](const QJsonObject& answer) {
                                        if (box) {
                                          box->finished(answer);
                                        }
                                      });
    return;
  }
  chooseProfile(m_profile->findData(m_existingProfile->currentData()));
}

void SyncPreferencesBox::previewThen(const QString& profile, const QString& base, bool clearBase, const QString& title,
                                     const QString& accept, std::function<void()> take) {
  working(tr("Reading the profile…"));
  SettingsSync::instance().askPreview(
      profile, base, clearBase,
      [box = QPointer<SyncPreferencesBox>(this), title, accept, take = std::move(take)](const QJsonObject& answer) {
        if (!box) {
          return;
        }
        if (!cloudErrorClass(answer).isEmpty()) {
          box->finished(answer);
          return;
        }
        box->working(QString());
        const bool taken = confirmSyncPreview(box->window(), answer, {title, accept});
        if (!box) {
          return; // Preferences closed under it
        }
        if (taken) {
          take();
        } else {
          box->refresh(); // the choice goes back
        }
      });
}

void SyncPreferencesBox::chooseProfile(int index) {
  const QString id = m_profile->itemData(index).toString();
  if (index < 0 || id.isEmpty() || (SettingsSync::instance().on() && id == followed())) {
    return;
  }
  const QString name = text(profileOf(id), "name");
  previewThen(id, QString(), false, tr("Take the settings profile “%1”?").arg(name), tr("Take %1").arg(name),
              [this, id] {
                working(tr("Taking the profile's settings…"));
                SettingsSync::instance().follow(
                    id, [box = QPointer<SyncPreferencesBox>(this)](const QJsonObject& answer) {
                      if (box) {
                        box->finished(answer);
                      }
                    });
              });
}

void SyncPreferencesBox::chooseBase(int index) {
  const QString profile = followed();
  const QString base = m_base->itemData(index).toString();
  const QJsonObject current = profileOf(profile);
  if (index < 0 || base == text(current.value(QStringLiteral("base")).toObject(), "id")) {
    return;
  }
  const QString name = text(current, "name");
  const QString title = base.isEmpty()
                            ? tr("Base “%1” on no other profile?").arg(name)
                            : tr("Base “%1” on the organization's profile “%2”?").arg(name, text(profileOf(base), "name"));
  previewThen(profile, base, base.isEmpty(), title, base.isEmpty() ? tr("Remove the Base") : tr("Use as the Base"),
              [this, profile, base] {
                working(tr("Changing the profile…"));
                QJsonObject fields;
                if (!base.isEmpty()) {
                  fields.insert(QStringLiteral("base_id"), base);
                }
                SettingsSync::instance().edit(
                    profile, QStringLiteral("base"), fields,
                    [box = QPointer<SyncPreferencesBox>(this)](const QJsonObject& answer) {
                      if (box) {
                        box->finished(answer);
                      }
                    });
              });
}

void SyncPreferencesBox::chooseCategories() {
  QJsonArray chosen;
  for (auto it = m_categories.cbegin(); it != m_categories.cend(); ++it) {
    if (it.value()->isChecked()) {
      chosen.append(it.key());
    }
  }
  working(tr("Changing the profile…"));
  SettingsSync::instance().edit(text(SettingsSync::instance().state(), "profile_id"), QStringLiteral("categories"),
                                {{QStringLiteral("categories"), chosen}},
                                [box = QPointer<SyncPreferencesBox>(this)](const QJsonObject& answer) {
                                  if (box) {
                                    box->finished(answer);
                                  }
                                });
}

QString SyncPreferencesBox::askName(const QString& title, const QString& label, const QString& name,
                                    const QString& accept) {
  QDialog dialog(window());
  dialog.setObjectName(QStringLiteral("syncProfileName"));
  dialog.setWindowTitle(title);
  auto* column = new QVBoxLayout(&dialog);
  auto* form = new QFormLayout;
  auto* edit = new QLineEdit(name);
  edit->setObjectName(QStringLiteral("syncProfileNameField"));
  edit->setMaxLength(kLongestName);
  edit->selectAll();
  form->addRow(label, edit);
  column->addLayout(form);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->addButton(accept, QDialogButtonBox::AcceptRole);
  ok->setObjectName(QStringLiteral("syncProfileNameAccept"));
  ok->setDefault(true);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  const auto check = [edit, ok] { ok->setEnabled(!edit->text().trimmed().isEmpty()); };
  connect(edit, &QLineEdit::textChanged, &dialog, check);
  check();
  column->addWidget(buttons);
  prepareModal(&dialog);
  return execDialog(&dialog) == QDialog::Accepted ? edit->text().trimmed() : QString();
}

void SyncPreferencesBox::newProfile() {
  const QString name = askName(tr("New Settings Profile"), tr("Name:"), SettingsSync::computerName(), tr("Create"));
  if (name.isEmpty()) {
    return;
  }
  working(tr("Uploading this computer's settings…"));
  SettingsSync::instance().startNew(name, [box = QPointer<SyncPreferencesBox>(this)](const QJsonObject& answer) {
    if (box) {
      box->finished(answer);
    }
  });
}

void SyncPreferencesBox::fillManageMenu() {
  m_manage->clear();
  qDeleteAll(m_manage->findChildren<QMenu*>(Qt::FindDirectChildrenOnly)); // the last time's submenus
  const auto run = [this](const QString& id, const char* action, const QJsonObject& fields) {
    working(tr("Changing the profile…"));
    SettingsSync::instance().edit(id, QLatin1String(action), fields,
                                  [box = QPointer<SyncPreferencesBox>(this)](const QJsonObject& answer) {
                                    if (box) {
                                      box->finished(answer);
                                    }
                                  });
  };
  for (const QJsonValue& value : m_profiles) {
    const QJsonObject profile = value.toObject();
    const QString id = text(profile, "id");
    const QString name = text(profile, "name");
    QString shown = name;
    shown.replace(QLatin1Char('&'), QLatin1String("&&"));
    if (!own(profile)) {
      // All that can be done with it: no submenu of one entry (mitcad#7264).
      //: A menu entry; %1 is an organization's settings profile: Copy Workshop to My Profiles…
      m_manage->addAction(tr("Copy %1 to My Profiles…").arg(shown), this, [this, run, id, name] {
        const QString copy = askName(tr("Copy Settings Profile"), tr("Name of the copy:"), name, tr("Copy"));
        if (!copy.isEmpty()) {
          run(id, "copy", {{QStringLiteral("name"), copy}});
        }
      });
      continue;
    }
    QMenu* sub = m_manage->addMenu(shown);
    sub->addAction(tr("Rename…"), this, [this, run, id, name] {
      const QString next = askName(tr("Rename Settings Profile"), tr("Name:"), name, tr("Rename"));
      if (!next.isEmpty() && next != name) {
        run(id, "rename", {{QStringLiteral("name"), next}});
      }
    });
    sub->addAction(tr("Duplicate…"), this, [this, run, id, name] {
      const QString copy =
          askName(tr("Duplicate Settings Profile"), tr("Name of the copy:"), tr("%1 copy").arg(name), tr("Duplicate"));
      if (!copy.isEmpty()) {
        run(id, "copy", {{QStringLiteral("name"), copy}});
      }
    });
    const bool isDefault = profile.value(QStringLiteral("is_default")).toBool();
    QAction* makeDefault = sub->addAction(tr("Make Default"), this, [run, id] { run(id, "default", {}); });
    makeDefault->setEnabled(!isDefault);
    QAction* remove = sub->addAction(tr("Delete…"), this, [this, run, id, name, profile] {
      QMessageBox box(QMessageBox::Warning, tr("Delete Settings Profile"),
                      tr("Delete the settings profile “%1”?").arg(name), QMessageBox::NoButton, window());
      box.setInformativeText(
          tr("%n computer(s) follow it and go to your default profile. Its history is deleted too.", nullptr,
             profile.value(QStringLiteral("devices")).toInt()));
      QPushButton* go = box.addButton(tr("Delete"), QMessageBox::DestructiveRole);
      QPushButton* cancel = box.addButton(QMessageBox::Cancel);
      box.setDefaultButton(cancel);
      box.setEscapeButton(cancel);
      prepareModal(&box);
      execDialog(&box);
      if (box.clickedButton() == go) {
        run(id, "delete", {});
      }
    });
    remove->setEnabled(!isDefault);
  }
}

} // namespace mitcad
