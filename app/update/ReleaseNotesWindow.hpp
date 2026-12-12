// SPDX-License-Identifier: MIT
#pragma once

// The notes of the releases since the installed version (mitcad#4362,
// docs/updates.md): when the offered version is more than one release above
// the installed one, Release Notes opens this window instead of the
// release's page. Read-only: each release under its version, with its date
// and a link to its page, newest first, its notes rendered from Markdown
// (no HTML, no images loaded); a link opens in the browser. At most 100
// releases, then a link to the page of all releases.

#include <functional>

#include <QDialog>
#include <QList>
#include <QString>

class QTextBrowser;
class QUrl;

namespace mitcad {

// One release of core/update's answer (update_notes_new's notes()).
struct ReleaseNoteEntry {
  QString version;
  QString date; // YYYY-MM-DD, or empty
  QString page; // an HTTPS address, or empty
  QString body; // Markdown, or empty
};

struct ReleaseNotesList {
  QList<ReleaseNoteEntry> releases; // the highest version first
  bool more = false; // older releases of the range are not in it
};

// core/update's JSON; an empty list for anything else.
ReleaseNotesList releaseNotesFromJson(const QString& json);

// The page of all releases: the older ones, beyond the window's 100.
inline constexpr char kAllReleasesUrl[] = "https://github.com/mitcad/Mitcad/releases";

class ReleaseNotesWindow : public QDialog {
  Q_OBJECT

public:
  // `openUrl` opens a link of the notes (the browser; the UI tests log it).
  ReleaseNotesWindow(const QString& installed, const ReleaseNotesList& list,
                     std::function<void(const QUrl&)> openUrl, QWidget* parent = nullptr);

  // "Release Notes Since <installed>".
  static QString title(const QString& installed);
  // The window's text: each release's heading, its date and page, its
  // notes, separated by rules; then the link to the older releases.
  static QString markdown(const ReleaseNotesList& list);
  // The log's line of what the window shows (the UI tests read it).
  static QString describe(const QString& installed, const ReleaseNotesList& list);

  QTextBrowser* browser() const { return m_browser; }

private:
  void linkClicked(const QUrl& url);

  QTextBrowser* m_browser = nullptr;
  std::function<void(const QUrl&)> m_openUrl;
};

} // namespace mitcad
