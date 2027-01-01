// SPDX-License-Identifier: MIT
// The text field of a page of the Notebook (mitcad#8137, notebook/PageText):
// what Enter begins the next line with, a link written in place of the words
// typed, a list's sign put on and taken off, and the page read again under the
// user's cursor.
#include "UnitTests.hpp"
#include "notebook/PageText.hpp"

#include <cstdio>

#include <QApplication>
#include <QEvent>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeyEvent>
#include <QString>
#include <QStringList>
#include <QTextCursor>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "page_text.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The model's answer for a text: plain lines.
mitcad::PageShown plain(const QString& text) {
  QJsonArray lines;
  for (qsizetype i = 0; i <= text.count(QLatin1Char('\n')); ++i) {
    lines.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("paragraph")}});
  }
  return mitcad::pageShown({{QStringLiteral("text"), text}, {QStringLiteral("lines"), lines}});
}

void enter(mitcad::PageText& page) {
  QKeyEvent press(QEvent::KeyPress, Qt::Key_Return, Qt::NoModifier, QStringLiteral("\r"));
  QApplication::sendEvent(&page, &press);
}

void cursorAt(mitcad::PageText& page, int position) {
  QTextCursor cursor = page.textCursor();
  cursor.setPosition(position);
  page.setTextCursor(cursor);
}

void nextLines() {
  const auto next = [](const char* line, bool ends) {
    bool found = !ends;
    const QString sign = mitcad::nextLineSign(QString::fromLatin1(line), found);
    return found == ends ? sign : QStringLiteral("wrong end");
  };
  CHECK(next("- a rib", false) == QStringLiteral("- "));
  CHECK(next("  * a rib", false) == QStringLiteral("  * "));
  CHECK(next("9. a rib", false) == QStringLiteral("10. "));
  // The next to-do is open, whatever this one is.
  CHECK(next("- [x] a rib", false) == QStringLiteral("- [ ] "));
  CHECK(next("- [ ] ", true) == QStringLiteral("- [ ] "));
  CHECK(next("a rib", false).isEmpty());
  CHECK(next("-5 mm", false).isEmpty());
}

void aPageIsRead() {
  const mitcad::PageShown page = mitcad::pageShown(
      {{QStringLiteral("text"), QStringLiteral("- [ ] [[Rib 3]]")},
       {QStringLiteral("todos"), true},
       {QStringLiteral("links"), QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Rib 3")},
                                                        {QStringLiteral("state"), QStringLiteral("found")}}}},
       {QStringLiteral("lines"),
        QJsonArray{QJsonObject{
            {QStringLiteral("kind"), QStringLiteral("todo")},
            {QStringLiteral("status"), QStringLiteral("open")},
            {QStringLiteral("todo"), 12},
            {QStringLiteral("lead"), QJsonArray{0, 6}},
            {QStringLiteral("hide"), QJsonArray{QJsonArray{6, 8}, QJsonArray{13, 15}}},
            {QStringLiteral("runs"), QJsonArray{QJsonObject{{QStringLiteral("from"), 8},
                                                            {QStringLiteral("to"), 13},
                                                            {QStringLiteral("link"), 0}}}}}}}});
  CHECK(page.lines.size() == 1);
  if (page.lines.size() != 1 || page.lines.first().runs.size() != 1) {
    return;
  }
  const mitcad::PageLine& line = page.lines.first();
  CHECK(line.todo == 12 && line.leadFrom == 0 && line.leadTo == 6 && line.hide.size() == 2);
  // The run has what its link is now.
  CHECK(line.runs.first().state == QStringLiteral("found") && line.runs.first().name == QStringLiteral("Rib 3"));
}

