// SPDX-License-Identifier: MIT
// A trial version's updates (mitcad#5973, docs/updates.md "Trial
// versions"): the update's one row, its check and its installers, with the
// trial's channel of MitCad Cloud as the source.
//
// - The check asks the channel for its newest build with the account's
//   sign-in (core/cloud `trial_manifest`, through the active window's
//   CloudController), verifies its signed manifest with the trial key
//   (core/update trial_check), then reads the releases' own manifest as a
//   release's check does: a release newer than the one the trial was made
//   from is told of and its page opened, never installed from here.
// - Install asks the channel for a short-lived address of the file
//   (`trial_link`), downloads it, verifies it against the manifest and
//   hands it to the installers a release's update uses.
//
// Logs for the UI tests: "Update check: the trial channel <name>", "Update
// check: trial channel <name>: <state>[, MitCad <version> (<status>)][,
// this version withdrawn][, release <version>]", "Update question: MitCad
// <version> is untested", "Update: untested builds accepted", "Update:
// untested builds declined", "Update action: <id>".
#include "UpdateController.hpp"

#include <cstddef>
#include <cstdint>
#include <exception>

#include <QApplication>
#include <QDateTime>
#include <QJsonDocument>
#include <QMessageBox>
#include <QPushButton>
#include <QUrl>
#include <QtLogging>

#include "ReleaseNotesWindow.hpp"
#include "UpdateRow.hpp"
#include "UpdateSettings.hpp"
#include "cloud/CloudClient.hpp"
#include "framework/Dialogs.hpp"
#include "framework/Json.hpp"
#include "framework/TrialIdentity.hpp"
#include "mitcad_bridge/update.h"
#include "report/ReportCenter.hpp"

