// SPDX-License-Identifier: MIT
// The Notebook in the Browser (browser/BrowserNotebook, mitcad#8137) from a
// synthetic answer of the `notebook` query: its page folders with those only
// pages name, which row a page goes before to move one place in its folder,
// when a component has a Notebook of its own, and what a page's and an
// annotation's menu offer and check.
#include "UnitTests.hpp"
#include "browser/BrowserNotebook.hpp"

#include <algorithm>
#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_notebook.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject page(const QString& id, const QString& component, const QString& folder, int open, int toCheck) {
  return {{QStringLiteral("id"), id},
          {QStringLiteral("component"), component},
          {QStringLiteral("folder"), folder},
          {QStringLiteral("open"), open},
          {QStringLiteral("to_check"), toCheck}};
}

// The root's pages N1, N2 and N3 in no folder and N4 in Tests/Load, a
// folder that only the page names; Ideas is an empty folder. The component
// C2 has a Named Place alone, C3 nothing.
QJsonObject notebook() {
  QJsonObject pinned = page(QStringLiteral("N2"), QStringLiteral("C1"), QString(), 0, 1);
  pinned.insert(QStringLiteral("pin"), QJsonObject{{QStringLiteral("shows"), QStringLiteral("title")}});
  return {{QStringLiteral("pages"),
           QJsonArray{page(QStringLiteral("N1"), QStringLiteral("C1"), QString(), 2, 0), pinned,
                      page(QStringLiteral("N4"), QStringLiteral("C1"), QStringLiteral("Tests/Load"), 1, 1),
                      page(QStringLiteral("N3"), QStringLiteral("C1"), QString(), 0, 0)}},
          {QStringLiteral("folders"), QJsonArray{QJsonObject{{QStringLiteral("component"), QStringLiteral("C1")},
                                                             {QStringLiteral("path"), QStringLiteral("Ideas")}}}},
          {QStringLiteral("places"), QJsonArray{QJsonObject{{QStringLiteral("component"), QStringLiteral("C2")},
                                                            {QStringLiteral("name"), QStringLiteral("Seat")}}}},
          {QStringLiteral("hidden_pins"), QJsonArray{QStringLiteral("C2")}}};
}

void contentTests() {
  const QJsonObject all = notebook();
  const QString root = QStringLiteral("C1");
  CHECK(notebookFoldersIn(all, root, QString()) == QStringList({QStringLiteral("Ideas"), QStringLiteral("Tests")}));
  CHECK(notebookFoldersIn(all, root, QStringLiteral("Tests")) == QStringList({QStringLiteral("Tests/Load")}));
  CHECK(notebookFoldersIn(all, root, QStringLiteral("Ideas")).isEmpty());
  // Every page, those in no folder, those in one.
  CHECK(notebookPagesOf(all, root).size() == 4);
  CHECK(notebookPagesOf(all, root, QStringLiteral("")).size() == 3);
  CHECK(notebookPagesOf(all, root, QStringLiteral("Tests/Load")).size() == 1);
  CHECK(openTodoCount(all) == 3);
  CHECK(todosToCheck(all) == 2);
  CHECK(hasNotebook({}, root, true));
  CHECK(hasNotebook(all, QStringLiteral("C2"), false));
  CHECK(!hasNotebook(all, QStringLiteral("C3"), false));
  CHECK(notebookPinsShown(all, root));
  CHECK(!notebookPinsShown(all, QStringLiteral("C2")));
}

void orderTests() {
  const QJsonObject all = notebook();
  bool possible = true;
  // The first of its folder goes only down, before the third.
  CHECK(pageBefore(all, QStringLiteral("N1"), true, possible).isEmpty() && !possible);
  CHECK(pageBefore(all, QStringLiteral("N1"), false, possible) == QStringLiteral("N3") && possible);
  CHECK(pageBefore(all, QStringLiteral("N2"), true, possible) == QStringLiteral("N1") && possible);
  // The page before the last goes to the end: before none.
  CHECK(pageBefore(all, QStringLiteral("N2"), false, possible).isEmpty() && possible);
  // Over the page of another folder.
  CHECK(pageBefore(all, QStringLiteral("N3"), true, possible) == QStringLiteral("N2") && possible);
  CHECK(pageBefore(all, QStringLiteral("N4"), true, possible).isEmpty() && !possible);
  CHECK(pageBefore(all, QStringLiteral("N9"), false, possible).isEmpty() && !possible);
}