void writing() {
  mitcad::PageText page;
  page.read = plain;

  page.setPage(plain(QStringLiteral("- [ ] one")), false);
  page.moveCursor(QTextCursor::End);
  enter(page);
  CHECK(page.pageText() == QStringLiteral("- [ ] one\n- [ ] "));
  enter(page); // an empty item ends the list
  CHECK(page.pageText() == QStringLiteral("- [ ] one\n"));

  page.setPage(plain(QStringLiteral("See ![[wi")), false);
  page.moveCursor(QTextCursor::End);
  const QJsonObject target{{QStringLiteral("page"), 1}};
  page.insertLink(QStringLiteral("width"), target);
  CHECK(page.pageText() == QStringLiteral("See ![[width]]"));
  // The item is chosen for this link, wherever it goes, and for no other.
  const auto chosenAt = [&target](int line, int column) {
    return QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("width")},
                                  {QStringLiteral("target"), target},
                                  {QStringLiteral("line"), line},
                                  {QStringLiteral("column"), column}}};
  };
  CHECK(page.chosenLinks() == chosenAt(0, 7));
  cursorAt(page, 0);
  page.insertAtCursor(QStringLiteral("![[width]]\n"));
  page.goToLine(1);
  page.setHeading(1);
  CHECK(page.pageText() == QStringLiteral("![[width]]\n# See ![[width]]"));
  CHECK(page.chosenLinks() == chosenAt(1, 9));
  page.replaceLine(1, QStringLiteral("# See"));
  CHECK(page.chosenLinks().isEmpty());

  page.setPage(plain(QStringLiteral("one\ntwo")), false);
  page.selectAll();
  page.setListSign(QStringLiteral("1. "));
  CHECK(page.pageText() == QStringLiteral("1. one\n2. two"));
  page.selectAll();
  page.setListSign(QStringLiteral("- [ ] "));
  CHECK(page.pageText() == QStringLiteral("- [ ] one\n- [ ] two"));
  page.selectAll();
  page.setListSign(QStringLiteral("- [ ] "));
  CHECK(page.pageText() == QStringLiteral("one\ntwo"));

  // Another's edit above the cursor: it stays at its word.
  cursorAt(page, 5);
  page.setPage(plain(QStringLiteral("one more\ntwo")), true);
  CHECK(page.pageText() == QStringLiteral("one more\ntwo"));
  CHECK(page.currentLine() == 1 && page.textCursor().positionInBlock() == 1);
}

// With no page open nothing is read: each read stops what the model computes
// in the background (the selection card's measurement), and an empty answer
// is asked for again.
void noPageIsNotRead() {
  mitcad::PageText page;
  int reads = 0;
  page.read = [&reads](const QString&) {
    ++reads;
    return mitcad::PageShown();
  };
  page.refresh(); // before the first page
  page.setPage(plain(QStringLiteral("one")), false);
  page.setPage(mitcad::PageShown(), false); // closed
  page.refresh();
  CHECK(reads == 0);
}

// Tab that only passes through the page writes nothing on it: on a list's
// line it would push the line in, and the page be saved so.
void tabPassesThrough() {
  mitcad::PageText page;
  page.read = plain;
  const auto press = [&page](Qt::Key key) {
    QKeyEvent event(QEvent::KeyPress, key, Qt::NoModifier);
    QApplication::sendEvent(&page, &event);
  };
  const auto comes = [&page](Qt::FocusReason reason) {
    QFocusEvent event(QEvent::FocusIn, reason);
    QApplication::sendEvent(&page, &event);
  };
  const QString line = QStringLiteral("- [ ] one");
  page.setPage(plain(line), false);
  comes(Qt::TabFocusReason);
  press(Qt::Key_Tab);
  CHECK(page.pageText() == line);
  comes(Qt::BacktabFocusReason);
  press(Qt::Key_Tab);
  CHECK(page.pageText() == line);
  // Once a key was used in the page, and after a click, Tab is the list's.
  press(Qt::Key_End);
  press(Qt::Key_Tab);
  CHECK(page.pageText() == QStringLiteral("  - [ ] one"));
  page.setPage(plain(line), false);
  comes(Qt::MouseFocusReason);
  press(Qt::Key_Tab);
  CHECK(page.pageText() == QStringLiteral("  - [ ] one"));
}

int pageTextTests() {
  failures = 0;
  nextLines();
  aPageIsRead();
  writing();
  noPageIsNotRead();
  tabPassesThrough();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(pageTextTests);
