// SPDX-License-Identifier: MIT
// A trial version's updates as the notice tells them (mitcad#5973,
// update/TrialOffer.hpp): a newer build offered with its date and kind, the
// states of a channel that gives none in words with what helps, the running
// build withdrawn (a warning), a release newer than the trial's base
// (linked, never installed), what an automatic check leaves unsaid; the
// notice's extra buttons in every window's bar; a trial installed for all
// users, which never updates itself; and the names a trial has of its own.
#include "UnitTests.hpp"
#include "cloud/LinkScheme.hpp"
#include "framework/AppSettings.hpp"
#include "framework/DesktopEntry.hpp"
#include "framework/TrialIdentity.hpp"
#include "mcp/AssistantSetup.hpp"
#include "update/TrialOffer.hpp"
#include "update/UpdateInstaller.hpp"
#include "update/UpdateNotice.hpp"
#include "update/UpdateRow.hpp"

#include <cstdio>
#include <optional>

#include <QFile>
#include <QFileInfo>
#include <QDir>
#include <QIODevice>
#include <QJsonObject>
#include <QMainWindow>
#include <QObject>
#include <QPushButton>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QToolBar>

namespace {

using mitcad::TrialCheck;
using mitcad::TrialNotice;
using mitcad::TrialNoticeContext;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "trial_offer.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const QString kCurrent = QStringLiteral("0.95.0-simulation.20261221.1");
const QString kNewer = QStringLiteral("0.95.0-simulation.20261222.1");

TrialNoticeContext context(bool manual) {
  TrialNoticeContext made;
  made.channel = QStringLiteral("simulation");
  made.current = kCurrent;
  made.manual = manual;
  made.canInstall = true;
  return made;
}

// core/update's answer (trial_check) with a newer build.
QJsonObject answer(const QString& status, const QString& kind) {
  return {{QStringLiteral("status"), status},
          {QStringLiteral("build"), QStringLiteral("b1")},
          {QStringLiteral("version"), status == QLatin1String("current") ? kCurrent : kNewer},
          {QStringLiteral("date"), QStringLiteral("2026-12-22")},
          {QStringLiteral("expires"), QStringLiteral("2027-01-21")},
          {QStringLiteral("expired"), false},
          {QStringLiteral("kind"), kind},
          {QStringLiteral("base"), QStringLiteral("0.94.0")},
          {QStringLiteral("notes"), QStringLiteral("- Loads")},
          {QStringLiteral("manifest"), QStringLiteral("{}")},
          {QStringLiteral("asset"), QJsonObject{{QStringLiteral("name"), QStringLiteral("trial")},
                                                {QStringLiteral("size"), 1234},
                                                {QStringLiteral("sha256"), QStringLiteral("ab")}}},
          {QStringLiteral("running"), QJsonObject{{QStringLiteral("state"), QStringLiteral("published")}}}};
}

TrialCheck checked(const QString& status, const QString& kind = QStringLiteral("prerelease")) {
  TrialCheck found;
  found.state = QStringLiteral("ok");
  found.read(answer(status, kind));
  return found;
}

TrialCheck refused(const char* state) {
  TrialCheck found;
  found.state = QString::fromLatin1(state);
  return found;
}

QStringList actionsOf(const TrialNotice& notice) {
  QStringList ids;
  for (const mitcad::UpdateAction& action : notice.actions) {
    ids << action.id;
  }
  return ids;
}

void offers() {
  const TrialCheck newer = checked(QStringLiteral("available"));
  CHECK(newer.build == QStringLiteral("b1"));
  CHECK(newer.offer.size == 1234 && newer.offer.sha256 == QStringLiteral("ab"));
  CHECK(newer.base == QStringLiteral("0.94.0") && newer.notes == QStringLiteral("- Loads"));
  for (const bool manual : {false, true}) {
    const TrialNotice notice = mitcad::trialNotice(newer, context(manual));
    CHECK(notice.show == TrialNotice::Show::Offer);
    CHECK(notice.notes && notice.install && notice.skip && !notice.releaseOnly);
    CHECK(notice.actions.isEmpty());
    CHECK(notice.text == QStringLiteral("<b>MitCad %1</b> of 2026-12-22 is available (this is %2). It is a "
                                        "pre-release build of the trial channel simulation.")
                             .arg(kNewer, kCurrent));
  }
  const TrialNotice untested =
      mitcad::trialNotice(checked(QStringLiteral("available"), QStringLiteral("untested")), context(false));
  CHECK(untested.text.contains(QStringLiteral("It is an untested build")));
  CHECK(mitcad::untestedQuestion(kNewer).contains(kNewer));

  // Skipped: said only when asked.
  const TrialCheck skipped = checked(QStringLiteral("skipped"));
  CHECK(mitcad::trialNotice(skipped, context(false)).show == TrialNotice::Show::Nothing);
  CHECK(mitcad::trialNotice(skipped, context(true)).text.contains(QStringLiteral("You skipped this version.")));

  // Its manifest expired: never installed, and an automatic check is quiet.
  TrialCheck expired = checked(QStringLiteral("available"));
  expired.offer.status = QStringLiteral("current");
  expired.offer.expired = true;
  CHECK(mitcad::trialNotice(expired, context(false)).show == TrialNotice::Show::Nothing);
  const TrialNotice told = mitcad::trialNotice(expired, context(true));
  CHECK(told.show == TrialNotice::Show::Offer && !told.install);
  CHECK(told.text.contains(QStringLiteral("expired on 2027-01-21")));

  // Up to date: an answer to who asked.
  const TrialCheck current = checked(QStringLiteral("current"));
  CHECK(mitcad::trialNotice(current, context(false)).show == TrialNotice::Show::Nothing);
  const TrialNotice newest = mitcad::trialNotice(current, context(true));
  CHECK(newest.show == TrialNotice::Show::Message && newest.level == mitcad::NoticeLevel::Success);

  // For all users: said why, and where to get it instead.
  TrialNoticeContext everyone = context(false);
  everyone.canInstall = false;
  everyone.allUsers = true;
  const TrialNotice reinstall = mitcad::trialNotice(newer, everyone);
  CHECK(!reinstall.install && reinstall.text.contains(QStringLiteral("Reinstall it for yourself only")));
  CHECK(actionsOf(reinstall) == QStringList(QString::fromLatin1(mitcad::kTrialPage)));

  // Values from the network are escaped.
  TrialCheck marked = newer;
  marked.offer.version = QStringLiteral("<i>9</i>");
  CHECK(mitcad::trialNotice(marked, context(false)).text.startsWith(QStringLiteral("<b>MitCad &lt;i&gt;9&lt;/i&gt;</b>")));
}

void states() {
  const struct {
    const char* state;
    const char* says;
    const char* action;
  } cases[] = {
      {"signed_out", "Sign in to MitCad Cloud", mitcad::kTrialSignIn},
      {"installation", "without an account", mitcad::kTrialSignIn},
      {"not_member", "not a member of the trial channel simulation", mitcad::kTrialRelease},
      {"closed", "The trial channel simulation is closed", mitcad::kTrialRelease},
      {"terms", "Accept the trial terms", mitcad::kTrialPage},
  };
  for (const auto& entry : cases) {
    // The daily check says them too: nothing newer would ever come.
    for (const bool manual : {false, true}) {
      const TrialNotice notice = mitcad::trialNotice(refused(entry.state), context(manual));
      CHECK(notice.show == TrialNotice::Show::Message);
      CHECK(notice.text.contains(QString::fromLatin1(entry.says)));
      CHECK(notice.level != mitcad::NoticeLevel::Error);
      CHECK(actionsOf(notice) == QStringList(QString::fromLatin1(entry.action)));
    }
  }
  CHECK(mitcad::trialNotice(refused("terms_unset"), context(true)).actions.isEmpty());

  // A failure: only who asked hears of it.
  TrialCheck failed;
  failed.error = QStringLiteral("the service could not be reached");
  CHECK(mitcad::trialNotice(failed, context(false)).show == TrialNotice::Show::Nothing);
  const TrialNotice error = mitcad::trialNotice(failed, context(true));
  CHECK(error.level == mitcad::NoticeLevel::Error);
  CHECK(error.text == QStringLiteral("The update check failed: the service could not be reached"));

  // The running build withdrawn: a warning with the reason, no block; with a
  // newer build it is said in the offer.
  TrialCheck withdrawn = checked(QStringLiteral("current"));
  withdrawn.withdrawn = true;
  withdrawn.withdrawnReason = QStringLiteral("It loses loads.");
  const TrialNotice warning = mitcad::trialNotice(withdrawn, context(false));
  CHECK(warning.show == TrialNotice::Show::Message && warning.level == mitcad::NoticeLevel::Warning);
  CHECK(warning.text.endsWith(QStringLiteral("The reason: It loses loads.")));
  TrialCheck replaced = checked(QStringLiteral("available"));
  replaced.withdrawn = true;
  const TrialNotice offer = mitcad::trialNotice(replaced, context(false));
  CHECK(offer.show == TrialNotice::Show::Offer && offer.text.contains(QStringLiteral("has been withdrawn")));

  // The file asked for at Install.
  const TrialNotice gone =
      mitcad::trialLinkRefused({{QStringLiteral("state"), QStringLiteral("gone")}}, context(true), kNewer);
  CHECK(gone.level == mitcad::NoticeLevel::Error && gone.text.contains(QStringLiteral("no longer has it")));
  const TrialNotice pulled = mitcad::trialLinkRefused(
      {{QStringLiteral("state"), QStringLiteral("withdrawn")}, {QStringLiteral("reason"), QStringLiteral("Bad.")}},
      context(true), kNewer);
  CHECK(pulled.text.contains(QStringLiteral("it has been withdrawn. The reason: Bad.")));
}

void releases() {
  TrialCheck newest = checked(QStringLiteral("current"));
  newest.release = QStringLiteral("0.95.0");
  const TrialNotice alone = mitcad::trialNotice(newest, context(false));
  CHECK(alone.show == TrialNotice::Show::Offer && alone.releaseOnly);
  CHECK(!alone.install && !alone.notes && alone.skip);
  CHECK(alone.text.contains(QStringLiteral("MitCad 0.95.0 has been released")));
  CHECK(actionsOf(alone) == QStringList(QString::fromLatin1(mitcad::kTrialRelease)));
  // Skipped: quiet until asked.
  TrialNoticeContext skipped = context(false);
  skipped.skippedRelease = QStringLiteral("0.95.0");
  CHECK(mitcad::trialNotice(newest, skipped).show == TrialNotice::Show::Nothing);
  skipped.manual = true;
  CHECK(mitcad::trialNotice(newest, skipped).releaseOnly);
  // Beside a newer build, and beside a state: one button to the release.
  TrialCheck both = checked(QStringLiteral("available"));
  both.release = QStringLiteral("0.95.0");
  const TrialNotice offer = mitcad::trialNotice(both, context(false));
  CHECK(offer.install && offer.text.contains(QStringLiteral("MitCad 0.95.0 has been released")));
  CHECK(actionsOf(offer) == QStringList(QString::fromLatin1(mitcad::kTrialRelease)));
  TrialCheck closed = refused("closed");
  closed.release = QStringLiteral("0.95.0");
  CHECK(actionsOf(mitcad::trialNotice(closed, context(false))) ==
        QStringList(QString::fromLatin1(mitcad::kTrialRelease)));
  TrialCheck out = refused("signed_out");
  out.release = QStringLiteral("0.95.0");
  CHECK(actionsOf(mitcad::trialNotice(out, context(false))) ==
        QStringList({QString::fromLatin1(mitcad::kTrialSignIn), QString::fromLatin1(mitcad::kTrialRelease)}));
}

QPushButton* buttonOf(QToolBar* bar, const QString& name) { return bar->findChild<QPushButton*>(name); }

void buttons() {
  mitcad::UpdateRow row;
  QStringList clicked;
  QObject::connect(&row, &mitcad::UpdateRow::actionClicked, &row, [&clicked](const QString& id) { clicked << id; });
  QMainWindow first;
  QMainWindow second;
  QToolBar* firstBar = row.attach(first);
  const TrialNotice notice = mitcad::trialNotice(refused("signed_out"), context(true));
  row.showMessage(notice.text, notice.level, false, notice.actions);
  // A window opened later has the button too.
  QToolBar* secondBar = row.attach(second);
  const QString name = QStringLiteral("updateNoticeAction-sign-in");
  for (QToolBar* bar : {firstBar, secondBar}) {
    QPushButton* signIn = buttonOf(bar, name);
    CHECK(signIn != nullptr);
    if (signIn != nullptr) {
      CHECK(!signIn->isHidden());
      signIn->click();
    }
  }
  CHECK(clicked == QStringList({QStringLiteral("sign-in"), QStringLiteral("sign-in")}));
  // Gone with the message.
  row.showProgress(QStringLiteral("Checking for updates…"), 0, 0);
  CHECK(buttonOf(firstBar, name) == nullptr && buttonOf(secondBar, name) == nullptr);
  // The release alone: no Release Notes, no Install.
  row.showOffer(QStringLiteral("text"), false, true, {}, false);
  QPushButton* notes = buttonOf(firstBar, QStringLiteral("updateNoticeReleaseNotes"));
  CHECK(notes != nullptr && notes->isHidden());
}

void installation() {
  using mitcad::Installation;
  Installation everyone;
  everyone.kind = Installation::Kind::WindowsInstaller;
  everyone.allUsers = true;
  Installation release = everyone;
  CHECK(!mitcad::restrictTrialInstallation(release, false) && release.canInstall());
  CHECK(mitcad::restrictTrialInstallation(everyone, true));
  CHECK(!everyone.canInstall() && everyone.allUsers);
  Installation own;
  own.kind = Installation::Kind::WindowsInstaller;
  CHECK(!mitcad::restrictTrialInstallation(own, true) && own.canInstall());
  Installation appImage;
  appImage.kind = Installation::Kind::AppImage;
  CHECK(!mitcad::restrictTrialInstallation(appImage, true) && appImage.canInstall());
}

bool write(const QString& path, const QByteArray& content) {
  QDir().mkpath(QFileInfo(path).absolutePath());
  QFile file(path);
  return file.open(QIODevice::WriteOnly) && file.write(content) == content.size();
}

QString read(const QString& path) {
  QFile file(path);
  return file.open(QIODevice::ReadOnly) ? QString::fromUtf8(file.readAll()) : QString();
}

// A trial's desktop file beside the release's, which stays as it was, with
// the MIME type and the thumbnailer.
void desktopFiles() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  const QDir appDir(folder.filePath(QStringLiteral("AppDir/usr/share")));
  const QDir data(folder.filePath(QStringLiteral("data")));
  // With comments about its types and links, as the packaged one has.
  const QByteArray bundled = "# MimeType lists the types MitCad opens and the scheme of its\n# links, x-scheme-handler/mitcad.\n"
                             "[Desktop Entry]\nType=Application\nName=MitCad\nExec=mitcad -- %u\nIcon=mitcad\n"
                             "StartupWMClass=Mitcad\nMimeType=application/x-mitcad;x-scheme-handler/mitcad;\n";
  const QByteArray releases = "[Desktop Entry]\nName=MitCad\nExec=/opt/release\n";
  const QString icon = QStringLiteral("icons/hicolor/64x64/apps/mitcad.png");
  CHECK(write(appDir.filePath(QStringLiteral("applications/mitcad.desktop")), bundled));
  CHECK(write(appDir.filePath(QStringLiteral("mime/packages/mitcad.xml")), "<mime/>"));
  CHECK(write(appDir.filePath(QStringLiteral("thumbnailers/mitcad.thumbnailer")), "[Thumbnailer Entry]"));
  CHECK(write(appDir.filePath(icon), "trial"));
  CHECK(write(data.filePath(QStringLiteral("applications/mitcad.desktop")), releases));
  CHECK(write(data.filePath(icon), "release"));
  const mitcad::DesktopIntegration done = mitcad::integrateTrialAppImage(
      QStringLiteral("/home/user/Trial.AppImage"), folder.filePath(QStringLiteral("AppDir")), data.path(), kCurrent,
      QStringLiteral("simulation"), QStringLiteral("MitCad Trial simulation"));
  CHECK(done.error.isEmpty());
  CHECK(done.written.size() == 1);
  const QString entry = read(data.filePath(QStringLiteral("applications/mitcad-trial-simulation.desktop")));
  CHECK(entry.startsWith(QStringLiteral("[Desktop Entry]\n")));
  CHECK(entry.contains(QStringLiteral("Name=MitCad Trial — simulation\n")));
  CHECK(entry.contains(QStringLiteral("StartupWMClass=MitCad Trial simulation\n")));
  CHECK(entry.contains(QStringLiteral("/home/user/Trial.AppImage")));
  CHECK(!entry.contains(QStringLiteral("MimeType")) && !entry.contains(QStringLiteral("x-scheme-handler")));
  CHECK(read(data.filePath(QStringLiteral("applications/mitcad.desktop"))) == QString::fromUtf8(releases));
  CHECK(read(data.filePath(icon)) == QStringLiteral("release"));
  CHECK(!QFileInfo::exists(data.filePath(QStringLiteral("mime/packages/mitcad.xml"))));
  CHECK(!QFileInfo::exists(data.filePath(QStringLiteral("thumbnailers/mitcad.thumbnailer"))));
}

