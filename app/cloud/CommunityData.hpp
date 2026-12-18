// SPDX-License-Identifier: MIT
#pragma once

// The community of MitCad Cloud in the application (mitcad#2335, the
// Start page's Community row): the core's community commands
// (core/model-api/src/reference/documents.md, "MitCad Cloud: the community") built
// and their answers read, what a publication's licence and the session
// offer (Copy to My Projects, Sign In…, or nothing), the failures in words
// and where a publication's pictures are kept on this computer. Plain Qt
// Core, for app.unit; the calls themselves are CloudCommunity's.

#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad::community {

// A licence the gallery offers (`GET /community`).
struct Licence {
  QString id;   // SPDX
  QString name; // "CC BY 4.0"
  QString url;  // its text
  QString rule; // what it allows, in words
  QStringList forkTo; // the licences a copy may carry; empty: no copy
  bool attribution = false;
  bool shareAlike = false;
  bool nonCommercial = false;
};

// The gallery's categories and licences.
struct Meta {
  QStringList categories;
  QVector<Licence> licences;
  bool read = false; // answered once

  // The licence with that id; null when the gallery does not offer it.
  const Licence* licence(const QString& id) const;
};

// A search result's card.
struct Card {
  QString id;
  QString shortId;  // the logs' key
  QString title;
  QString licence;  // SPDX
  QString category;
  QString author;   // the maker's name
  QString summary;
  QStringList tags;
  int thumbnailOrd = -1; // the thumbnail's file; -1 none to fetch
  // Explore over projects' cards (readProjectPage, mitcad#2360): the
  // project, its current publication's short id ("" a draft without one)
  // and whether it is a draft (mitcad-cloud#54, `state` "draft").
  QString projectId;
  QString publicationRef;
  bool draft = false;
  // A thumbnail that is not a publication's file (a draft's, mitcad#3997):
  // its project's own picture (`thumbnail_picture`), the preview MitCad
  // writes with each save (empty `pictureId`, by its `pictureVersion`) or a
  // picture of its page. Empty `pictureProject`: none.
  QString pictureProject;
  QString pictureId;
  QString pictureVersion;
};

// One page of results.
struct Page {
  QVector<Card> cards;
  qint64 total = 0;
  QString nextCursor; // empty: no more
};

// A picture of a publication (its thumbnail, an image).
struct Picture {
  int ord = 0;
  QString kind; // "thumb", "image"
  int width = 0;
  int height = 0;
};

// A publication's page.
struct Publication {
  QString id;
  QString shortId;
  QString url; // its page on the web (http or https), empty: none
  QString title;
  QString description; // as written
  QString licence;     // SPDX
  QString category;
  QString author;
  QString projectName;
  QString attributionLine;
  QStringList tags;
  QVector<Picture> pictures; // the images first, then the thumbnail
  int designs = 0;
  // Its designs' paths in the project, as the service lists them
  // (Insert from Community, mitcad#2360).
  QStringList designPaths;
  QString projectId; // the original project
  QString createdAt;
  // A draft's page (readDraft, mitcad-cloud#54): no publication; its
  // `shortId` is the project id, the logs' key.
  bool draft = false;
};

// What a search asks for: the text of the browser's search box, a
// category chip ("" all), the tags chosen (every one must match, at most
// kMostTags, mitcad#2386), the next page's cursor ("" the first).
struct Query {
  QString text;
  QString category;
  QStringList tags;
  QString cursor;
  int limit = 0; // 0: the service's page size
  // Show drafts (mitcad-cloud#54): drafts listed too; else only published
  // projects, the service's default. Explore over projects only
  // (projectsCommand); the publications' search has no drafts.
  bool includeDrafts = false;
};

// The most tags a search narrows by (the service's maximum).
constexpr int kMostTags = 5;

// The commands, for the service at `service`.
QJsonObject metaCommand(const QString& service);
QJsonObject searchCommand(const QString& service, const Query& query);
QJsonObject publicationCommand(const QString& service, const QString& ref);
QJsonObject pictureCommand(const QString& service, const QString& ref, int ord, const QString& path);
// A draft's thumbnail, its project's picture (`project_picture`, mitcad#3997).
QJsonObject projectPictureCommand(const QString& service, const Card& card, const QString& path);
QJsonObject forkCommand(const QString& service, const QString& ref, const QString& licence);
QJsonObject openCommand(const QString& service, const QString& id, const QString& dir);
// Insert from Community (mitcad#2360): Explore over projects
// (`community_projects`, drafts with Show drafts); a draft's page
// (`project_public`); the publication, or a draft by its project, as a
// part in the cache of Community parts at `dir` (CommunityPart.hpp), its
// fork with `licence` ("" the original's).
QJsonObject projectsCommand(const QString& service, const Query& query);
QJsonObject draftCommand(const QString& service, const QString& projectId);
QJsonObject partCommand(const QString& service, const Publication& publication, const QString& licence,
                        const QString& dir);
