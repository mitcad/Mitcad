// SPDX-License-Identifier: MIT
#pragma once

// Settings sync in the application (mitcad#1959, app/COMMANDS.md "Settings
// sync"): the thin layer between the application's QSettings and the core,
// which holds the catalogue of settings, the merge and the profiles
// (core/cloud/src/settings). One for the whole application; each document
// window attaches itself.
//
// - **Off until turned on here.** Signing in changes nothing: only
//   start(), the user's choice on Preferences › Sync, turns it on. While it
//   is off nothing here asks the service or reads a setting for it.
// - A changed setting goes to the profile a moment after the last change
//   (kTickMs), the user's library files are looked at every kFilesMs.
// - A change of the profile, told live, is applied to the open windows at
//   once, as Import Settings applies a file. While Preferences or another
//   dialog is open it waits, so that the dialog does not write older
//   values over it.
// - A setting the organization's profile locks and that was changed anyway
//   (a menu, a panel) goes back at once, and the status bar says why.
// - A failed round is tried again after kRetryMs; signed out, it waits for
//   the same account's sign-in.
//
// Only the keys the core's catalogue calls synced are read here
// (settings_keys); no other setting gets into a command.
//
// Logs "Settings sync: …" for the UI tests; never a setting's value.

#include <functional>

#include <QElapsedTimer>
#include <QHash>
#include <QJsonObject>
#include <QList>
#include <QMap>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVariant>

#include "../framework/NoticeLevel.hpp"

class QTimer;

namespace mitcad {

class CloudController;

class SettingsSync : public QObject {
  Q_OBJECT

public:
  // What a document window does for it.
  struct Host {
    CloudController* cloud = nullptr;
    // The Settings window (macOS) is open: like a dialog, it holds values.
    std::function<bool()> settingsShown;
    // Writes the values (invalid: back to the default) and applies them to
    // the open windows as Import Settings does; the groups they belong to.
    std::function<QStringList(const QMap<QString, QVariant>& values)> apply;
    // Another window applied these groups: what this one keeps of them is
    // read again.
    std::function<void(const QStringList& groups)> follow;
    // The Docked panels' arrangement written to its settings as it is now.
    std::function<void()> keepLayout;
    std::function<void(const QString& message, NoticeLevel level)> status;
    // A command's name by its id ("" unknown).
    std::function<QString(const QString& id)> commandName;
  };

  using Done = std::function<void(const QJsonObject& answer)>;

  static SettingsSync& instance();

  // A document window with its cloud controller; it goes with the
  // controller.
  void attach(Host host);

  // The core's state (settings_sync_state): on, paused, the profile, the
  // organization's locks, the last sync.
  const QJsonObject& state() const { return m_state; }
  bool on() const;
  // What the organization's profile locks here (keys, or "units/*").
  QStringList locks() const;
  // Signed in for projects in some window; its account's name.
  bool signedIn() const;
  QString accountName() const;
  // This computer's name, offered until sync is on.
  static QString computerName();
  // A command of the page runs.
  bool busy() const { return m_asking > 0; }

  // The page's commands; `done` gets the answer (its error in words with
  // cloudErrorText). None of them applies a setting: takeNow() does, once
  // Preferences has closed.
  void askProfiles(Done done);
  // What following `profile` would change here; with `base` what basing it
  // on that organization's profile would, with `clearBase` on none.
  void askPreview(const QString& profile, const QString& base, bool clearBase, Done done);
  void startNew(const QString& name, Done done);
  void follow(const QString& profile, Done done);
  // settings_sync_edit; a round follows when this computer's profile
  // changed.
  void edit(const QString& profile, const QString& action, const QJsonObject& fields, Done done);
  void renameComputer(const QString& name, Done done);
  void setOwnShortcuts(bool own);
  void syncNow(Done done);
  void stop();

  // Applies what waits, without waiting for the next look.
  void takeNow();
  // The keys stored now, for dropNewDefaults().
  static QStringList storedKeys();
  // Preferences closed as OK to take a profile, which stored the settings of
  // all its pages: those that had no value before (`before`, storedKeys()
  // as it opened) and are at their default are not the user's and have none
  // again.
  void dropNewDefaults(const QStringList& before);

signals:
  // The state changed (also as a round ended).
  void changed();

private:
  explicit SettingsSync(QObject* parent);

  struct Synced {
    QString category;
    QString label;
    bool restart = false;
  };

  CloudController* cloud() const;
  void prune();
  QJsonObject command(const char* name);
  QJsonObject now(const char* name, QJsonObject fields = {});
  void ask(const char* name, const QJsonObject& fields, Done done);
  void send(const char* name, const QJsonObject& fields, Done done);
  // The stored values of the synced settings, by key.
  QJsonObject values();
  QJsonObject labels(const QJsonObject& values) const;

  void accountChanged();
  void readState();
  void setState(const QJsonObject& state);
  void look();
  void round(const QString& asking);
  void roundEnded(const QJsonObject& answer);
  void take();
  bool mayApply() const;
  void status(const QString& message, NoticeLevel level) const;

  QList<Host> m_hosts;
  QList<QPointer<CloudController>> m_controllers; // of m_hosts, in order
  QHash<QString, Synced> m_synced;
  QSet<QString> m_known; // the keys the catalogue was asked about
  QJsonObject m_state;
  QJsonObject m_seen;      // the values at the last look
  bool m_pending = false;  // they changed since they were last compared
  bool m_waiting = false;  // the profile's changes wait to be applied
  bool m_waitTold = false; // and that was logged
  QTimer* m_timer = nullptr;
  QElapsedTimer m_files;
  QElapsedTimer m_rounded;
  QPointer<CloudController> m_runner; // the round's window
  bool m_connected = false;           // the live events, at the last look
  bool m_running = false;
  bool m_again = false;
  QString m_againAsking;
  int m_repeats = 0;
  bool m_retry = false;
  int m_asking = 0;
};

} // namespace mitcad
