// SPDX-License-Identifier: MIT
#pragma once

// The MitCad Cloud card's Activity (mitcad#2347, app/COMMANDS.md "The Start
// tab"), under the storage bar while MitCad Cloud is on and signed in with
// an account: the heading Activity with the number of unread entries beside
// it and Show All at its right, then the newest entries (up to five), each
// one line with a small icon for its kind (a star for a vote up, a comment,
// a remix, a reply to a report, a follower), the unread ones in bold.
//
// Read at the page's show and every few minutes while it shows
// (CloudActivity.hpp; never while MitCad Cloud is off or without an account,
// when the part is hidden), and again when a new entry comes on the live
// events. The unread entries shown are marked read on the service once the
// page has shown them a moment; a click marks its entry at once. A click on
// an entry opens its page on the web signed in (a publication's, a remix's
// project, a report as My Reports opens it, a library's, a profile's);
// Show All marks every entry read and opens the account's activity page
// (`/activity`) signed in.
//
// Logs for the UI tests (window coordinates, only what changed): "Start
// page cloud activity 1 at x,y" (each entry in sight, from the top), "Start
// page cloud activity all at x,y" (Show All); "Start page activity: 3
// unread: *vote Cable clip | comment Hex key holder" (* unread; "none"
// without entries), "Start page activity: hidden", "Start page activity:
// open /m/a1" (the path a click opens).

#include <functional>

#include <QList>
#include <QPointer>
#include <QString>
#include <QWidget>

class QAbstractButton;
class QLabel;
class QTimer;
class QVBoxLayout;

namespace mitcad {

class CloudActivity;

class StartActivity : public QWidget {
  Q_OBJECT

public:
  struct Host {
    // The window's cloud's activity (null: none).
    std::function<CloudActivity*()> activity;
    // A click's action, logged as the page's choices ("Start page chosen:
    // <what>") and run once the click is done.
    std::function<void(const QString& what, const std::function<void()>& run)> choose;
    // A page of MitCad Cloud's site opened signed in (`next` its path).
    std::function<void(const QString& next)> openInCloud;
    // The part was built again (its places to log).
    std::function<void()> changed;
  };

  explicit StartActivity(Host host, QWidget* parent = nullptr);

  // The Start page shows: read now, and again every few minutes while it
  // shows. Hidden: the timers stop.
  void pageShown();
  void pageHidden();
  // A new entry came, or the account changed: read again while the page
  // shows (the account's change forgets what was read first).
  void notificationArrived();
  void accountChanged();
  // The part again for the activity's state (MitCad Cloud turned on or
  // off: hidden and nothing kept while off).
  void refill();
  // Each show logs the part again.
  void forgetLogged();
  // "Start page cloud activity N at x,y" of the entries in sight, and Show
  // All's.
  void addPlaces(QStringList* lines) const;

private:
  CloudActivity* activity() const;
  bool pageVisible() const;
  void watch();
  void rebuild();
  // The unread entries shown, marked read once the page has shown them a
  // moment (kReadDelayMs).
  void markSoon();
  void markShown();

  Host m_host;
  QPointer<CloudActivity> m_watched;
  QLabel* m_count = nullptr;        // the unread count beside the heading
  QAbstractButton* m_all = nullptr; // Show All
  QLabel* m_empty = nullptr;        // no entries yet
  QVBoxLayout* m_rows = nullptr;
  QList<QPointer<QAbstractButton>> m_entries; // from the top
  QTimer* m_refresh = nullptr;
  QTimer* m_read = nullptr;
  bool m_shown = false; // between pageShown and pageHidden
  QString m_logged;
};

} // namespace mitcad