namespace mitcad {
namespace {

rust::Slice<const std::uint8_t> bytesOf(const QByteArray& data) {
  return rust::Slice<const std::uint8_t>(reinterpret_cast<const std::uint8_t*>(data.constData()),
                                         static_cast<std::size_t>(data.size()));
}

} // namespace

bool UpdateController::trial() const { return !m_client->source().trialChannel.isEmpty(); }

TrialNoticeContext UpdateController::trialContext() const {
  const UpdateSettings settings = UpdateSettings::load();
  TrialNoticeContext context;
  context.channel = m_client->source().trialChannel;
  context.current = m_client->source().currentVersion;
  context.manual = m_manual;
  context.canInstall = canInstall();
  context.allUsers = m_installation.allUsers;
  context.skippedRelease = settings.skippedRelease;
  context.hint = !settings.hintShown;
  return context;
}

void UpdateController::checkTrial(bool manual) {
  const UpdateSource& source = m_client->source();
  // Without a trial key nothing could be verified: no request then.
  if (source.trialKeys.isEmpty() || !m_host.trialCloud.run) {
    qInfo() << "Update check skipped: this build has no trial key";
    if (manual) {
      m_row->showMessage(tr("This build of MitCad has no trial key, so it cannot verify trial versions."),
                         NoticeLevel::Error);
    }
    return;
  }
  m_state = State::Checking;
  m_manual = manual;
  m_trial = TrialCheck();
  if (manual) {
    m_row->showProgress(tr("Checking for updates…"), 0, 0);
  }
  qInfo().noquote() << QStringLiteral("Update check: the trial channel %1").arg(source.trialChannel);
  const int run = ++m_trialRun;
  m_host.trialCloud.run({{QStringLiteral("cmd"), QStringLiteral("trial_manifest")},
                         {QStringLiteral("channel"), source.trialChannel},
                         {QStringLiteral("platform"), source.platform},
                         {QStringLiteral("running"), source.currentVersion}},
                        [this, run](const QJsonObject& answer) {
                          if (run == m_trialRun && m_state == State::Checking) {
                            onTrialManifest(answer);
                          }
                        });
}

void UpdateController::onTrialManifest(const QJsonObject& answer) {
  const UpdateSource& source = m_client->source();
  const QString failure = cloudErrorClass(answer);
  if (failure == QLatin1String("sign_in_ended")) {
    m_trial.state = QStringLiteral("signed_out");
  } else if (!failure.isEmpty()) {
    m_trial.error = cloudErrorText(answer);
  } else {
    m_trial.state = answer.value(QStringLiteral("state")).toString();
    m_trial.page = answer.value(QStringLiteral("page")).toString();
  }
  if (m_trial.state == QLatin1String("ok")) {
    const QByteArray channel =
        QJsonDocument(answer.value(QStringLiteral("answer")).toObject()).toJson(QJsonDocument::Compact);
    try {
      m_trial.read(parseObject(updates::trial_check(
          bytesOf(channel), rustStr(source.trialKeys.toUtf8()), rustStr(source.trialChannel.toUtf8()),
          rustStr(source.currentVersion.toUtf8()), rustStr(source.platform.toUtf8()),
          rustStr(UpdateSettings::load().skippedVersion.toUtf8()))));
    } catch (const std::exception& e) {
      m_trial.error = tr("the trial channel's answer was refused: %1").arg(errorText(e));
    }
  }
  if (!m_trial.error.isEmpty()) {
    qWarning().noquote() << "Update failed:" << m_trial.error;
  }
  // The releases' manifest, read whatever the channel said: its answer
  // comes to onTrialRelease (onChecked, onFailed).
  if (source.keys.trimmed().isEmpty()) {
    qInfo() << "Update check: this build has no release key, so no release is looked for";
    onTrialRelease(nullptr);
    return;
  }
  m_client->check(UpdateSettings::Channel::Stable, QString());
}

void UpdateController::onTrialRelease(const UpdateOffer* release) {
  const UpdateSource& source = m_client->source();
  m_state = State::Idle;
  if (release != nullptr && !release->version.isEmpty() && !release->expired &&
      updates::trial_release_since(rustStr(release->version.toUtf8()), rustStr(m_trial.base.toUtf8()),
                                   rustStr(source.currentVersion.toUtf8()))) {
    m_trial.release = release->version;
    m_trial.releasePage = release->notes;
  }
  UpdateSettings settings = UpdateSettings::load();
  if (m_trial.error.isEmpty()) {
    settings.lastCheck = QDateTime::currentDateTimeUtc();
    settings.save();
  }
  m_offer = m_trial.offer;
  QString line = QStringLiteral("Update check: trial channel %1: %2")
                     .arg(source.trialChannel, m_trial.error.isEmpty() ? m_trial.state : QStringLiteral("failed"));
  if (!m_trial.offer.version.isEmpty()) {
    line += QStringLiteral(", MitCad %1 (%2)").arg(m_trial.offer.version, m_trial.offer.status);
  }
  if (m_trial.withdrawn) {
    line += QStringLiteral(", this version withdrawn");
  }
  if (!m_trial.release.isEmpty()) {
    line += QStringLiteral(", release %1").arg(m_trial.release);
  }
  qInfo().noquote() << line;

  const TrialNoticeContext context = trialContext();
  const TrialNotice notice = trialNotice(m_trial, context);
  if (context.hint && notice.show == TrialNotice::Show::Offer && !notice.releaseOnly) {
    settings.hintShown = true;
    settings.save();
  }
  showTrialNotice(notice);
}

void UpdateController::showTrialNotice(const TrialNotice& notice) {
  m_trialReleaseOnly = notice.releaseOnly;
  switch (notice.show) {
  case TrialNotice::Show::Nothing:
    m_row->hide();
    break;
  case TrialNotice::Show::Offer:
    m_row->showOffer(notice.text, notice.install, notice.skip, notice.actions, notice.notes);
    break;
  case TrialNotice::Show::Message:
    m_row->showMessage(notice.text, notice.level, false, notice.actions);
    break;
  }
}

void UpdateController::skipTrial() {
  UpdateSettings settings = UpdateSettings::load();
  if (m_trialReleaseOnly) {
    settings.skippedRelease = m_trial.release;
  } else {
    settings.skippedVersion = m_offer.version;
  }
  settings.save();
  qInfo().noquote() << "Update: skipping MitCad" << (m_trialReleaseOnly ? m_trial.release : m_offer.version);
  m_row->hide();
}

void UpdateController::showTrialNotes() {
  ReleaseNotesList list;
  ReleaseNoteEntry entry;
  entry.version = m_offer.version;
  entry.date = m_offer.date;
  entry.body = m_trial.notes;
  list.releases.append(entry);
  showNotesWindow(list, QApplication::activeWindow());
}

void UpdateController::onTrialAction(const QString& id) {
  qInfo().noquote() << "Update action:" << id;
  if (id == QLatin1String(kTrialSignIn)) {
    if (m_state != State::Idle || !m_host.trialCloud.signIn) {
      return;
    }
    if (m_host.trialCloud.signIn()) {
      checkNow();
    }
  } else if (id == QLatin1String(kTrialPage)) {
    openExternalUrl(QUrl(!m_trial.page.isEmpty() ? m_trial.page
                                                 : trialIdentity()->cloudAddress + QStringLiteral("/account/trials")));
  } else if (id == QLatin1String(kTrialRelease)) {
    openExternalUrl(QUrl(!m_trial.releasePage.isEmpty() ? m_trial.releasePage : QString::fromLatin1(kAllReleasesUrl)));
  }
}

bool UpdateController::askUntested() {
  qInfo().noquote() << QStringLiteral("Update question: MitCad %1 is untested").arg(m_offer.version);
  QMessageBox box(QMessageBox::Question, tr("MitCad"), untestedQuestion(m_offer.version), QMessageBox::NoButton,
                  QApplication::activeWindow());
  box.setInformativeText(untestedExplanation());
  QPushButton* accept = box.addButton(tr("&Get Untested Builds"), QMessageBox::AcceptRole);
  QPushButton* cancel = box.addButton(QMessageBox::Cancel);
  box.setDefaultButton(cancel);
  box.setEscapeButton(cancel);
  prepareModal(&box);
  execDialog(&box);
  const bool accepted = box.clickedButton() == accept;
  qInfo() << (accepted ? "Update: untested builds accepted" : "Update: untested builds declined");
  return accepted;
}

void UpdateController::installTrial() {
  if (m_trial.untested && !UpdateSettings::load().untestedBuilds) {
    consentAndLink();
    return;
  }
  linkTrial(false);
}

void UpdateController::consentAndLink() {
  // The row keeps the offer while the question is open. Another window's
  // Install may not start a second one.
  if (m_asking) {
    return;
  }
  m_asking = true;
  const bool accepted = askUntested();
  m_asking = false;
  if (!accepted || m_state != State::Idle) {
    return;
  }
  m_state = State::Downloading;
  m_row->showProgress(tr("Downloading MitCad %1…").arg(m_offer.version), 0, m_offer.size);
  const int run = ++m_trialRun;
  m_host.trialCloud.run({{QStringLiteral("cmd"), QStringLiteral("trial_consent")},
                         {QStringLiteral("channel"), m_client->source().trialChannel}},
                        [this, run](const QJsonObject& answer) {
                          if (run != m_trialRun || m_state != State::Downloading) {
                            return;
                          }
                          if (trialRefused(answer)) {
                            return;
                          }
                          UpdateSettings settings = UpdateSettings::load();
                          settings.untestedBuilds = true;
                          settings.save();
                          m_state = State::Idle;
                          linkTrial(true);
                        });
}

bool UpdateController::trialRefused(const QJsonObject& answer) {
  if (cloudErrorClass(answer).isEmpty() && answer.value(QStringLiteral("state")).toString() == QLatin1String("ok")) {
    return false;
  }
  if (!cloudErrorClass(answer).isEmpty() && cloudErrorClass(answer) != QLatin1String("sign_in_ended")) {
    onFailed(cloudErrorText(answer));
    return true;
  }
  QJsonObject refusal = answer;
  if (!cloudErrorClass(answer).isEmpty()) {
    refusal = QJsonObject{{QStringLiteral("state"), QStringLiteral("signed_out")}};
  }
  m_state = State::Idle;
  m_trial.page = refusal.value(QStringLiteral("page")).toString();
  qInfo().noquote() << QStringLiteral("Update: the trial channel gave no file: %1")
                           .arg(refusal.value(QStringLiteral("state")).toString());
  showTrialNotice(trialLinkRefused(refusal, trialContext(), m_offer.version));
  return true;
}

void UpdateController::linkTrial(bool consented) {
  m_state = State::Downloading;
  m_loggedTenths = -1;
  m_row->showProgress(tr("Downloading MitCad %1…").arg(m_offer.version), 0, m_offer.size);
  const int run = ++m_trialRun;
  m_host.trialCloud.run(
      {{QStringLiteral("cmd"), QStringLiteral("trial_link")},
       {QStringLiteral("channel"), m_client->source().trialChannel},
       {QStringLiteral("build"), m_trial.build},
       {QStringLiteral("platform"), m_client->source().platform}},
      [this, run, consented](const QJsonObject& answer) {
        if (run != m_trialRun || m_state != State::Downloading) {
          return;
        }
        if (!consented && answer.value(QStringLiteral("state")).toString() == QLatin1String("untested_consent")) {
          // Turned off again on the account's page: asked anew.
          m_state = State::Idle;
          consentAndLink();
          if (m_state == State::Idle) {
            showTrialNotice(trialNotice(m_trial, trialContext()));
          }
          return;
        }
        if (trialRefused(answer)) {
          return;
        }
        // The size and the SHA-256 stay the signed manifest's.
        m_offer.url = answer.value(QStringLiteral("url")).toString();
        m_client->download(m_offer, m_installation.downloadPath(m_offer.version));
      });
}

} // namespace mitcad
