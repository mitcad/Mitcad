// SPDX-License-Identifier: MIT
#pragma once

// The community of MitCad Cloud for the window (mitcad#2335): the gallery's
// categories and licences, the search, a publication's page and its
// pictures, and Copy to My Projects, each a core command on a thread of its
// own (the window's CloudController runs it: its sign-in kept, an ended
// sign-in shown), the answer read on the UI thread (CommunityData.hpp).
//
// While MitCad Cloud is off nothing is sent: a call answers "MitCad Cloud is
// off" at once without reaching the controller (and the controller sends
// nothing while off either). The gallery's calls go without a sign-in, or
// with the account's when signed in with one; the app's own identity
// browses and has Sign In… for copying.
//
// Pictures are kept on this computer (community::picturePath, a draft's
// community::projectPicturePath): one kept already is not fetched again;
// at most four are fetched at a time, in the order they were asked for; one
// that failed is not kept, so the next ask fetches it again.
//
// Copy to My Projects forks the publication into the account's personal
// space (`publication_fork`), opens the new project as a working copy in
// MitCad Cloud's folder (`open`) and opens it as the window's project, its
// last or first design shown.
//
// Logs "Cloud community: …" for the UI tests (never an address or a token):
// "Cloud community: search \"gear\" in Tools" ("all", "more"; "search all
// tagged printable, case" with tags, mitcad#2386), "Cloud
// community: publication p1", "Cloud community: copying p1", "Cloud
// community: copied p1 into Planetary gears", "Cloud community: Pro and
// Enterprise libraries shown" ("hidden"; askSubscriberLibraries' answers),
// "Cloud community: not sent
// (MitCad Cloud is off)", "Cloud community: failed: <class>"; Insert from
// Community's (mitcad#2360) "Cloud community: projects all, drafts", "Cloud community: draft <id>",
// "Cloud community: fetching part p1", "Cloud community: part p1 fetched"
// ("from the cache"); Open's (mitcad#2978) the same lines.

#include <functional>

#include <QJsonObject>
#include <QList>
#include <QObject>
#include <QString>

#include "CloudLibraryData.hpp"
#include "CommunityData.hpp"
#include "CommunityPart.hpp"

namespace mitcad {

class CloudCommunity : public QObject {
  Q_OBJECT

public:
  using Answer = std::function<void(const QJsonObject& answer)>;

  struct Host {
    // MitCad Cloud is on (CloudConsent, as the window follows it).
    std::function<bool()> enabled;
    // The service's address.
    std::function<QString()> service;
    // A core command on a thread of its own; `done` on the UI thread.
    std::function<void(const QJsonObject& command, Answer done)> run;
    // Signed in with an account (not the app's own identity, not none).
    std::function<bool()> account;
    // Sign In… (the account's sign-in in the browser).
    std::function<void()> signIn;
    // The working copy's folder of a project of a space (cloudWorkingCopyFolder).
    std::function<QString(const QString& space, const QString& project, const QString& id)> folder;
    // Opens the working copy at `root` as the window's project.
    std::function<void(const QString& root)> openWorkingCopy;
    // Who asks: the account's id, the app's own identity's too; "" signed
    // out (subscriberLibrariesShown).
    std::function<QString()> caller;
    // As `run`, for work the user can cancel: what it returns cancels the
    // command, whose answer is then of the class "cancelled" (mitcad#6917).
    std::function<std::function<void()>(const QJsonObject& command, Answer done)> runCancellable;
  };

  explicit CloudCommunity(Host host, QObject* parent = nullptr);

  bool enabled() const;
  bool hasAccount() const;
  QString service() const;
  void signIn();

