// SPDX-License-Identifier: MIT
#pragma once

// MitCad links in the application (mitcad#2403): `mitcad://` links that
// the operating system hands to MitCad when a web page's **Open in MitCad**
// is clicked, delivered to the window that opens them
// (cloud/MainWindowCloudLinks.cpp).
//
// How a link arrives:
// - Windows and Linux: as the start's argument (`mitcad "mitcad://…"`, the
//   scheme registered by the installer and the desktop file). A start with
//   a link first asks a running MitCad of the same user to take it
//   (forwardLink): the link alone goes through a local socket
//   (CloudLinkData.hpp's socketName: per user, a folder of the user's own,
//   the socket's access limited to the user), the running MitCad comes to
//   the front and opens it, and the new start ends. Without a running
//   MitCad it starts with the link.
// - macOS: the system sends the running (or starting) MitCad an open
//   request with the URL (FileOpenFilter), as Finder does for files.
//
// The receiver (LinkReceiver) listens on that socket while MitCad runs
// (unless another MitCad of the same settings does already). It takes one
// link per connection, of at most kMaxForwardedBytes, answers "ok" or
// "refused" and closes it; nothing but the link's text is read. Every link,
// from any of the three ways, waits until the window is ready, no dialog
// is open and no design is opening (mitcad#6763), then goes to the handler
// one at a time, where the core's strict parser reads it before anything
// else happens.
//
// Logs (for the UI tests; the links' ids only in the log): "Links:
// listening for the links of later starts", "Links: another MitCad takes
// the links", "Links: not listening: <why>", "Links: forwarded to the
// running MitCad", "Links: a later start's link refused (too long|not
// text|timed out)".

#include <functional>

#include <QGroupBox>
#include <QObject>
#include <QString>
#include <QVector>

#include "../framework/BackgroundCheck.hpp"

class QCheckBox;
class QLabel;
class QLocalServer;
class QPushButton;
class QShowEvent;

namespace mitcad {

class LinkReceiver : public QObject {
  Q_OBJECT

public:
  // Where a link came from (the log's words: "argument", "another start",
  // "system", "test").
  enum class Source { Argument, Forwarded, System, Test };
  static QString sourceName(Source source);

  explicit LinkReceiver(QObject* parent = nullptr);
  ~LinkReceiver() override;

  // Listens for the links of later starts, unless another MitCad does;
  // false when not listening (the reason logged).
  bool listen();

  // A link to open; it waits for the handler, for no dialog to be open and
  // for no design to be opening (setBusy).
  void deliver(const QString& link, Source source);
  // The window is ready: what waits is delivered, and what comes later.
  void setHandler(std::function<void(const QString& link, Source source)> handler);
  // Whether the next link must wait now, as FileOpenFilter::setBusy.
  void setBusy(std::function<bool()> busy);
  // A link has not gone to the handler yet: a file the system sent after it
  // waits for it.
  bool waiting() const { return !m_pending.isEmpty(); }

  // The one receiver of the application (tests deliver links through it).
  static LinkReceiver* instance();

private:
  void accept();
  void schedule();
  void deliverNext();

  struct Pending {
    QString link;
    Source source = Source::Argument;
  };

  QLocalServer* m_server = nullptr;
  std::function<void(const QString&, Source)> m_handler;
  std::function<bool()> m_busy;
  QVector<Pending> m_pending;
  bool m_scheduled = false;
};

// A start with a link: the link handed to the running MitCad of the same
// user and settings (true: it took it, this start may end), else false
// (none runs; `why` says what failed when one seemed to).
bool forwardLink(const QString& link, QString* why = nullptr);

// Preferences › Links (mitcad#2403): Open MitCad Cloud links (on by
// default; while MitCad Cloud is on) and Ask before opening a MitCad Cloud
// link: someone else's design shows its panel first and a lesson its
// question (mitcad#2459), back after the question's "Don't ask again".
// Each box saves at once. Object names for the UI tests:
// preferencesLinksCloud, preferencesLinksAsk. Logs "Preferences: MitCad
// Cloud links on|off", "Preferences: ask before opening links on|off".
// Below them (mitcad#2450, LinkScheme.hpp) where the links open (this
// MitCad, another MitCad, nothing), checked as the page shows, and Make
// This MitCad Open Links, which registers this MitCad even after the start
// question's Don't ask again and shows the new state at once; its result
// goes to the status bar (schemeMessage). Object names
// preferencesLinksScheme (the line) and preferencesLinksRegister.
class LinkPreferencesBox : public QGroupBox {
  Q_OBJECT

public:
  explicit LinkPreferencesBox(QWidget* parent = nullptr);
  // The saved values shown again (after Restore Defaults).
  void refresh();

signals:
  void changed();
  // A registration's result in words, for the status bar.
  void schemeMessage(const QString& text, bool error);

protected:
  void showEvent(QShowEvent* event) override;

private:
  // Where the links open: checked off the UI thread ("Looking…"
  // meanwhile, mitcad#5518), unless `atOnce` or macOS's system decides.
  void showScheme(bool atOnce = false);

  QCheckBox* m_open = nullptr;
  QCheckBox* m_ask = nullptr;
  QLabel* m_scheme = nullptr;
  QPushButton* m_register = nullptr;
  bool m_schemeShown = false;
  BackgroundChecks m_schemeChecks; // where the links open, off the UI thread (mitcad#5518)
};

} // namespace mitcad