// The names a trial has of its own; an ordinary MitCad's stay.
void names() {
  using mitcad::mcp::AssistantClient;
  const std::optional<mitcad::TrialIdentity> before = mitcad::trialIdentity();
  mitcad::setTrialIdentity(std::nullopt);
  const QString release = mitcad::storedApplicationName();
  const QString releaseKeychain = mitcad::keychainServiceName(QStringLiteral("MitCad Cloud"));
  CHECK(mitcad::desktopFileName() == QStringLiteral("mitcad"));
  CHECK(mitcad::mcp::assistantServerName(AssistantClient::ClaudeCode) == QStringLiteral("mitcad"));
  CHECK(mitcad::mcp::assistantServerName(AssistantClient::Codex) == QStringLiteral("mitcad-desktop"));
  CHECK(mitcad::links::runBlocker(false, false, false, false).isEmpty());

  mitcad::TrialIdentity trial;
  trial.channel = QStringLiteral("simulation");
  trial.version = kCurrent;
  trial.kind = QStringLiteral("prerelease");
  trial.storedName = QStringLiteral("MitCad Trial simulation");
  mitcad::setTrialIdentity(trial);
  CHECK(mitcad::storedApplicationName() == trial.storedName && release != trial.storedName);
  CHECK(mitcad::keychainServiceName(QStringLiteral("MitCad Cloud")) != releaseKeychain);
  CHECK(mitcad::desktopFileName() == QStringLiteral("mitcad-trial-simulation"));
  CHECK(mitcad::mcp::assistantServerName(AssistantClient::ClaudeCode) == QStringLiteral("mitcad-trial-simulation"));
  CHECK(mitcad::mcp::assistantServerName(AssistantClient::Codex) == QStringLiteral("mitcad-trial-simulation"));
  // The trial never asks to take over MitCad Cloud links.
  CHECK(mitcad::links::runBlocker(false, false, false, false) == QStringLiteral("a trial version"));
  mitcad::setTrialIdentity(before);
}

} // namespace

int trialOfferTests() {
  offers();
  states();
  releases();
  buttons();
  installation();
  desktopFiles();
  names();
  return failures;
}
MITCAD_UNIT_TEST(trialOfferTests);
