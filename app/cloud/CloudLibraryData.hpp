// SPDX-License-Identifier: MIT
#pragma once

// The Community library of MitCad Cloud as plain data (mitcad#2776; the
// core's commands in core/model-api/src/reference/linked-designs.md, "Library Manager and
// the Community library"): the commands the window sends and their answers
// read into plain structs, with the review states in words. Qt Core only,
// read by the unit test cloud_library_data.

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QPair>
#include <QString>
#include <QStringList>

namespace mitcad::cloudlibrary {

// A group of the curated Community tree.
struct Group {
  QString id;
  QString parentId;
  QString name;
  QString path; // "Fasteners/Screws"
  QStringList synonyms;
  int components = 0;
  // Those of them that the Units and Standards choices asked with show
  // (mitcad#7833); -1 when the service does not say.
  int shown = -1;
  // The paths it had before the curators moved it (mitcad#6930); empty when
  // the service does not say.
  QStringList formerPaths;
};

// A component's votes and open reports (mitcad#1962).
struct Votes {
  int ups = 0;
  int downs = 0;
  int mine = 0; // the account's own vote: 1 up, -1 down, 0 none
  int openReports = 0;
};

// A component of the Community catalogue.
struct Component {
  QString library;     // the library's id
  QString libraryName; // for people
  QString version;     // the library's current version
  QString key;         // the component's id in the library
  QString name;
  QString standard;
  QString category;  // its home in the manifest ("Fasteners/Screws")
  QString groupPath; // its home in the curated tree, "" until placed
  // The groups of its other categories: all of them of one on this computer;
  // of another those whose catalogue has been read (their keys).
  QStringList otherGroupPaths;
  QString licence;
  QStringList tags;
  bool verified = false;
  bool official = false; // its library is MitCad's own (mitcad#7305)
  // Its picture (mitcad#4070): the service's address of the preview, ""
  // none; and the rows of its size table, 0 none.
  QString previewUrl;
  int rows = 0;
  Votes votes;
  // Who gets its version from MitCad Cloud (mitcad#6093): "everyone", "pro"
  // or "enterprise".
  QString access = QStringLiteral("everyone");
  // "metric", "inch" or "both"; "" not known (mitcad#7713).
  QString unitSystem;
  // Its standards' regions ("europe", ...), none when not known (mitcad#7833).
  QStringList standardsRegions;
};

// A version of a Community library as library_info lists it (mitcad#4070).
struct LibraryVersion {
  QString version;
  QString state; // "approved", "in_review", "rejected"; "" not said
  qint64 sizeBytes = 0;
  int components = 0;
  // Who gets it from MitCad Cloud (mitcad#6093): "everyone", "pro" or
  // "enterprise"; and false when the account's subscription, or being
  // signed out, does not let this computer download it now. A version on
  // this computer is used whatever they say.
  QString access = QStringLiteral("everyone");
  bool fetchable = true;
  // The oldest MitCad that can use it ("0.97.0") when this one is older
  // (mitcad#7272); "" for a version that works here.
  QString needsMitcad;
};

// A version's review: in review, approved or rejected with the curator's
// reason, also per component.
struct Review {
  QString version;
  QString state; // "in_review", "approved", "rejected"; "" none sent
  QString reason;
  QList<QPair<QString, QString>> rejected; // component id, reason
  bool isEmpty() const { return state.isEmpty(); }
};

// What sending the library now would bring (library_changes).
struct Changes {
  QString baseVersion; // the last approved version, "" none
  QString version;     // the library's version now
  QStringList added;
  QStringList removed;
  QStringList changed;
  // The ready connections of slot profiles likewise, by their names
  // (mitcad#8177).
  QStringList connectionsAdded;
  QStringList connectionsRemoved;
  QStringList connectionsChanged;
  QStringList fields; // name, description, licence, homepage, authors
  QStringList missing; // what the Community library still needs, words
  Review review;       // the newest version sent
  bool published = false;
};

// A curated placement's entry: the manifest's category and its group.
struct Placed {
  QString category;
  QString path;      // the category's path in the manifest
  QString groupPath; // where the curators put it
};

QJsonObject groupsCommand(const QString& service, const QString& q);
// The tree with its components counted under a choice of the grid's filters
// too (Group::shown, mitcad#7833): `units` "metric" or "inch", `region`
// "europe", ...; "" for all.
QJsonObject groupCountsCommand(const QString& service, const QString& units, const QString& region);
// `subscriber`: MitCad's libraries for Pro and Enterprise subscribers too
// (mitcad#6093); without it the open ones only. `cursor`: the page to read
// (the answer before's nextCursor), "" the first one (mitcad#6700).
QJsonObject componentsCommand(const QString& service, const QString& q, const QString& category,
                              bool subscriber = false, const QString& cursor = QString());
// The components of a page, the service's most.
inline constexpr int kPageComponents = 48;
// Where a page's answer goes on; "" on the last one.
QString nextCursor(const QJsonObject& answer);
// The catalogue's components of one library (mitcad#4192: the details and
// pictures of a version of a library got once that is not downloaded yet),
// also of a library for subscribers with `subscriber` (mitcad#6093).
// `cursor`: the page after the one whose nextCursor it is, "" the first.
QJsonObject libraryComponentsCommand(const QString& service, const QString& library, bool subscriber,
                                     const QString& cursor = QString());
// `cache` (the library cache's folder): what the versions on this computer
// need of MitCad is read there, not asked of MitCad Cloud (mitcad#7272).
QJsonObject infoCommand(const QString& service, const QString& library, const QString& cache = QString());
// `cache` (the library cache's folder): the placement is kept beside the
// library's clone there (mitcad#6930), and the answer's `changed` says
// whether the groups of its components changed.
QJsonObject placementCommand(const QString& service, const QString& library, const QString& cache = QString());
QJsonObject changesCommand(const QString& service, const QString& dir);
// The components whose 3D view has to be made before the library is sent
// (mitcad#8141).
QJsonObject viewsCommand(const QString& service, const QString& dir, const QString& stage);
// `views`: the views made, each `component` with its `file` or the `error`
// that left it out.
QJsonObject submitCommand(const QString& service, const QString& dir, const QString& stage, const QString& notes,
                          const QJsonArray& views = QJsonArray());
// The components that library_submit sent without a 3D view or without their
// table of sizes, each with the reason; "" for none.
QString withoutText(const QJsonObject& answer);
QJsonObject fetchCommand(const QString& service, const QString& library, const QString& version,
                         const QString& cache);

QList<Group> readGroups(const QJsonObject& answer);
QList<Component> readComponents(const QJsonObject& answer);
Review readReview(const QJsonObject& review);
Changes readChanges(const QJsonObject& answer);
QList<Placed> readPlacement(const QJsonObject& answer);
// library_info's versions (its `library.versions`, newest first) that can
// be fetched: the hidden ones and those not approved left out.
QList<LibraryVersion> readVersions(const QJsonObject& answer);
// A download's size for people: "512 bytes", "830 kB", "2.4 MB".
QString sizeText(qint64 bytes);
// A component's preview address (`preview_url`): kept when it is a whole
// address, else the service's address with its path ("/api/v1/…").
QString previewAddress(const QString& service, const QString& previewUrl);
// Where a component's preview is kept on this computer: one file per
// service, library, version and component, under `folder` (the app's
// cache folder).
QString previewPath(const QString& folder, const QString& service, const QString& library, const QString& version,
                    const QString& component);
// The placement as library_placement_apply takes it: only the entries whose
// group differs from the manifest's path.
QJsonObject placementApplyCommand(const QString& dir, const QList<Placed>& placement);
// Whether the placement would change any of the manifest's places.
bool placementChangesPlaces(const QList<Placed>& placement);

// The review's state in words for the Library Manager ("In review: …",
// "Approved: …", "Not approved: <the curator's reason>"); "" none sent.
QString reviewText(const Review& review);
// The rejection's lines per component, with the component's name from
// `names` (id → name): "Angle bracket: Show the bracket itself."
QStringList rejectedLines(const Review& review, const QList<QPair<QString, QString>>& names);
// A failed answer in words; "" when it did not fail.
QString errorText(const QJsonObject& answer);

// Where the library's MitCad Cloud project is kept on this computer for
// sending its versions: "<app data>/community-libraries/<service key>/<id>".
QString stageFolder(const QString& service, const QString& library);

// --- Publish to Library (mitcad#2907)

// A library of the account (my_libraries).
struct AccountLibrary {
  QString key;  // the library's id
  QString name;
  QString version;       // the newest approved, "" none
  QString newestVersion; // the newest sent
  QString newestState;   // its review: "in_review", "approved", "rejected"
  QString newestReason;
};

QJsonObject myLibrariesCommand(const QString& service);
QList<AccountLibrary> readMyLibraries(const QJsonObject& answer);
// What a refusal says the Community library still needs (its
// detail.missing), in the core's words; empty when it names nothing.
QStringList missingOf(const QJsonObject& answer);

// An id for a library or a component made from its name: lower-case ASCII
// letters, digits and '-', accents dropped ("Crème brûlée 20" → "creme-brulee-20"),
// at most 64 characters; `fallback` when the name gives fewer than two;
// "-2", "-3", … added while `taken` has it.
QString idFromName(const QString& name, const QStringList& taken, const QString& fallback);
// Two versions compared by their numbers ("1.10.0" after "1.9.2"; a
// label after '-' and missing numbers count as nothing): <0, 0 or >0.
int compareVersions(const QString& a, const QString& b);
// A version one patch step on: "1.0.0" → "1.0.1", "1.2" → "1.2.1",
// "2.0.0-beta1" → "2.0.1"; "" or one that is not numbers → "1.0.0".
QString nextPatchVersion(const QString& version);
// The version a library is sent as: `current` (its manifest's) while it is
// newer than `lastSent` (the newest version sent, "" none), else a patch
// step past `lastSent`, so that publishing again just works.
QString versionToSend(const QString& current, const QString& lastSent);
// The answer of a version sent, in words: "Sent Garden Parts 0.1.0 to
// MitCad Cloud: in review; it is public once a curator approves it."
QString sentText(const QString& libraryName, const Review& review);

// --- A Community library on this computer (mitcad#4192)

// The library's id when `url` is a Community library's address in MitCad
// Cloud (`<service>/libraries/<id>`, as community_library_fetch names it;
// the scheme, the case and a trailing '/' not counted); "" for any other
// address.
QString libraryOfAddress(const QString& service, const QString& url);

// A version of a Community library on this computer as its Version
// drop-down offers it: a kept one (got before, in the library cache) or
// one of library_info's not downloaded yet.
struct OfferedVersion {
  QString version; // "0.2.0"; "" for a kept commit without a version tag
  QString rev;     // the kept commit; "" while not downloaded
  // For people: "v0.1.0 (99664a1)", "0.2.0 (not downloaded)", "0.3.0 (needs
  // Pro or Enterprise)", "0.4.0 (needs MitCad 0.97.0)".
  QString text;
  qint64 sizeBytes = 0; // library_info's download size, 0 unknown
  bool fetchable = true; // LibraryVersion's, of one not downloaded
  QString needsMitcad;   // LibraryVersion's, also of a kept one
  bool downloaded() const { return !rev.isEmpty(); }
};

// A kept version's tag, or the label a design records with a library part,
// as its version: "v0.1.0" -> "0.1.0"; "" without one.
QString versionOfLabel(const QString& label);

// The kept versions (library_show's `versions`: `rev`, `label` "v0.1.0",
// `text`) merged with library_info's (readVersions: the hidden ones and
// those not approved left out already): each version once, the kept one
// when both have it; newest first, a kept commit without a version last.
QList<OfferedVersion> offeredVersions(const QJsonArray& kept, const QList<LibraryVersion>& cloud);
// The newest of library_info's versions that is newer than every kept one
// ("0.2.0"); "" when none is. One that needs a newer MitCad counts neither
// here nor there (mitcad#7272).
QString newerVersion(const QJsonArray& kept, const QList<LibraryVersion>& cloud);

// --- Votes on and reports of a component (mitcad#1962)

// The component's page: its votes now, with the account's own.
QJsonObject componentCommand(const QString& service, const QString& library, const QString& component);
// `value`: 1 up, -1 down, 0 the vote taken back.
QJsonObject voteCommand(const QString& service, const QString& library, const QString& component, int value);
// The votes of a component (the catalogue's or its page's) or of a vote's
// answer, which names no open reports: `openReports` stands then.
Votes readVotes(const QJsonObject& answer, int openReports = 0);
// The vote after pressing up (1) or down (-1) with the vote `mine`:
// pressing one's own vote again takes it back.
int nextVote(int mine, int pressed);
// A refused vote in words; "" when it was counted.
QString voteErrorText(const QJsonObject& answer);

// A report of a component as its dialog has it.
struct Report {
  QString reason; // one of reportReasons(), "" not chosen
  QString details;
  // Wrong dimensions: the size, the dimension and its two values.
  QString row;
  QString dimension;
  QString standardValue;
  QString modelValue;
  // Without an account: where the decision goes.
  QString name;
  QString email;
  bool goodFaith = false;
};

// What a report may say is wrong: the service's reason and its words.
QList<QPair<QString, QString>> reportReasons();
// What the report still needs before it can be sent, in words; "" nothing.
// `account`: sent with an account, whose name and address are known.
QString reportMissing(const Report& report, bool account);
QJsonObject reportCommand(const QString& service, const QString& library, const QString& component,
                          const Report& report, bool account);

// --- A web page's link to a component (mitcad#6182)

// What Insert from Library opens on for a `mitcad://library/insert` link:
// the component as the catalogue's card gives one, at the link's version,
// its library's versions, and the link's choices.
struct LinkedComponent {
  Component component; // its `version` the link's
  QList<LibraryVersion> versions;
  QString row; // the size table's row, "" the default one
  bool copy = false;
};
// `link_target`'s target of kind `library_component`.
LinkedComponent readLinkedComponent(const QJsonObject& target);

// --- Libraries for Pro and Enterprise subscribers (mitcad#6093)

// library_info's version named `version`; one with only its name when it is
// not among them (then taken as one that can be downloaded: the service
// decides).
LibraryVersion versionNamed(const QList<LibraryVersion>& versions, const QString& version);
// A version with what it needs, for a list or a sentence: "0.3.0", or
// "0.3.0 (needs Pro or Enterprise)" when it cannot be downloaded now, or
// "0.3.0 (needs MitCad 0.97.0)" when it is for a newer MitCad.
QString versionLabel(const LibraryVersion& version);
// The version chosen for a new insert: the newest that this MitCad can use
// and that is on this computer or can be downloaded, else the first; -1 for
// none.
int preferredVersion(const QList<OfferedVersion>& versions);
// The version not on this computer that the Version field chooses by itself
// (mitcad#6793), whose picture its component's tile shows: the one a link
// asks for (`linked`, "" none) when it is offered, else the preferred one;
// "" when that one is on this computer or cannot be downloaded.
QString versionToGet(const QList<OfferedVersion>& versions, const QString& linked = QString());
// Why a version for `access` ("pro", "enterprise") is not downloaded, and
// that the versions on this computer keep working.
QString subscriptionText(const QString& access);
// Whether a failed answer is the service's refusal of a version for
// subscribers (the class subscription_required).
bool needsSubscription(const QJsonObject& answer);
// MitCad Cloud's switch (mitcad-cloud#177): whether the groups' answer
// (groupsCommand) shows this caller the Pro and Enterprise libraries.
// Missing or false: hidden, and MitCad says nothing of them or of
// subscriptions.
bool readSubscriberLibrariesShown(const QJsonObject& answer);
// Whether MitCad Cloud answered that there is no such library, as it does of
// a closed one that is on this computer while they are hidden: it has no
// newer version then, which is no failure.
bool notOffered(const QJsonObject& answer);
// The badge of an access level: "Pro", "Enterprise", "" for an open one.
QString accessBadge(const QString& access);
// The versions MitCad tells of: all of them while the Pro and Enterprise
// libraries are `shown`, else the open ones.
QList<LibraryVersion> shownVersions(const QList<LibraryVersion>& versions, bool shown);
// Why a version was not got: errorText, without a word of subscriptions
// while the libraries are not `shown`.
QString fetchErrorText(const QJsonObject& answer, bool shown);

// --- Update in Insert from Library (mitcad#6917)

// What a library on this computer has newer in MitCad Cloud.
struct NewerVersions {
  // The newest one that can be downloaded now, "" none.
  QString get;
  // One newer still that needs a subscription the account does not have;
  // its `version` "" for none.
  LibraryVersion closed;
  // The newest one that needs a newer MitCad (mitcad#7272), newer than the
  // kept ones that work here; its `version` "" for none.
  LibraryVersion waiting;
};
NewerVersions newerVersions(const QJsonArray& kept, const QList<LibraryVersion>& cloud);
// Whether a failed download is the service's refusal because the account's
// downloads of the day are used up: every further one would be refused too.
bool dailyDownloadsUsedUp(const QJsonObject& answer);

// What Update did, for its one report at the end.
struct UpdateReport {
  QList<QPair<QString, QString>> updated; // a library's name, the version got
  QList<QPair<QString, QString>> failed;  // a library (with the version, once known), why in words
  // The newer versions ("Example bolts 1.1.0") not downloaded because Update
  // stopped before them: `limit` has the service's words of the daily limit
  // used up, `signedOut` that there is no account, `canceled` Cancel.
  QStringList left;
  QString limit;
  bool signedOut = false;
  bool canceled = false;
  // What newer versions wait for, a sentence each (newerNeedsMitcadText,
  // mitcad#7272): neither downloaded nor failed.
  QStringList waiting;
  // Nothing went wrong: an information, else a warning.
  bool fine() const { return failed.isEmpty() && limit.isEmpty(); }
};
// The report in words; that there was nothing newer when it is empty.
QString updateReportText(const UpdateReport& report);

// --- Whose library a component is of (mitcad#7305)

// A component of the catalogue as an item of Insert from Library's results
// (`item` "cloudcomponent"), with `official` and `verified`.
QJsonObject componentItem(const Component& component);
// What stands under such an item's name in its tile, and in its details:
// "MitCad" for a library of MitCad's own, "Community" for another, also
// when the item does not say; with the verified mark "MitCad · Verified".
QString badgesText(const QJsonObject& item);
// Whether library_info's answer says that the library is MitCad's own.
bool readOfficial(const QJsonObject& answer);

// --- Libraries for a newer MitCad (mitcad#7272)

// Why nothing is got or inserted from a library's version, in the
// tutorials' words: "Example bolts needs MitCad 0.97.0 or newer."
QString needsMitcadText(const QString& library, const QString& mitcad);
// That a newer version than the one used waits for a newer MitCad.
QString newerNeedsMitcadText(const QString& library, const QString& mitcad);
// The same of a library command's `needs_mitcad` and `newer_needs_mitcad`
// ({library, mitcad, text}); "" for null.
QString needsMitcadOf(const QJsonObject& answer);
QString newerNeedsMitcadOf(const QJsonObject& answer);
// A version of library_list or library_show as the lists show it: its text
// ("v0.1.0 (99664a1)"), or "v0.2.0 (needs MitCad 0.97.0)".
QString keptVersionText(const QJsonObject& version);
// The version of a library not on this computer that its details show: the
// catalogue's (`current`), else, when that one needs a newer MitCad, the
// newest that works here and can be downloaded; `current` when none does.
QString versionShown(const QList<LibraryVersion>& versions, const QString& current);
// The newest of `versions` that needs a newer MitCad and is newer than
// `version`; its `version` "" for none.
LibraryVersion waitingVersion(const QList<LibraryVersion>& versions, const QString& version);

} // namespace mitcad::cloudlibrary