  // The gallery's categories and licences.
  void meta(std::function<void(const community::Meta& meta, const QString& error)> done);
  // One page of results.
  void search(const community::Query& query,
              std::function<void(const community::Page& page, const QString& error)> done);
  // Insert from Community (mitcad#2360): one page of Explore over projects
  // (published ones, drafts too with Show drafts, mitcad-cloud#54), logged
  // "Cloud community: projects all, drafts"; a draft's page, logged "Cloud
  // community: draft <project id>".
  void projects(const community::Query& query,
                std::function<void(const community::Page& page, const QString& error)> done);
  void draft(const QString& projectId,
             std::function<void(const community::Publication& draft, const QString& error)> done);
  // A publication's page.
  void publication(const QString& ref,
                   std::function<void(const community::Publication& publication, const QString& error)> done);
  // A picture's file on this computer ("" when it could not be fetched).
  void picture(const QString& ref, int ord, std::function<void(const QString& path)> done);
  // A card's thumbnail on this computer: its publication's file, or a
  // draft's project picture (`project_picture`, mitcad#3997); "" when it
  // has none or it could not be fetched. One that failed is asked for
  // again at the next call.
  void cardPicture(const community::Card& card, std::function<void(const QString& path)> done);
  // Copy to My Projects with the copy's licence (ForkOffer::licence):
  // `done` with "" once the project opens, else the failure in words.
  void copyToProjects(const community::Publication& publication, const QString& licence,
                      std::function<void(const QString& error)> done);
  // Insert from Community (mitcad#2360): the publication (a draft by its
  // project) as a part in the
  // cache of Community parts (community::partsFolder), forked with the
  // copy's licence (ForkOffer::licence) unless it is there already; `done`
  // with the part, or the failure in words. Logs "Cloud community: fetching
  // part p1" and "Cloud community: part p1 fetched" ("from the cache").
  void fetchPart(const community::Publication& publication, const QString& licence,
                 std::function<void(const community::Part& part, const QString& error)> done);
  // Open (mitcad#2978): the publication in the same cache, without a fork
  // and without an account (`publication_open`, mitcad#2983), its failure
  // in Open's words (community::openErrorText); the same logs.
  void openPart(const community::Publication& publication,
                std::function<void(const community::Part& part, const QString& error)> done);
  // Any core command of MitCad Cloud on a thread of its own, as the others
  // are sent (the Community library's, mitcad#2776, cloud/CloudLibraryData.hpp):
  // while off, `done` gets offAnswer() at once and nothing is sent.
  void command(const QJsonObject& cmd, Answer done);
  // The account's sign-in for a request the application sends itself, a
  // library's picture (mitcad#7304, `picture_sign_in`): `done` gets the
  // access token, "" while off, without an account (the app's own identity
  // has none for this) or when it could not be renewed. `refused`: the one
  // the service refused ("" none), renewed then.
  void pictureSignIn(const QString& refused, std::function<void(const QString& token)> done);
  // The same for work the user can cancel (mitcad#6917): the function
  // returned cancels it; empty while off. `done` comes in every case, and
  // cancelling a command that has ended does nothing.
  std::function<void()> cancellable(const QJsonObject& cmd, Answer done);

  // MitCad's Pro and Enterprise libraries (mitcad#6093): whether MitCad
  // Cloud lets the application show them to this caller, as it last answered
  // them (mitcad-cloud#177). Kept in the settings
  // (libraryBrowser/subscriberLibrariesShown) for that service and account
  // alone, so an answer holds offline, and another account's or a signed-out
  // window's is its own. False until answered and while MitCad Cloud is off.
  bool subscriberLibrariesShown() const;
  // Asks again (the groups' answer has it); subscriberLibrariesAnswered
  // follows. A failed answer leaves the last one as it is.
  void askSubscriberLibraries();
  // The Community library's groups with their counts of components, from the
  // same answer (mitcad#6700); empty until this caller was answered. The
  // counts hold the libraries for subscribers while those are shown.
  QList<cloudlibrary::Group> communityGroups() const;
  // The kept answer's name of this service and caller: a hash, so that the
  // settings name no account.
  QString subscriberCaller() const;

signals:
  void subscriberLibrariesAnswered(bool shown);
  // A library came from the Community library into the library cache
  // (community_library_fetch answered; mitcad#7161).
  void libraryFetched();

private:
  // Runs a command while on; while off answers offAnswer() at once and
  // sends nothing.
  void send(const QJsonObject& command, Answer done);
  // `done` of a library's fetch, which then tells libraryFetched().
  Answer tellingFetched(const QJsonObject& command, Answer done);
  void nextPicture();
  // `cmd` (fetchPart's or openPart's) sent for the publication `ref`.
  void fetch(const QJsonObject& cmd, const QString& ref, bool opening,
             std::function<void(const community::Part& part, const QString& error)> done);

  struct PictureJob {
    QJsonObject command; // publication_file or project_picture
    QString path;
    QList<std::function<void(const QString&)>> done;
  };
  // A picture kept at `path` by `command`, fetched unless it is kept.
  void keepPicture(const QJsonObject& command, const QString& path, std::function<void(const QString&)> done);

  Host m_host;
  QList<cloudlibrary::Group> m_groups; // communityGroups, of m_groupsCaller
  QString m_groupsCaller;
  QList<PictureJob> m_pictures; // waiting, in order
  QList<QString> m_fetching;    // the paths being fetched
  QList<PictureJob> m_running;
  static constexpr int kPicturesAtOnce = 4;
};

} // namespace mitcad
