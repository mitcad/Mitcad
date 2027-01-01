// SPDX-License-Identifier: MIT
#include "BrowserNotebook.hpp"

#include <QCoreApplication>
#include <QJsonValue>

namespace mitcad {
namespace {

struct Text {
  Q_DECLARE_TR_FUNCTIONS(BrowserNotebook)
};

QString of(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// The part of `path` that is a folder directly in `parent`; empty when it
// is not under it.
QString folderUnder(const QString& path, const QString& parent) {
  const QString prefix = parent.isEmpty() ? QString() : parent + QLatin1Char('/');
  if (path.size() <= prefix.size() || !path.startsWith(prefix)) {
    return {};
  }
  const qsizetype end = path.indexOf(QLatin1Char('/'), prefix.size());
  return end < 0 ? path : path.left(end);
}

int counted(const QJsonObject& notebook, const char* key) {
  int count = 0;
  for (const QJsonValue& value : notebook.value(QStringLiteral("pages")).toArray()) {
    count += value.toObject().value(QLatin1String(key)).toInt();
  }
  return count;
}

} // namespace

QJsonArray notebookPagesOf(const QJsonObject& notebook, const QString& component, const QString& folder) {
  QJsonArray found;
  for (const QJsonValue& value : notebook.value(QStringLiteral("pages")).toArray()) {
    const QJsonObject page = value.toObject();
    if (of(page, "component") == component && (folder.isNull() || of(page, "folder") == folder)) {
      found.append(page);
    }
  }
  return found;
}

QStringList notebookFoldersOf(const QJsonObject& notebook, const QString& component) {
  QStringList paths;
  const auto add = [&paths](const QString& path) {
    // With each folder it is in.
    for (qsizetype at = path.indexOf(QLatin1Char('/')); at >= 0; at = path.indexOf(QLatin1Char('/'), at + 1)) {
      if (!paths.contains(path.left(at))) {
        paths << path.left(at);
      }
    }
    if (!path.isEmpty() && !paths.contains(path)) {
      paths << path;
    }
  };
  for (const QJsonValue& value : notebook.value(QStringLiteral("folders")).toArray()) {
    const QJsonObject folder = value.toObject();
    if (of(folder, "component") == component) {
      add(of(folder, "path"));
    }
  }
  for (const QJsonValue& value : notebookPagesOf(notebook, component)) {
    add(of(value.toObject(), "folder"));
  }
  return paths;
}

QStringList notebookFoldersIn(const QJsonObject& notebook, const QString& component, const QString& parent) {
  QStringList inside;
  for (const QString& path : notebookFoldersOf(notebook, component)) {
    const QString folder = folderUnder(path, parent);
    if (!folder.isEmpty() && !inside.contains(folder)) {
      inside << folder;
    }
  }
  return inside;
}

QJsonArray namedPlacesOf(const QJsonObject& notebook, const QString& component) {
  QJsonArray found;
  for (const QJsonValue& value : notebook.value(QStringLiteral("places")).toArray()) {
    if (of(value.toObject(), "component") == component) {
      found.append(value);
    }
  }
  return found;
}

QJsonObject notebookPage(const QJsonObject& notebook, const QString& id) {
  for (const QJsonValue& value : notebook.value(QStringLiteral("pages")).toArray()) {
    if (of(value.toObject(), "id") == id) {
      return value.toObject();
    }
  }
  return {};
}

bool notebookPinsShown(const QJsonObject& notebook, const QString& component) {
  return !notebook.value(QStringLiteral("hidden_pins")).toArray().contains(QJsonValue(component));
}

bool hasNotebook(const QJsonObject& notebook, const QString& component, bool root) {
  return root || !notebookPagesOf(notebook, component).isEmpty() ||
         !notebookFoldersOf(notebook, component).isEmpty() || !namedPlacesOf(notebook, component).isEmpty();
}

int openTodoCount(const QJsonObject& notebook) { return counted(notebook, "open"); }

int todosToCheck(const QJsonObject& notebook) { return counted(notebook, "to_check"); }

QString pageBefore(const QJsonObject& notebook, const QString& id, bool up, bool& possible) {
  possible = false;
  const QJsonObject page = notebookPage(notebook, id);
  if (page.isEmpty()) {
    return {};
  }
  const QString folder = of(page, "folder");
  // Never null: a page in no folder moves among those in none.
  const QJsonArray beside = notebookPagesOf(notebook, of(page, "component"), folder.isNull() ? QStringLiteral("") : folder);
  for (qsizetype i = 0; i < beside.size(); ++i) {
    if (of(beside.at(i).toObject(), "id") != id) {
      continue;
    }
    if (up) {
      possible = i > 0;
      return possible ? of(beside.at(i - 1).toObject(), "id") : QString();
    }
    possible = i + 1 < beside.size();
    return i + 2 < beside.size() ? of(beside.at(i + 2).toObject(), "id") : QString();
  }
  return {};
}

QString annotationShows(const QJsonObject& annotation) {
  if (!annotation.value(QStringLiteral("visible")).toBool(true)) {
    return QStringLiteral("hidden");
  }
  const QString shows = of(annotation, "shows");
  return shows.isEmpty() ? QStringLiteral("full") : shows;
}

bool notebookMenuTakesSelection(BrowserNode::Type type) {
  return type == BrowserNode::Type::Notebook || type == BrowserNode::Type::Page ||
         type == BrowserNode::Type::NamedPlaces || type == BrowserNode::Type::NamedPlace;
}

std::vector<NotebookEntry> notebookEntries(const BrowserNode& node, const QJsonObject& notebook,
                                           const QJsonArray& annotations) {
  std::vector<NotebookEntry> entries;
  const auto add = [&entries](const char* icon, const QString& text, const QString& action, bool separator = false) {
    entries.push_back({QString::fromLatin1(icon), text, action, QString(), false, false, separator});
  };
  const auto choose = [&entries](const QString& group, const QString& text, const QString& action, bool checked) {
    entries.push_back({QString(), text, action, group, true, checked, false});
  };
  switch (node.type) {
  case BrowserNode::Type::Notebook:
    add("notebook-page", Text::tr("New Page"), QStringLiteral("new_page"));
    add("folder", Text::tr("New Folder"), QStringLiteral("new_folder"));
    add("named-place", Text::tr("New Named Place"), QStringLiteral("new_place"));
    add("search", Text::tr("Search Notebook…"), QStringLiteral("search"), true);
    if (node.occurrence.isEmpty()) {
      add("todos", Text::tr("Open To-dos"), QStringLiteral("todos"));
      add("export", Text::tr("Export Notebook…"), QStringLiteral("export"), true);
      add("import", Text::tr("Import Notebook…"), QStringLiteral("import"));
    }
    break;
  case BrowserNode::Type::OpenTodos:
    add("todos", Text::tr("Open"), QStringLiteral("todos"));
    break;
  case BrowserNode::Type::InstructionsPage:
    add("notebook-page", Text::tr("Open"), QStringLiteral("instructions"));
    break;
  case BrowserNode::Type::PageFolder:
    add("notebook-page", Text::tr("New Page"), QStringLiteral("new_page"));
    add("folder", Text::tr("New Folder"), QStringLiteral("new_folder"));
    break;
  case BrowserNode::Type::Page: {
    const QJsonObject page = notebookPage(notebook, node.uid);
    add("notebook-page", Text::tr("Open"), QStringLiteral("open"));
    const QJsonObject pin = page.value(QStringLiteral("pin")).toObject();
    if (pin.isEmpty()) {
      add("comment-pin", Text::tr("Pin to…"), QStringLiteral("pin"));
    } else {
      add("fit", Text::tr("Show Pin in View"), QStringLiteral("show_pin"));
      add("comment-pin", Text::tr("Move Pin…"), QStringLiteral("pin"));
      add("delete", Text::tr("Remove Pin"), QStringLiteral("unpin"));
      const QString shows = of(pin, "shows");
      const QString group = Text::tr("Pin Shows");
      choose(group, Text::tr("First Lines"), QStringLiteral("shows:first_lines"), shows == QLatin1String("first_lines"));
      choose(group, Text::tr("Title"), QStringLiteral("shows:title"), shows == QLatin1String("title"));
      choose(group, Text::tr("Only the Pin"), QStringLiteral("shows:pin"), shows == QLatin1String("pin"));
    }
    bool possible = false;
    pageBefore(notebook, node.uid, true, possible);
    bool separator = true;
    if (possible) {
      add("", Text::tr("Move Up"), QStringLiteral("up"), separator);
      separator = false;
    }
    pageBefore(notebook, node.uid, false, possible);
    if (possible) {
      add("", Text::tr("Move Down"), QStringLiteral("down"), separator);
    }
    const QString own = of(page, "folder");
    const QString group = Text::tr("Move to Folder");
    if (const QStringList folders = notebookFoldersOf(notebook, node.component); !folders.isEmpty()) {
      choose(group, Text::tr("No Folder"), QStringLiteral("folder:"), own.isEmpty());
      for (const QString& folder : folders) {
        choose(group, folder, QStringLiteral("folder:") + folder, own == folder);
      }
    }
    break;
  }
  case BrowserNode::Type::NamedPlaces:
    add("named-place", Text::tr("New Named Place"), QStringLiteral("new_place"));
    break;
  case BrowserNode::Type::NamedPlace:
    add("fit", Text::tr("Show in View"), QStringLiteral("show_place"));
    add("named-place", Text::tr("Choose Another Place…"), QStringLiteral("move_place"));
    break;
  case BrowserNode::Type::Annotation: {
    QJsonObject annotation;
    for (const QJsonValue& value : annotations) {
      if (of(value.toObject(), "name") == node.uid) {
        annotation = value.toObject();
      }
    }
    add("edit", Text::tr("Edit…"), QStringLiteral("annotation_edit"));
    add("annotations", Text::tr("Annotations…"), QStringLiteral("annotation_list"));
    const QString shows = annotationShows(annotation);
    const QString group = Text::tr("Show");
    choose(group, Text::tr("In Full"), QStringLiteral("annotation:full"), shows == QLatin1String("full"));
    choose(group, Text::tr("By Name"), QStringLiteral("annotation:name"), shows == QLatin1String("name"));
    choose(group, Text::tr("By Number"), QStringLiteral("annotation:number"), shows == QLatin1String("number"));
    choose(group, Text::tr("Hidden"), QStringLiteral("annotation:hidden"), shows == QLatin1String("hidden"));
    break;
  }
  default:
    break;
  }
  return entries;
}

} // namespace mitcad
