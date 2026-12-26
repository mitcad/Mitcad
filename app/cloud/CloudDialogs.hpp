// SPDX-License-Identifier: MIT
#pragma once

// The dialogs of MitCad Cloud projects (mitcad#1957), shared Qt on every
// platform, after the MitCad Cloud design's app screens:
//
//   A1  Sign In to MitCad Cloud: the browser opens the service's sign-in;
//       MitCad waits for its answer on this computer's loopback address.
//   A2  Open from MitCad Cloud: spaces, folders and projects the user can
//       read, Shared with you, entries without access marked "No access".
//   A3  New Project in MitCad Cloud (group, folder, license, name), where
//       the Start page's add card cannot show. (Move Project to MitCad
//       Cloud, mitcad#2486, and Publish Design to MitCad Cloud,
//       mitcad#2480, ask their details on the Start page's add card:
//       files/StartAddCard.hpp.)
//   A5  Someone saved first: the whole file's choices (keep mine as the
//       newest, take theirs keeping mine as a copy, save mine as a new
//       file); the same dialog for a file deleted or no longer editable.
//   A11 Rights…: who has access and why; a Manager adds or removes a
//       person's grant.
//
// Every dialog logs what it shows and its controls' places ("Cloud
// sign-in Open Browser to Sign In at x,y") for the UI tests, never ids or
// tokens.

#include <optional>

#include <QJsonObject>
#include <QString>
#include <QVector>

#include "SpaceData.hpp"

class QWidget;

namespace mitcad {

// A1: signs in to `service`; the answer of sign_in_wait (its "account"
// and "session"), or nothing when the user gave up.
std::optional<QJsonObject> askCloudSignIn(QWidget* parent, const QString& service);

// A2: what to open, from the service's spaces and Shared with you.
struct CloudChoice {
  QString id;
  QString kind; // "project" or "file"
  QString name;
  QString space; // the space's name ("" for Shared with you)
};
std::optional<CloudChoice> askCloudOpen(QWidget* parent, const QString& service, const QString& account);

// A3: where the new project goes. `license` only for a personal (free)
// space.
struct CloudNewProject {
  QString parentId; // the space's root or a folder
  QString space;
  QString spaceKind; // "personal" or "organisation"
  // Where it goes for people: the group and folder ("My public projects ›
  // Garden"; mitcad#2467, the notice after the move).
  QString where;
  QString name;
  QString license; // an SPDX id (the service's `licence`)
};
std::optional<CloudNewProject> askCloudNewProject(QWidget* parent, const QString& service);

// A5: the choice for a held upload (`waiting`, an entry of the status's
// "waiting"): "keep_mine", "take_theirs", "save_copy" or "keep_local"
// (CloudChoice.hpp says which are offered).
std::optional<QString> askCloudChoice(QWidget* parent, const QJsonObject& waiting);

// A11: who has access to `path` of the working copy at `root` ("" the
// project) and why; a Manager changes grants here.
void showCloudRights(QWidget* parent, const QString& root, const QString& path);

// The licenses a public project may take (mitcad#2336, the add card of New
// Public Project… and Make Public…): the SPDX id, its name for people and
// what it allows in words, CC BY 4.0 first.
struct CloudLicence {
  QString id;
  QString name;
  QString words;
};
QVector<CloudLicence> cloudLicences();

// Make Public… (mitcad#2336): a private project made public asks for its
// license, with the notice of a new public project; the chosen SPDX id, or
// nothing (Keep It Private).
std::optional<QString> askCloudMakePublic(QWidget* parent, const QString& name);

} // namespace mitcad