const NotebookEntry* entry(const std::vector<NotebookEntry>& entries, const QString& action) {
  const auto found = std::find_if(entries.begin(), entries.end(),
                                  [&action](const NotebookEntry& e) { return e.action == action; });
  return found == entries.end() ? nullptr : &*found;
}

void menuTests() {
  const QJsonObject all = notebook();
  BrowserNode row;
  row.type = BrowserNode::Type::Page;
  row.uid = QStringLiteral("N1");
  row.component = QStringLiteral("C1");
  std::vector<NotebookEntry> entries = notebookEntries(row, all, {});
  CHECK(entry(entries, QStringLiteral("pin")) != nullptr);
  CHECK(entry(entries, QStringLiteral("unpin")) == nullptr);
  CHECK(entry(entries, QStringLiteral("up")) == nullptr);
  CHECK(entry(entries, QStringLiteral("down")) != nullptr);
  const NotebookEntry* none = entry(entries, QStringLiteral("folder:"));
  CHECK(none != nullptr && none->checked);
  const NotebookEntry* nested = entry(entries, QStringLiteral("folder:Tests/Load"));
  CHECK(nested != nullptr && !nested->checked);
  // A page with a pin: what the pin shows is checked, once.
  row.uid = QStringLiteral("N2");
  entries = notebookEntries(row, all, {});
  CHECK(entry(entries, QStringLiteral("unpin")) != nullptr);
  const NotebookEntry* title = entry(entries, QStringLiteral("shows:title"));
  CHECK(title != nullptr && title->checked);
  const NotebookEntry* lines = entry(entries, QStringLiteral("shows:first_lines"));
  CHECK(lines != nullptr && !lines->checked);

  // Export and Import are the whole Notebook's, on the root's row alone.
  BrowserNode folder;
  folder.type = BrowserNode::Type::Notebook;
  CHECK(entry(notebookEntries(folder, all, {}), QStringLiteral("export")) != nullptr);
  folder.occurrence = QStringLiteral("O1");
  CHECK(entry(notebookEntries(folder, all, {}), QStringLiteral("export")) == nullptr);

  // An annotation shown by its number; a hidden one is Hidden whatever it
  // showed before.
  BrowserNode annotation;
  annotation.type = BrowserNode::Type::Annotation;
  annotation.uid = QStringLiteral("Note 1");
  QJsonObject note{{QStringLiteral("name"), QStringLiteral("Note 1")},
                   {QStringLiteral("shows"), QStringLiteral("number")}};
  CHECK(annotationShows(note) == QStringLiteral("number"));
  std::vector<NotebookEntry> shown = notebookEntries(annotation, all, {note});
  const NotebookEntry* number = entry(shown, QStringLiteral("annotation:number"));
  CHECK(number != nullptr && number->checked);
  note.insert(QStringLiteral("visible"), false);
  CHECK(annotationShows(note) == QStringLiteral("hidden"));
  CHECK(annotationShows({}) == QStringLiteral("full"));
  // Another row has none.
  CHECK(notebookEntries(BrowserNode(), all, {}).empty());

  // A right click keeps the selection where the menu pins or names it.
  using Type = BrowserNode::Type;
  for (const Type type : {Type::Notebook, Type::Page, Type::NamedPlaces, Type::NamedPlace}) {
    CHECK(notebookMenuTakesSelection(type));
  }
  for (const Type type : {Type::PageFolder, Type::OpenTodos, Type::Annotation, Type::Body}) {
    CHECK(!notebookMenuTakesSelection(type));
  }
}

} // namespace

int browserNotebookTests() {
  contentTests();
  orderTests();
  menuTests();
  return failures;
}
MITCAD_UNIT_TEST(browserNotebookTests);
