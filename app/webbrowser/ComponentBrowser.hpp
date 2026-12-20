// SPDX-License-Identifier: MIT
#pragma once

// Insert › Component from Web (mitcad#1579, app/COMMANDS.md "Component from
// Web"): a browser window (Qt WebEngine) with the user's own sites, whose
// downloads of the formats MitCad imports, and zips of them, come into the
// open design as components. The browser is the Chromium Embedded Framework
// (CefView). Built as the module mitcad-webbrowser of the web browser
// component where the CEF distribution is (MITCAD_CEF_ROOT,
// app/CMakeLists.txt) and loaded by the application at run time; it asks the
// application for the rest through ComponentBrowserHost.

#include <QDialog>
#include <QString>
#include <QUrl>

#include "ComponentBrowserHost.hpp"
#include "ComponentWebFiles.hpp"
#include "TutorialPageRules.hpp"

class QLabel;
class QLineEdit;
class QProgressBar;
class QToolButton;

namespace mitcad {

class CefView;

class ComponentBrowser : public QDialog {
  Q_OBJECT

public:
  // `host` brings a downloaded file into the design: a Component into the
  // open design, then Move, or a Document as a design of its own, as Import
  // opens it (true while that import still reads the file).
  ComponentBrowser(ComponentBrowserHost* host, QWidget* parent);
  ~ComponentBrowser() override;

  // For the tests (TestDriver's invoke-widget): follows the first link of
  // the page whose text or address contains `text`, as a click would. Only
  // in a test run (MITCAD_TEST_INPUT), and only the link it found, by a
  // one-off key (mitcad#2615); clicked once the page is laid out for the
  // view's present size (mitcad#3423).
  Q_INVOKABLE void clickLink(const QString& text);
  // The host's note under the page (interface 4, mitcad#2281): a download
  // that waits for the open command, comes in when it closes, or is
  // dropped with the design.
  Q_INVOKABLE void showHostNote(const QString& note, bool warning);
  // For the tests (TestDriver's invoke-widget, mitcad#5745): logs what the
  // browser's loop did since the last such line (`Component browser loop:
  // <n> work call(s) in <ms> ms (…)`, cef::loopReport) and counts afresh.
  Q_INVOKABLE void logLoop();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  // The browser's loop reported as the window opens and closes (mitcad#5745,
  // cef::browserShown).
  void showEvent(QShowEvent* event) override;
  void hideEvent(QHideEvent* event) override;

private:
  // The clickLink under way asked again a moment later (mitcad#3423).
  void askLinkAgain();
  void showStartPage();
  void openAddress(const QString& typed);
  void showSitesMenu();
  void editSites(bool addThisPage);
  void clearBrowsingData();
  // A download about to start: its path in a new temporary folder, or
  // empty when it is refused (the format filter by its name).
  QString downloadStarting(const QString& suggestedName, const QUrl& url);
  // Its progress, or its end (CefView::downloadUpdated).
  void downloadUpdated(quint32 id, qint64 received, qint64 total, int state, const QString& path,
                       const QString& reason);
  // A finished download (or a file of a zip): checked by its content, then
  // imported. False when it was refused or its import failed.
  bool importFile(const QString& path, bool* keep);
  void importZip(const QString& path, const QString& folder, bool* keep);
  void showNote(const QString& text, bool warning);
  void updateNavigation();
  // What the address field shows of a page's address (empty for the start
  // page and about:blank).
  static QString shownAddress(const QUrl& url);

  ComponentBrowserHost* m_host = nullptr;
  WebDownloadFolders m_folders;
  CefView* m_view = nullptr;
  // The clickLink under way, if any (mitcad#2615, mitcad#3423).
  tutorialrules::LinkClick m_click;
  QLineEdit* m_address = nullptr;
  // The page's address as the field shows it; the user's edit since the last
  // navigation (kept over the page's address changes); the field follows the
  // page although it has the focus (after the user's own navigation).
  QString m_pageAddress;
  bool m_addressEdited = false;
  bool m_followPage = false;
  QToolButton* m_back = nullptr;
  QToolButton* m_forward = nullptr;
  QToolButton* m_reload = nullptr;
  QToolButton* m_sites = nullptr;
  QLabel* m_note = nullptr;
  QProgressBar* m_progress = nullptr;
  // Downloads under way; a new one waits for none.
  int m_downloading = 0;
};

} // namespace mitcad
