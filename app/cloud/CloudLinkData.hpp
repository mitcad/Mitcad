// SPDX-License-Identifier: MIT
#pragma once

// MitCad links (mitcad#2403), the parts that need Qt Core only (app.unit):
// what a start's argument is, the forwarding socket's name and how its
// bytes are read, the preferences of Preferences › Links, and the words a
// person reads. The strict parser of the links themselves is the core's
// (`link_parse`, core/cloud/src/link.rs); the socket, the queue and the
// window's part are CloudLinks.hpp and cloud/MainWindowCloudLinks.cpp.
//
// Preferences (QSettings): links/openCloud (bool, default true: MitCad
// Cloud links are opened while MitCad Cloud is on) and links/askCloud
// (bool, default true: a link to someone else's publication shows its
// panel before anything is fetched, a lesson's link its question, whose
// "Don't ask again for MitCad Cloud links" writes false; Preferences ›
// Links brings it back; a project of one's own is never asked about).
// The same pair covers the tutorials' links of mitcad#2401.

#include <QByteArray>
#include <QString>
#include <QStringList>

class QSettings;

namespace mitcad::links {

// The scheme of MitCad links.
inline constexpr const char* kScheme = "mitcad";
// The most bytes a forwarding connection may send before its line ends
// (the core refuses a link longer than 512 bytes, one to a library's
// component longer than 2000).
inline constexpr int kMaxForwardedBytes = 2048;
// How long a forwarding connection may take, in milliseconds.
inline constexpr int kForwardTimeoutMs = 3000;

// A start's argument (or a system's open request) that is a MitCad link:
// it starts with "mitcad:" (any case). Such an argument is never a file.
bool isLink(const QString& argument);

// The local socket's name: a pipe's name on Windows ("mitcad-links-<key>"),
// else a socket file in the user's own runtime folder (`runtimeDir`;
// "" the temporary folder). The key is a hash of the settings' file (the
// UI tests' own settings give a socket of their own) and the user's name,
// so that two users, or a test and the user's MitCad, never meet.
QString socketNameFor(const QString& settingsFile, const QString& user, const QString& runtimeDir);
// This run's: from QSettings' file, the user's name and the runtime folder.
QString socketName();
// This run's socket of a MitCad that is still starting (StartupHandover.hpp,
// mitcad#8097): "mitcad-start-<key>" at the same place, with the same key.
QString startSocketName();

// What a forwarding connection sent so far: still waiting for its line's
// end, its one link, or refused (longer than kMaxForwardedBytes, or not
// text). Only the first line counts; whatever follows it is ignored.
struct Received {
  enum class State { Waiting, Link, TooLong, NotText };
  State state = State::Waiting;
  QString link;
};
Received readForwarded(const QByteArray& bytes);

// Preferences › Links.
bool cloudLinksOn();
bool cloudLinksOnIn(const QSettings& settings);
void setCloudLinksOn(bool on);
void setCloudLinksOnIn(QSettings& settings, bool on);
bool cloudLinksAsk();
bool cloudLinksAskIn(const QSettings& settings);
void setCloudLinksAsk(bool ask);
void setCloudLinksAskIn(QSettings& settings, bool ask);

// What the policy says of a link that the parser read.
enum class Policy { Ask, Open, CloudOff, LinksOff };
Policy policyFor(bool cloudOn, bool linksOn, bool ask);
// The log's word for it: "ask", "open (no question)", "refused (MitCad
// Cloud is off)", "refused (links are off)".
QString policyLog(Policy policy);

// The words a person reads (no id ever).
// Every refused link, one sentence.
QString refusedText();
// MitCad Cloud off, naming the setting that turns it on.
QString cloudOffText();
// MitCad Cloud not available here (mitcad#2988, cloudAvailable()): no
// setting is named, as none is shown.
QString cloudUnavailableText();
// Links off, naming the setting.
QString linksOffText();
// Who and where, the lesson question's dim line: "By Example Machines,
// from MitCad Cloud at cloud.mitcad.org." ("From MitCad Cloud at …"
// without an author).
QString confirmFrom(const QString& author, const QString& service);

// The panel of a link to someone else's publication (mitcad#2459,
// CloudLinkPanel.hpp; a project of one's own opens without a question): a
// design's row, its path in the project without ".mitcad"
// ("parts/bracket", also from "parts\bracket.mitcad" on every
// platform); the panel's title; the dim lines under the designs,
// "By Cleo Example" ("" without an author) and "License: MIT" ("No
// license given" without one); and its log line, "Cloud link panel:
// shown, 2 designs (a.mitcad | b.mitcad), selected a.mitcad" (paths, no
// id).
QString designRowText(const QString& path);
QString copyPanelTitle();
QString copyAuthorLine(const QString& author);
QString copyLicenceLine(const QString& licence);
QString copyPanelLog(const QStringList& paths, const QString& selected);

// The tutorials' link (mitcad#2401, `mitcad://cloud/tutorial`): MitCad
// Cloud off, naming the setting; the question "Open the lesson “Your first
// sketch” from MitCad Cloud?" and its line under it: the author and the
// service, then what opening does with the course.
QString cloudOffLessonText();
QString confirmLessonQuestion(const QString& title);
QString confirmLessonDetail(const QString& author, const QString& service, const QString& course);
QString confirmLessonWhat(const QString& course);
// Whether a lesson's link asks its question (mitcad#2679): when the policy
// asks, and always for a course the user has not trusted yet, whose
// question carries the warning (Don't ask again never skips that).
bool lessonQuestionShown(bool ask, bool courseTrusted);

// The Community library's link (mitcad#6182, `mitcad://library/insert`):
// MitCad Cloud off, naming the setting; and what the service does not have
// of it, by link_target's code ("library_missing", "version_missing",
// "component_missing"; "" for any other).
QString cloudOffComponentText();
QString missingComponentText(const QString& code);

} // namespace mitcad::links
