// SPDX-License-Identifier: MIT
#pragma once

// The account's activity on its own things for the Start page's MitCad
// Cloud card (mitcad#2347; the core's `activity` and `activity_read`,
// reference/documents.md "MitCad Cloud: the activity"): a vote up (a star) on the
// account's publication, a comment on its publication, library or report,
// a remix of its publication, MitCad's reply on its report and a new
// follower, the newest few with the feed's unread count.
//
// Only an account's own sign-in has one: while MitCad Cloud is off, signed
// out, or connected as the app's own identity (which the service answers
// `no_account`) nothing is sent and nothing is kept. The window's
// CloudController runs the commands (its sign-in kept); the answers are read
// on the UI thread. Entries the card showed are marked read on the service
// once (markRead), all of them by Show All (markAllRead); an entry keeps
// its bold until the next fetch, so the person sees what was new.
//
// Logs "Cloud activity: …" for the UI tests (never an address or a token):
// "Cloud activity: 5 entries, 3 unread", "Cloud activity: marked read 3,
// 0 unread" ("all"), "Cloud activity: no account", "Cloud activity:
// failed: <class>".

#include <functional>

#include <QJsonObject>
#include <QList>
#include <QObject>
#include <QSet>
#include <QString>
#include <QStringList>

namespace mitcad {

namespace activity {

// The entries the card shows at most.
constexpr int kShown = 5;

// One entry (the service's ActivityEntry).
struct Entry {
  QString id;
  QString kind; // vote, comment, remix, reply, follow
  QString actor;
  QString title;
  QString detail;
  QString link; // the page's path on the site
  QString url;  // the same page's full address
  QString subjectKind; // publication, project, feedback_issue, library, profile
  QString subjectRef;
  bool read = false;
};

struct Page {
  QList<Entry> items;
  int unread = 0;
};

// The core's commands.
QJsonObject fetchCommand(const QString& service, int limit);
// `ids` empty: all of the feed's.
QJsonObject readCommand(const QString& service, const QStringList& ids);
// An `activity` answer read (nothing for a failure).
Page readPage(const QJsonObject& answer);
// The answer is the service's (or the core's) refusal of the app's own
// identity.
bool noAccount(const QJsonObject& answer);
// The icon of app/icons for an entry's kind.
QString iconName(const QString& kind);
// An entry in words, one line ("Ben Example starred Cable clip").
QString entryText(const Entry& entry);
// Its tooltip: the comment's or the reply's start, else what a click
// opens.
QString entryTip(const Entry& entry);
// The site's path a click opens, signed in ("" none): a publication's or a
// project's page, a report's page (as My Reports opens it), a library's, a
// profile's.
QString clickPath(const Entry& entry);
// "*vote Cable clip | comment Hex key holder" (* unread), for the logs.
QString logLine(const QList<Entry>& entries);

} // namespace activity

class CloudActivity : public QObject {
  Q_OBJECT

public:
  using Answer = std::function<void(const QJsonObject& answer)>;

  struct Host {
    // MitCad Cloud is on (CloudConsent, as the window follows it).
    std::function<bool()> enabled;
    // Signed in with an account (not the app's own identity, not none).
    std::function<bool()> account;
    // The service's address.
    std::function<QString()> service;
    // A core command on a thread of its own; `done` on the UI thread.
    std::function<void(const QJsonObject& command, Answer done)> run;
  };

  explicit CloudActivity(Host host, QObject* parent = nullptr);

  // On and signed in with an account: the feed can be read.
  bool available() const;
  // The newest entries as last read (empty when not available).
  const QList<activity::Entry>& entries() const { return m_entries; }
  // The feed's unread entries as last read or marked.
  int unread() const { return m_unread; }
  // An answer arrived since it became available.
  bool loaded() const { return m_loaded; }

  // The newest kShown entries read again; nothing is sent while not
  // available (what was kept is forgotten then).
  void fetch();
  // The entries of `ids` marked read on the service (each id once; ids
  // not unread are left out).
  void markRead(const QStringList& ids);
  // Every entry of the feed marked read (Show All).
  void markAllRead();
  // Forgets what was read (the cloud turned off, signed out).
  void clear();

signals:
  // entries(), unread() or loaded() changed.
  void changed();

private:
  Host m_host;
  QList<activity::Entry> m_entries;
  int m_unread = 0;
  bool m_loaded = false;
  bool m_fetching = false;
  QSet<QString> m_marked; // ids sent to be marked read
  int m_generation = 0;   // a clear() drops the answers on their way
};

} // namespace mitcad
