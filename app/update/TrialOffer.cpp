// SPDX-License-Identifier: MIT
#include "TrialOffer.hpp"

#include <QCoreApplication>
#include <QStringList>

namespace mitcad {
namespace {

struct Text {
  Q_DECLARE_TR_FUNCTIONS(TrialOffer)
};

UpdateAction signInAction() {
  return {QString::fromLatin1(kTrialSignIn), Text::tr("Sign &In…"), Text::tr("Signs in to MitCad Cloud and checks again")};
}

UpdateAction termsAction() {
  return {QString::fromLatin1(kTrialPage), Text::tr("Open Trial &Terms"),
          Text::tr("Opens the page where the trial terms are accepted")};
}

UpdateAction trialsAction() {
  return {QString::fromLatin1(kTrialPage), Text::tr("Open &Trial Versions"),
          Text::tr("Opens your trial versions in MitCad Cloud")};
}

UpdateAction releaseAction() {
  return {QString::fromLatin1(kTrialRelease), Text::tr("Open Release &Page"),
          Text::tr("Opens the page of MitCad's releases")};
}

// The channel gives nothing: why, and what helps. False for a state that
// is no refusal.
bool refusal(const QString& state, const QString& channel, QString& text, NoticeLevel& level,
             QList<UpdateAction>& actions) {
  level = NoticeLevel::Information;
  if (state == QLatin1String("signed_out")) {
    text = Text::tr("Sign in to MitCad Cloud to get newer trial versions of the channel %1.").arg(channel);
    actions << signInAction();
  } else if (state == QLatin1String("installation")) {
    text = Text::tr("MitCad Cloud is connected without an account. Sign in with an account to get newer trial versions "
                    "of the channel %1.")
               .arg(channel);
    actions << signInAction();
  } else if (state == QLatin1String("not_member")) {
    level = NoticeLevel::Warning;
    text = Text::tr("Your account is not a member of the trial channel %1, or the channel has been removed. This trial "
                    "version gets no newer versions.")
               .arg(channel);
    actions << releaseAction();
  } else if (state == QLatin1String("closed")) {
    level = NoticeLevel::Warning;
    text = Text::tr("The trial channel %1 is closed. This trial version gets no newer versions.").arg(channel);
    actions << releaseAction();
  } else if (state == QLatin1String("terms")) {
    text = Text::tr("Accept the trial terms in MitCad Cloud to get newer trial versions of the channel %1.").arg(channel);
    actions << termsAction();
  } else if (state == QLatin1String("terms_unset")) {
    text = Text::tr("MitCad Cloud gives no trial versions yet, as its trial terms have not been published.");
  } else {
    return false;
  }
  return true;
}

QString withdrawnText(const QString& reason) {
  const QString text = Text::tr("This trial version has been withdrawn, so do not rely on it for designs you need.");
  return reason.isEmpty() ? text : text + QLatin1Char(' ') + Text::tr("The reason: %1").arg(reason);
}

QString releaseText(const QString& release) {
  return Text::tr("MitCad %1 has been released since this trial version was made.").arg(release);
}

QString html(const QString& plain) { return plain.toHtmlEscaped(); }

} // namespace

void TrialCheck::read(const QJsonObject& answer) {
  offer.status = answer.value(QStringLiteral("status")).toString();
  offer.version = answer.value(QStringLiteral("version")).toString();
  offer.date = answer.value(QStringLiteral("date")).toString();
  offer.expires = answer.value(QStringLiteral("expires")).toString();
  offer.expired = answer.value(QStringLiteral("expired")).toBool();
  offer.prerelease = true;
  const QJsonObject asset = answer.value(QStringLiteral("asset")).toObject();
  offer.hasDownload = !asset.isEmpty();
  offer.size = static_cast<qint64>(asset.value(QStringLiteral("size")).toDouble());
  offer.sha256 = asset.value(QStringLiteral("sha256")).toString();
  offer.manifest = answer.value(QStringLiteral("manifest")).toString().toUtf8();
  build = answer.value(QStringLiteral("build")).toString();
  untested = answer.value(QStringLiteral("kind")).toString() == QLatin1String("untested");
  base = answer.value(QStringLiteral("base")).toString();
  notes = answer.value(QStringLiteral("notes")).toString();
  const QJsonObject running = answer.value(QStringLiteral("running")).toObject();
  withdrawn = running.value(QStringLiteral("state")).toString() == QLatin1String("withdrawn");
  withdrawnReason = running.value(QStringLiteral("reason")).toString().trimmed();
}

TrialNotice trialNotice(const TrialCheck& check, const TrialNoticeContext& context) {
  TrialNotice notice;
  const bool answered = check.error.isEmpty() && check.state == QLatin1String("ok");
  // A release the user skipped is told of again only when asked.
  const bool release = !check.release.isEmpty() && (context.manual || check.release != context.skippedRelease);
  const bool newer = answered && !check.offer.version.isEmpty() && check.offer.version != context.current &&
                     (check.offer.status == QLatin1String("available") ||
                      check.offer.status == QLatin1String("skipped") || check.offer.expired);
  const bool skipped = check.offer.status == QLatin1String("skipped");
  // What an automatic check offers can be installed or fetched now.
  const bool offered = newer && (context.manual || (!skipped && !check.offer.expired && check.offer.hasDownload));

  if (offered) {
    notice.show = TrialNotice::Show::Offer;
    notice.notes = true;
    notice.install = context.canInstall && check.offer.hasDownload && !check.offer.expired;
    notice.skip = check.offer.hasDownload;
    QStringList parts;
    parts << Text::tr("<b>MitCad %1</b> of %2 is available (this is %3).")
                 .arg(html(check.offer.version), html(check.offer.date), html(context.current));
    parts << (check.untested ? Text::tr("It is an untested build of the trial channel %1.")
                             : Text::tr("It is a pre-release build of the trial channel %1."))
                 .arg(html(context.channel));
    if (check.offer.expired) {
      parts << Text::tr("Its update information expired on %1, so MitCad does not install it; if that date has not "
                        "passed, check the date of this computer.")
                   .arg(html(check.offer.expires));
    } else if (!check.offer.hasDownload) {
      parts << Text::tr("There is no download for this computer yet.");
    } else if (context.allUsers) {
      parts << Text::tr("This trial version is installed for all users and does not update itself. Reinstall it for "
                        "yourself only to get updates.");
      notice.actions << trialsAction();
    } else if (!context.canInstall) {
      parts << Text::tr("Download it from your trial versions in MitCad Cloud.");
      notice.actions << trialsAction();
    }
    if (skipped) {
      parts << Text::tr("You skipped this version.");
    }
    if (check.withdrawn) {
      parts << html(withdrawnText(check.withdrawnReason));
    }
    if (release) {
      parts << html(releaseText(check.release));
      notice.actions << releaseAction();
    }
    if (context.hint) {
      parts << Text::tr("MitCad checks for updates once a day; Tools › Preferences turns that off.");
    }
    notice.text = parts.join(QLatin1Char(' '));
    return notice;
  }

  QString text;
  if (!check.error.isEmpty()) {
    // An automatic check says nothing of a failure.
    if (context.manual) {
      text = Text::tr("The update check failed: %1").arg(check.error);
      notice.level = NoticeLevel::Error;
    }
  } else {
    refusal(check.state, context.channel, text, notice.level, notice.actions);
  }
  if (answered && check.withdrawn) {
    text = withdrawnText(check.withdrawnReason);
    notice.level = NoticeLevel::Warning;
  }

  if (text.isEmpty() && release) {
    // The release alone: it can be skipped.
    notice.show = TrialNotice::Show::Offer;
    notice.releaseOnly = true;
    notice.skip = true;
    notice.text = html(releaseText(check.release)) + QLatin1Char(' ') +
                  Text::tr("Get it from its release page; it is installed beside this trial version.");
    notice.actions << releaseAction();
    return notice;
  }
  if (text.isEmpty()) {
    if (context.manual) {
      notice.show = TrialNotice::Show::Message;
      notice.level = NoticeLevel::Success;
      notice.text = Text::tr("MitCad %1 is the newest version of the trial channel %2.").arg(context.current, context.channel);
    }
    return notice;
  }
  notice.show = TrialNotice::Show::Message;
  if (release) {
    text += QLatin1Char(' ') + releaseText(check.release);
    if (!notice.actions.contains(releaseAction())) {
      notice.actions << releaseAction();
    }
  }
  notice.text = text;
  return notice;
}

TrialNotice trialLinkRefused(const QJsonObject& answer, const TrialNoticeContext& context, const QString& version) {
  TrialNotice notice;
  notice.show = TrialNotice::Show::Message;
  const QString state = answer.value(QStringLiteral("state")).toString();
  if (refusal(state, context.channel, notice.text, notice.level, notice.actions)) {
    return notice;
  }
  notice.level = NoticeLevel::Error;
  if (state == QLatin1String("withdrawn")) {
    const QString reason = answer.value(QStringLiteral("reason")).toString().trimmed();
    notice.text = Text::tr("MitCad %1 was not installed: it has been withdrawn.").arg(version);
    if (!reason.isEmpty()) {
      notice.text += QLatin1Char(' ') + Text::tr("The reason: %1").arg(reason);
    }
  } else if (state == QLatin1String("gone")) {
    notice.text = Text::tr("MitCad %1 was not installed: the trial channel no longer has it. Check for updates again.")
                      .arg(version);
  } else {
    notice.text = Text::tr("MitCad %1 was not installed: MitCad Cloud gave an answer this MitCad does not know.")
                      .arg(version);
  }
  return notice;
}

QString untestedQuestion(const QString& version) {
  return Text::tr("MitCad %1 is an untested build. Do you want untested builds of this trial channel?").arg(version);
}

QString untestedExplanation() {
  return Text::tr("An untested build was made without running its tests. It can fail or damage a design, so keep copies "
                  "of the designs you need. MitCad asks this once; your trial versions in MitCad Cloud turn untested "
                  "builds off again.");
}

} // namespace mitcad
