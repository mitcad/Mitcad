// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "BrowserPanel.hpp"

namespace mitcad {

// The Notebook in the Browser: what its folder, its page folders, its pages
// and Named Places and the rows of single annotations are called, hold and
// offer, read from the `notebook` and the `annotations` queries' answers.
// Plain functions: BrowserPanel makes the rows, BrowserController the menus,
// DocumentHost::runNotebookAction does what an entry says.

// One entry of a row's menu. `action` is what runNotebookAction gets with
// the row; entries with the same `group` (not empty) go into one submenu.
struct NotebookEntry {
  QString icon;
  QString text;
  QString action;
  QString group;
  bool checkable = false;
  bool checked = false;
  bool separatorBefore = false;
};

// The pages (of the `notebook` query) of a component in the Notebook's
// order, `folder` alone or, with a null folder, all of them.
QJsonArray notebookPagesOf(const QJsonObject& notebook, const QString& component, const QString& folder = QString());
// The paths of a component's page folders directly in `parent` (empty: the
// Notebook itself), those that only pages name too, in their order.
QStringList notebookFoldersIn(const QJsonObject& notebook, const QString& component, const QString& parent);
// Every folder path of a component.
QStringList notebookFoldersOf(const QJsonObject& notebook, const QString& component);
QJsonArray namedPlacesOf(const QJsonObject& notebook, const QString& component);
QJsonObject notebookPage(const QJsonObject& notebook, const QString& id);
// Whether the component's pins are shown (its Notebook's eye).
bool notebookPinsShown(const QJsonObject& notebook, const QString& component);
// Whether a component has a Notebook folder: the root always, another one
// when it has a page, a page folder or a Named Place.
bool hasNotebook(const QJsonObject& notebook, const QString& component, bool root);
// The to-dos of every page that are open, and to check.
int openTodoCount(const QJsonObject& notebook);
int todosToCheck(const QJsonObject& notebook);
// Before which page (its id; empty: the end) a page goes to stand one place
// up or down in its folder; `possible` false when it is there already.
QString pageBefore(const QJsonObject& notebook, const QString& id, bool up, bool& possible);

// How an annotation is shown: full, name, number or hidden.
QString annotationShows(const QJsonObject& annotation);

// Whether a right click on such a row keeps what is selected: its menu pins
// the page to it or gives it a name.
bool notebookMenuTakesSelection(BrowserNode::Type type);

// The entries of a row's menu that are the Notebook's or an annotation's;
// none for another row. The row's Hide or Show, Rename and Delete are the
// Browser's own and are not among them.
std::vector<NotebookEntry> notebookEntries(const BrowserNode& node, const QJsonObject& notebook,
                                           const QJsonArray& annotations);

} // namespace mitcad
