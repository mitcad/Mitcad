// SPDX-License-Identifier: MIT
#pragma once

// What a trial version's update check found (mitcad#5973, docs/updates.md
// "Trial versions"), and how the update notice tells it: the channel's
// newest build, why the channel gives none (not signed in, no longer a
// member, closed, the terms not accepted), the running build withdrawn, and
// a release newer than the one the trial was made from. The answers are
// core/cloud's (`trial_manifest`, `trial_link`), the offer core/update's
// (trial_check), which has verified it with the trial key. Plain Qt Core,
// so that the unit tests read the notice's text without a window.

#include <QJsonObject>
#include <QList>
#include <QString>

#include "UpdateOffer.hpp"
#include "framework/NoticeLevel.hpp"

namespace mitcad {

// What a button of the notice besides its own does; its id for the row's
// signal and the tests.
struct UpdateAction {
  QString id;
  QString label;
  QString tip;

  friend bool operator==(const UpdateAction& a, const UpdateAction& b) { return a.id == b.id && a.label == b.label; }
};

// The trial actions' ids.
inline constexpr char kTrialSignIn[] = "sign-in";
inline constexpr char kTrialPage[] = "trial-page";
inline constexpr char kTrialRelease[] = "release-page";

struct TrialCheck {
  // Why the check failed, in words ("" it did not).
  QString error;
  // The channel's answer: "ok", or core/cloud's state of a refusal.
  QString state;
  // The service's page of the trial terms (state "terms").
  QString page;

  // The channel's newest build for this platform; its version empty when it
  // has none. Its address comes from `trial_link` at Install.
  UpdateOffer offer;
  QString build;
  bool untested = false;
  // The release it was made from.
  QString base;
  // Its notes, Markdown.
  QString notes;

  // The running build was withdrawn, with the reason given ("" none).
  bool withdrawn = false;
  QString withdrawnReason;

  // A release newer than the trial's base ("" none), and its page.
  QString release;
  QString releasePage;

  // The offer and the running build's state of trial_check's JSON.
  void read(const QJsonObject& answer);
};

// What the notice depends on besides the check.
struct TrialNoticeContext {
  QString channel;
  QString current;
  // The user asked (Check for Updates).
  bool manual = false;
  bool canInstall = false;
  // Installed for all users: never updated by itself.
  bool allUsers = false;
  // The release "Skip This Version" chose.
  QString skippedRelease;
  // The notice also tells where checks are turned off.
  bool hint = false;
};

struct TrialNotice {
  enum class Show { Nothing, Offer, Message };
  Show show = Show::Nothing;
  // An offer's rich text, every value from the network escaped; a
  // message's plain text.
  QString text;
  NoticeLevel level = NoticeLevel::Information;
  // An offer's buttons.
  bool notes = false;
  bool install = false;
  bool skip = false;
  // The offer is the release alone: Skip This Version skips that.
  bool releaseOnly = false;
  QList<UpdateAction> actions;
};

TrialNotice trialNotice(const TrialCheck& check, const TrialNoticeContext& context);

// Why the build could not be fetched after all (`trial_link`'s answer other
// than "ok" and "untested_consent"): a message with its action.
TrialNotice trialLinkRefused(const QJsonObject& answer, const TrialNoticeContext& context, const QString& version);

// The question before an untested build is installed: its text and what it
// means.
QString untestedQuestion(const QString& version);
QString untestedExplanation();

} // namespace mitcad
