// SPDX-License-Identifier: MIT
// Release Notes since the installed version (mitcad#4362): core/update's
// answer is read in its order; the window is titled "Release Notes Since
// <installed>" and shows each release under its version, newest first,
// with its date and a link to its page, its Markdown notes rendered and
// HTML in them shown as text, a link to the older releases when the range
// had more than it shows; a web link goes to the browser (the test's
// function), any other is not opened; nothing the notes name is loaded.
// Qt Widgets on the offscreen platform.
#include "UnitTests.hpp"
#include "update/ReleaseNotesWindow.hpp"

#include <cstdio>

#include <QList>
#include <QString>
#include <QTextBrowser>
#include <QTextDocument>
#include <QUrl>
#include <QVariant>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "update_release_notes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::ReleaseNotesList;
using mitcad::ReleaseNotesWindow;

// What core/update answers for installed 0.82.0 and the offer 0.86.0.
const char* const kAnswer = R"json({"releases": [
  {"version": "0.86.0", "date": "2026-12-06", "page": "https://example.org/releases/tag/v0.86.0",
   "body": "## Fixed\n\n- **Fillets** on <b>thin</b> walls\n\n![shot](https://example.org/shot.png)"},
  {"version": "0.85.0", "date": "2026-12-05", "page": "https://example.org/releases/tag/v0.85.0",
   "body": "New: Tools › Preferences › Sketch › Snap"},
  {"version": "0.84.0", "date": "", "page": "", "body": ""},
  {"version": "0.83.0", "date": "2026-12-03", "page": "https://example.org/releases/tag/v0.83.0",
   "body": "See [the guide](https://example.org/guide) and [here](#local)."}],
  "more": false, "reached": true})json";

void readTests() {
  const ReleaseNotesList list = mitcad::releaseNotesFromJson(QString::fromUtf8(kAnswer));
  CHECK(list.releases.size() == 4);
  CHECK(!list.more);
  if (list.releases.size() == 4) {
    CHECK(list.releases[0].version == QStringLiteral("0.86.0"));
    CHECK(list.releases[0].date == QStringLiteral("2026-12-06"));
    CHECK(list.releases[0].page == QStringLiteral("https://example.org/releases/tag/v0.86.0"));
    CHECK(list.releases[3].version == QStringLiteral("0.83.0"));
  }
  CHECK(mitcad::releaseNotesFromJson(QStringLiteral("not JSON")).releases.isEmpty());
  CHECK(mitcad::releaseNotesFromJson(QStringLiteral(R"({"releases": [{"body": "x"}], "more": true})"))
            .releases.isEmpty());
}

void windowTests() {
  const ReleaseNotesList list = mitcad::releaseNotesFromJson(QString::fromUtf8(kAnswer));
  CHECK(ReleaseNotesWindow::title(QStringLiteral("0.82.0")) == QStringLiteral("Release Notes Since 0.82.0"));
  CHECK(ReleaseNotesWindow::describe(QStringLiteral("0.82.0"), list) ==
        QStringLiteral("Release notes window: Release Notes Since 0.82.0: 0.86.0, 0.85.0, 0.84.0, 0.83.0"));

  QList<QUrl> opened;
  ReleaseNotesWindow window(QStringLiteral("0.82.0"), list, [&opened](const QUrl& url) { opened.append(url); });
  CHECK(window.windowTitle() == QStringLiteral("Release Notes Since 0.82.0"));
  CHECK(!window.isModal());
  QTextBrowser* text = window.browser();
  CHECK(text != nullptr && text->isReadOnly());
  if (text == nullptr) {
    return;
  }
  const QString plain = text->toPlainText();
  // Newest first, each under its version with its date and page.
  const qsizetype v86 = plain.indexOf(QStringLiteral("MitCad 0.86.0"));
  const qsizetype v85 = plain.indexOf(QStringLiteral("MitCad 0.85.0"));
  const qsizetype v84 = plain.indexOf(QStringLiteral("MitCad 0.84.0"));
  const qsizetype v83 = plain.indexOf(QStringLiteral("MitCad 0.83.0"));
  CHECK(v86 >= 0 && v86 < v85 && v85 < v84 && v84 < v83);
  CHECK(plain.contains(QStringLiteral("Released 2026-12-06 · Release page")));
  CHECK(plain.contains(QStringLiteral("No notes were written for this release.")));
  CHECK(plain.contains(QStringLiteral("New: Tools › Preferences › Sketch › Snap")));
  // Markdown rendered; HTML in the notes is text, not markup.
  CHECK(plain.contains(QStringLiteral("Fillets on <b>thin</b> walls")));
  CHECK(!plain.contains(QStringLiteral("**Fillets**")));
  CHECK(!plain.contains(QStringLiteral("Older releases")));
  const QString html = text->toHtml();
  CHECK(html.contains(QStringLiteral("https://example.org/releases/tag/v0.86.0")));
  CHECK(html.contains(QStringLiteral("https://example.org/guide")));
  // Nothing the notes name is loaded.
  CHECK(!text->loadResource(QTextDocument::ImageResource, QUrl(QStringLiteral("https://example.org/shot.png")))
             .isValid());

  // A web link goes to the browser; a local one is not opened.
  emit text->anchorClicked(QUrl(QStringLiteral("https://example.org/guide")));
  emit text->anchorClicked(QUrl(QStringLiteral("#local")));
  emit text->anchorClicked(QUrl(QStringLiteral("file:///etc/passwd")));
  CHECK(opened.size() == 1);
  if (opened.size() == 1) {
    CHECK(opened[0] == QUrl(QStringLiteral("https://example.org/guide")));
  }
}

void moreTests() {
  ReleaseNotesList list;
  for (int minor = 200; minor > 100; --minor) {
    mitcad::ReleaseNoteEntry entry;
    entry.version = QStringLiteral("1.%1.0").arg(minor);
    entry.body = QStringLiteral("- a change");
    list.releases.append(entry);
  }
  list.more = true;
  const QString markdown = ReleaseNotesWindow::markdown(list);
  CHECK(markdown.contains(
      QStringLiteral("[Older releases are on the releases page](<https://github.com/mitcad/Mitcad/releases>)")));
  CHECK(markdown.indexOf(QStringLiteral("MitCad 1.101.0")) < markdown.indexOf(QStringLiteral("Older releases")));
  CHECK(ReleaseNotesWindow::describe(QStringLiteral("0.0.0"), list)
            .endsWith(QStringLiteral("1.101.0; older releases on the releases page")));
  ReleaseNotesWindow window(QStringLiteral("0.0.0"), list, nullptr);
  CHECK(window.browser()->toHtml().contains(QStringLiteral("https://github.com/mitcad/Mitcad/releases")));
}

} // namespace

int updateReleaseNotesTests() {
  readTests();
  windowTests();
  moreTests();
  return failures;
}
MITCAD_UNIT_TEST(updateReleaseNotesTests);
