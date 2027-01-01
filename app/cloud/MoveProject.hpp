// SPDX-License-Identifier: MIT
#pragma once

// Move Project to MitCad Cloud… (mitcad#2467), the parts in Qt Core
// (app.unit): what of a local project goes, and the words a person reads
// about it. The whole project goes, but only its designs (`*.mitcad`) are
// uploaded, as the core's `create_project` with `source` takes them
// (core/cloud/src/workcopy.rs, `is_moved_path`); every other file of the
// folder (`.gitignore`, `.gitattributes`, notes, exports) stays on this
// computer. Of the project's own `.mitcad/` folder its marker, picture and
// stores go and are not listed; the marks of its releases stay, which the
// form says (mitcad#6480). The form is the Start page's add card in its
// move form (mitcad#2486, files/StartAddCard.hpp), the notice after the
// move CloudController.cpp's band.
//
// The words never carry an id or a path beyond the project's own name, its
// designs' names and their folders.

#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

#include "SpaceData.hpp"

namespace mitcad::moving {

// What a local project holds, as the move takes it.
struct Listing {
  QStringList designs; // the designs' project paths ('/'), sorted
  QStringList others;  // the other files' project paths (they stay), sorted
  int releases = 0;    // the releases marked in it (their marks stay)
  bool milestones = false; // it has milestones (likewise)
  // The folders that hold designs ("" the project's top), sorted.
  QStringList folders() const;
};

// The listing of project paths (`paths` relative, '/'): `.git` and the
// project's own `.mitcad/` folder left out, but its releases
// (`.mitcad/releases/<id>.json`) counted; the rest designs or others.
Listing listingOf(const QStringList& paths);
// The listing of the project at `root`: its files read (no symbolic links;
// at most 100 000).
Listing listProject(const QString& root);
// Whether a project path is a design (`*.mitcad`, any case).
bool isDesign(const QString& path);

// "Move the project “Lamp” to MitCad Cloud" (`name` its shown name).
QString titleText(const QString& name);
// "5 designs in 2 folders" (the project's top counted as a folder when it
// holds designs), "3 designs" (all at its top), "1 design".
QString countText(const Listing& listing);
// A row of the list: "lamp.mitcad", "shade.mitcad — in parts",
// "arm.mitcad — in parts › arms".
QString designLine(const QString& path);
// "3 other files stay on this computer: only designs are uploaded." ("" none).
QString othersText(const Listing& listing);
// "2 releases stay marked only in the local project: MitCad Cloud keeps no
// releases." ("" none, mitcad#6480).
QString releasesText(const Listing& listing);
// The same of its milestones (mitcad#8118); empty without any.
QString milestonesText(const Listing& listing);
// The refusal of a project without a design.
QString noDesignsText(const QString& name);
// A project with a git remote: "Its versions are also on github.com: the
// copy in MitCad Cloud is public." (`host` "" a remote without a host;
// `publicCopy` false an organization's space, private to it).
QString remoteText(const QString& host, bool publicCopy);
// Where it went, after the move: "In My public projects as a draft: public
// from its first save; Publish lists it in the gallery." (`where` the group
// and folder for people, "My public projects › Garden"); an
// organization's: "In Example Machines: private to the organization." With
// `projects` above one, a project per folder.
QString whereText(const QString& where, bool publicCopy, int projects = 1);
// The band's notice: "“Lamp” moved to MitCad Cloud. " + whereText.
QString movedText(const QString& name, const QString& where, bool publicCopy);
// A move with all saved history that was interrupted (mitcad#6491), from the
// answer of the core's `create_project` or `upload`: which designs' saved
// versions wait for the project's next upload (`status`'s
// `history_waiting`), and which design's older versions could not go
// (`uploaded`'s `history_left_out`), "" none.
// "The saved versions of lamp, shade are not all in MitCad Cloud yet. The
// project's next upload goes on with them."
QString versionsWaitText(const QJsonObject& answer);
// "MitCad Cloud gets only the newest version of lamp: the earlier saved
// versions could not all be uploaded."
QString versionsLeftOutText(const QJsonObject& answer);
// Both of a move, one after the other.
QString savedVersionsText(const QJsonObject& answer);
// `sum` with the designs of `answer`, for the projects of a project per
// folder: an answer with those lists alone ({} none).
QJsonObject withSavedVersions(const QJsonObject& sum, const QJsonObject& answer);
// The project's page on the web, for View on the Web (as the Start page's:
// a path on the site that the one-time web link opens; "" no project).
QString projectPage(const QString& projectId);

// The add card's move form (mitcad#2486): what of the project is uploaded,
// "The newest version of each design" or "All saved history (every saved
// version, oldest first)", the latter's tooltip when the project keeps no
// versions, and the line that the local folder stays.
QString newestText();
QString historyText();
QString noHistoryText();
QString staysText();
// The parts' top-level folders (a part other than the top's designs).
int topFolders(const QVector<spaces::Part>& parts);
// One project or a project per folder, with their counts: "Lamp with its 2
// folders is one project: one license, one history, one card in the
// gallery", "A folder Lamp with one project for each of its 2 top-level
// folders".
QString oneProjectText(const QString& name, int folders);
QString perFolderText(const QString& name, int folders);
// The first three parts with their designs, "parts: 2 designs", and "and 2
// more projects".
QString partsText(const QVector<spaces::Part>& parts);
// After a move as a project per folder: "“Lamp” is in MitCad Cloud as a
// folder with 3 projects. " + whereText of the folder (`where` the group
// and folder it went into).
QString movedFolderText(const QString& name, const QString& where, bool publicCopy, int made);

// Publish Design to MitCad Cloud… (mitcad#2470): one design as a project of
// its own. A copy of its saved file goes (the core's `create_project` with
// `design`); the design and the folder or project it is in stay as they
// are, and nothing else of them goes. Its details (name, folder, license,
// tags) are asked by the Start page's add card (mitcad#2480,
// files/StartAddCard.hpp).

// The design's name for people: its file's name without ".mitcad"
// ("Bench" of ".../parts/Bench.mitcad").
QString designName(const QString& path);
// The Start page's add card in its publish form (mitcad#2480): its title,
// "Publish “Bench” to MitCad Cloud" (`design` its name).
QString publishTitleText(const QString& design);
// The card's line under its title: "A copy of this design becomes a
// project of its own; the design here stays as it is."
QString publishCopyText();
// The publish form's line on how it differs from Submit to Community
// Library (mitcad#2777): "The project is made at once, with no review;
// Submit to Community Library sends a library to review first." In both
// forms, a saved design's and an untitled one's.
QString publishReviewText();
// Where the copy goes for people, from the card's group and folder: "My
// public projects", "My public projects › Garden" (`folder` "" the group's
// top level).
QString placeText(const QString& group, const QString& folder);
// The band's notice after it: "A copy of “Bench” is in MitCad Cloud as a
// project of its own. " + whereText (`name` the new project's).
QString publishedText(const QString& name, const QString& where, bool publicCopy);
// Published in one go (mitcad#2487): the band's notice once the copy is in
// the Community gallery, "A copy of “Bench” is published in the Community
// gallery as a project of its own, kept in My public projects.";
// the status bar's when the project was made but its publication refused,
// "“Bench” is in MitCad Cloud as a draft but could not be published:
// <why>. Publish… on its card on the Start page tries again."; and the
// publication's page on the web for View on the Web ("" none).
QString galleryText(const QString& name, const QString& where);
QString notPublishedText(const QString& name, const QString& error);
QString publicationPage(const QString& shortId);
// An untitled design published (owner 26.11.2026): no Save question; it is
// saved in its new project, which every later save goes to. The card's line
// under its title, "This design is saved in MitCad Cloud as a project of
// its own; every save of it goes there."; the band's notices after it,
// "“Hook” is saved in MitCad Cloud as a project of its own; every save
// goes there. " + whereText, and "“Hook” is published in the Community
// gallery and saved in My public projects; every save goes there."; and
// the staged file's name for a project name, "Hook.mitcad" (the
// characters a file name cannot hold as "-", "Design" when nothing is
// left).
QString publishSaveText();
QString savedText(const QString& name, const QString& where, bool publicCopy);
QString savedGalleryText(const QString& name, const QString& where);
QString stagedDesignFileName(const QString& name);

} // namespace mitcad::moving