// Open (mitcad#2983): the publication `ref` in the same cache at `dir`,
// without a fork or an account (`publication_open`).
QJsonObject openPartCommand(const QString& service, const QString& ref, const QString& dir);

// The answers read (an answer with an error reads as empty).
Meta readMeta(const QJsonObject& answer);
Page readPage(const QJsonObject& answer);
Publication readPublication(const QJsonObject& answer);
// Explore over projects' page and a draft's page (mitcad#2360).
Page readProjectPage(const QJsonObject& answer);
Publication readDraft(const QJsonObject& answer);

// What the details offer for copying a publication.
enum class Offer {
  Copy,       // Copy to My Projects (signed in with an account)
  SignIn,     // Sign In…: copying needs an account
  NotAllowed, // its licence allows no copy: not offered
};

struct ForkOffer {
  Offer offer = Offer::NotAllowed;
  QString licence; // the copy's licence (the original's when it may)
  QString line;    // the line under the buttons, in words ("" none)
};

// By the publication's licence (its `fork_to` in the gallery's licences)
// and whether the session is an account's (not the app's own identity,
// not none).
ForkOffer forkOffer(const Publication& publication, const Meta& meta, bool account);

// A licence's name for people ("CC BY 4.0"), its id when the gallery does
// not name it.
QString licenceName(const Meta& meta, const QString& id);

// An answer's failure in words for the Start page's column ("" none):
// never an id, an address or the service's code.
QString errorText(const QJsonObject& answer);

// Open's failure (mitcad#2978: `publication_open` for a publication opened
// read-only) in words: as errorText, but what is said of a copy or a
// picture there is said for opening ("" none).
QString openErrorText(const QJsonObject& answer);

// The answer of a command that was not sent because MitCad Cloud is off.
QJsonObject offAnswer();

// Where a publication's picture is kept on this computer:
// "community/<SHA-1 of the service, the publication and the file>.png" in
// the folder of the Start page's previews (MITCAD_THUMBNAIL_DIR for tests,
// else "thumbnails" in the local application data). Empty when the system
// gives no place.
QString picturePath(const QString& service, const QString& ref, int ord);
// The same for a card's project picture (a draft's, mitcad#3997), by the
// project, the picture and the preview's version; empty when the card has
// none.
QString projectPicturePath(const QString& service, const Card& card);
// Whether a card has a thumbnail to fetch: its publication's file or its
// project's picture.
bool hasThumbnail(const Card& card);

// What a publication holds (mitcad#3997), for the card and the details.
// A design's name for people: its file name without the folder and the
// extension, dashes and underscores as spaces, the first letter capital
// when it is all in lower case ("gridfinity/gridfinity-baseplate.mitcad":
// "Gridfinity baseplate"; "openGrid Lite.mitcad" stays "openGrid Lite").
QString designName(const QString& path);
struct DesignChoice {
  QString path; // in the publication, for the insert
  QString name; // designName, its folder in brackets where two share it
};
// Its MitCad designs (its .mitcad files) in their order, named.
QVector<DesignChoice> designChoices(const Publication& publication);
// A component library: a mitcad-library.json among its files.
bool isLibrary(const Publication& publication);
// The details' line of what it holds: "One design.", "3 designs:
// Gridfinity baseplate, Gridfinity bin and Gridfinity drawer.", "A
// component library of 3 designs: …", "No MitCad design to insert."
QString contentsText(const Publication& publication);
// What a card says under its title: Draft for a draft, and, once its
// details are read (`details` not null), what it holds when that is not
// one design: "3 designs", "Component library", "Draft · 3 designs". ""
// for a published card of one design.
QString cardNote(const Card& card, const Publication* details);

// The logs' line of a page of cards: "Start page community cards: 2 of 5
// (p1 Planetary gear set | p2 Cable clip)" ("0 of 0").
QString cardsLine(const QVector<Card>& cards, qint64 total);

} // namespace mitcad::community
