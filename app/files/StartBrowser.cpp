// SPDX-License-Identifier: MIT
#include "StartBrowser.hpp"

#include <algorithm>

#include <QDir>
#include <QFileInfo>
#include <QSettings>

#include "../mcp/LogNames.hpp"

namespace mitcad::start {
namespace {

QString cleaned(const QString& path) { return QDir::cleanPath(QDir::fromNativeSeparators(path)); }

bool holdsPath(const QStringList& paths, const QString& path) {
  for (const QString& each : paths) {
    if (samePath(each, path)) {
      return true;
    }
  }
  return false;
}

QString kindWord(Row::Kind kind) {
  switch (kind) {
  case Row::Kind::Pinned:
    return QStringLiteral("pinned");
  case Row::Kind::Project:
    return QStringLiteral("project");
  case Row::Kind::Community:
    return QStringLiteral("community");
  case Row::Kind::Cloud:
    return QStringLiteral("cloud");
  case Row::Kind::Recent:
    break;
  }
  return QStringLiteral("recent");
}

} // namespace

bool Row::operator==(const Row& other) const {
  if (kind != other.kind) {
    return false;
  }
  if (kind == Kind::Cloud) {
    return root == other.root;
  }
  return kind != Kind::Project || (samePath(root, other.root) && folder == other.folder);
}

QString rowKey() { return QStringLiteral("start/browseRow"); }
QString rootKey() { return QStringLiteral("start/browseRoot"); }
QString folderKey() { return QStringLiteral("start/browseFolder"); }

Row loadRow() {
  const QSettings settings;
  const QString kind = settings.value(rowKey()).toString();
  Row row;
  if (kind == QLatin1String("pinned")) {
    row.kind = Row::Kind::Pinned;
  } else if (kind == QLatin1String("community")) {
    row.kind = Row::Kind::Community;
  } else if (kind == QLatin1String("cloud")) {
    row.kind = Row::Kind::Cloud;
    row.root = settings.value(rootKey()).toString();
    if (row.root.isEmpty()) {
      row = Row();
    }
  } else if (kind == QLatin1String("project")) {
    row.kind = Row::Kind::Project;
    row.root = settings.value(rootKey()).toString();
    row.folder = settings.value(folderKey()).toString();
    if (row.root.isEmpty()) {
      row = Row();
    }
  }
  return row;
}

void saveRow(const Row& row) {
  QSettings settings;
  settings.setValue(rowKey(), kindWord(row.kind));
  if (row.kind == Row::Kind::Project) {
    settings.setValue(rootKey(), row.root);
    settings.setValue(folderKey(), row.folder);
  } else if (row.kind == Row::Kind::Cloud) {
    settings.setValue(rootKey(), row.root);
    settings.remove(folderKey());
  } else {
    settings.remove(rootKey());
    settings.remove(folderKey());
  }
}

QString viewKey() { return QStringLiteral("start/browseView"); }

View loadView() {
  const QSettings settings;
  return !settings.contains(viewKey()) || settings.value(viewKey()).toString() == QLatin1String("tree")
             ? View::Tree
             : View::Cards;
}

void saveView(View view) { QSettings().setValue(viewKey(), viewWord(view)); }

QString viewWord(View view) { return view == View::Tree ? QStringLiteral("tree") : QStringLiteral("cards"); }

QStringList openFolders(const QString& folder) {
  QStringList folders;
  QString path;
  for (const QString& part : folder.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
    path = path.isEmpty() ? part : path + QLatin1Char('/') + part;
    folders << path;
  }
  return folders;
}

QString treeLine(const ProjectRow& project, const QString& projectKey, const QString& folder) {
  QStringList keys{placeKey(projectKey, QString())};
  for (const QString& path : allFolders(project)) {
    keys << placeKey(projectKey, path);
  }
  return QStringLiteral("Start page tree: %1 (current %2)")
      .arg(logname::file(keys).join(QStringLiteral(" | ")), logname::file(placeKey(projectKey, folder)));
}

Row shownRow(const Row& row, const QVector<ProjectRow>& projects) {
  if (row.kind != Row::Kind::Project) {
    return row;
  }
  const ProjectRow* project = findProject(projects, row.root);
  if (project == nullptr) {
    return Row();
  }
  Row shown;
  shown.kind = Row::Kind::Project;
  shown.root = project->root;
  shown.folder = placeExists(projects, {project->root, row.folder}) ? row.folder : QString();
  return shown;
}

bool communityShown(bool cloudOn, bool hasCloud) { return cloudOn && hasCloud; }

Row shownRow(const Row& row, bool communityShown) {
  return (row.kind == Row::Kind::Community || row.kind == Row::Kind::Cloud) && !communityShown ? Row() : row;
}

bool samePath(const QString& a, const QString& b) {
#ifdef _WIN32
  return cleaned(a).compare(cleaned(b), Qt::CaseInsensitive) == 0;
#else
  return cleaned(a) == cleaned(b);
#endif
}

Card recentCard(const RecentDesign& design) {
  Card card;
  card.path = design.path;
  card.name = design.name;
  card.type = design.type;
  card.location = design.folder;
  card.key = design.name;
  card.when = design.opened;
  card.pinned = design.pinned;
  card.missing = design.missing;
  card.preview = design.preview;
  return card;
}

QString designPath(const BrowserEntry& entry) { return cleaned(QDir(entry.root).filePath(entry.path)); }

QString locationText(const BrowserEntry& entry) {
  QStringList parts{entry.projectName};
  parts << entry.folder().split(QLatin1Char('/'), Qt::SkipEmptyParts);
  return parts.join(QStringLiteral(" / "));
}

Card projectCard(const BrowserEntry& entry, const QStringList& pinned) {
  Card card;
  card.path = designPath(entry);
  card.name = lastPart(entry.path);
  card.type = recent::typeText(entry.path);
  card.location = locationText(entry);
  card.key = entry.key();
  card.inProject = true;
  card.projectRoot = entry.root;
  card.projectPath = entry.path;
  if (entry.kind == BrowserEntry::Kind::File) {
    card.kind = Card::Kind::File;
    card.when = entry.file.modified;
    return card; // only designs are pinned
  }
  card.when = entry.design.modified.isValid()   ? entry.design.modified
              : entry.design.versionTime > 0 ? QDateTime::fromSecsSinceEpoch(entry.design.versionTime)
                                             : QDateTime();
  card.pinned = holdsPath(pinned, card.path);
  return card;
}

Card folderCard(const ProjectRow& project, const QString& projectKey, const QString& folder) {
  Card card;
  card.kind = Card::Kind::Folder;
  card.path = cleaned(QDir(project.root).filePath(folder));
  card.name = lastPart(folder);
  card.key = placeKey(projectKey, folder);
  card.inProject = true;
  card.projectRoot = project.root;
  card.projectPath = folder;
  return card;
}

QVector<Card> placeCards(const QVector<BrowserEntry>& entries, const QStringList& pinned, bool withFiles) {
  QVector<Card> cards;
  for (const BrowserEntry& entry : entries) {
    if (entry.kind == BrowserEntry::Kind::Design || (withFiles && entry.kind == BrowserEntry::Kind::File)) {
      cards << projectCard(entry, pinned);
    }
  }
  return cards;
}

QVector<BrowserEntry> placeFolders(const QVector<BrowserEntry>& entries) {
  QVector<BrowserEntry> folders;
  for (const BrowserEntry& entry : entries) {
    if (entry.kind == BrowserEntry::Kind::Folder) {
      folders << entry;
    }
  }
  return folders;
}

void findLocally(Card* card) {
  if (card == nullptr || card->missing || card->path.isEmpty()) {
    return;
  }
  if (card->preview.isEmpty() && card->kind == Card::Kind::Design) {
    const QString preview = recent::designPreviewPath(card->path);
    if (!preview.isEmpty() && QFileInfo(preview).isFile()) {
      card->preview = preview;
    }
  }
  if (!card->when.isValid()) {
    const QFileInfo info(card->path);
    if (info.isFile()) {
      card->when = info.lastModified();
    }
  }
}

QVector<Card> searchCards(const QVector<ProjectRow>& projects, const QHash<QString, QString>& keys,
                          const QList<RecentDesign>& recent, const QString& text, const QStringList& pinned) {
  QVector<Card> cards;
  const QString wanted = text.trimmed();
  if (wanted.isEmpty()) {
    return cards;
  }
  for (const BrowserEntry& entry : searchDesigns(projects, keys, wanted, QString())) {
    cards << projectCard(entry, pinned);
  }
  const qsizetype inProjects = cards.size();
  for (const RecentDesign& design : recent) {
    if (!QFileInfo(design.name).completeBaseName().contains(wanted, Qt::CaseInsensitive)) {
      continue;
    }
    bool listed = false;
    for (qsizetype i = 0; i < inProjects && !listed; ++i) {
      listed = samePath(cards.at(i).path, design.path);
    }
    if (!listed) {
      cards << recentCard(design);
    }
  }
  return cards;
}

QString projectsLine(const QVector<ProjectRow>& projects) {
  QStringList listed;
  for (const ProjectRow& row : projects) {
    listed << QStringLiteral("%1 (%2)").arg(row.name, row.kind == ProjectRow::Kind::Cloud ? QStringLiteral("cloud")
                                                                                         : QStringLiteral("local"));
  }
  return QStringLiteral("Start page projects: %1")
      .arg(listed.isEmpty() ? QStringLiteral("none") : listed.join(QStringLiteral(" | ")));
}

QString placeLine(const QString& placeKey, const QVector<BrowserEntry>& entries) {
  int folders = 0;
  int designs = 0;
  int files = 0;
  for (const BrowserEntry& entry : entries) {
    switch (entry.kind) {
    case BrowserEntry::Kind::Folder:
      ++folders;
      break;
    case BrowserEntry::Kind::Design:
      ++designs;
      break;
    case BrowserEntry::Kind::File:
      ++files;
      break;
    }
  }
  return QStringLiteral("Start page place: %1 (%2 folders, %3 designs%4)")
      .arg(logname::file(placeKey))
      .arg(folders)
      .arg(designs)
      .arg(files > 0 ? QStringLiteral(", %1 files").arg(files) : QString());
}

QString searchLine(const QVector<Card>& cards) {
  QStringList keys;
  for (const Card& card : cards) {
    keys << card.key;
  }
  QString line = QStringLiteral("Start page search results: %1").arg(cards.size());
  if (!keys.isEmpty()) {
    line += QStringLiteral(" (%1)").arg(logname::file(keys).join(QStringLiteral(" | ")));
  }
  return line;
}

namespace {
const QString kDesignSuffix = QStringLiteral(".mitcad");
} // namespace

bool designEditable(const Card& card, const QVector<ProjectRow>& projects) {
  if (!card.inProject || card.projectRoot.isEmpty() || card.projectPath.isEmpty()) {
    return false;
  }
  const ProjectRow* project = findProject(projects, card.projectRoot);
  return project != nullptr &&
         (project->kind == ProjectRow::Kind::Local || project->kind == ProjectRow::Kind::Cloud);
}

QString designBaseName(const Card& card) {
  QString name = lastPart(card.projectPath.isEmpty() ? card.path : card.projectPath);
  if (name.endsWith(kDesignSuffix, Qt::CaseInsensitive)) {
    name.chop(kDesignSuffix.size());
  }
  return name;
}

QString renamedDesignPath(const Card& card, const QString& typed) {
  QString name = typed.trimmed();
  if (name.endsWith(kDesignSuffix, Qt::CaseInsensitive)) {
    name.chop(kDesignSuffix.size());
    name = name.trimmed();
  }
  static const QString forbidden = QStringLiteral("/\\<>:\"|?*");
  bool bad = name.isEmpty() || name.startsWith(QLatin1Char('.')) || name.endsWith(QLatin1Char('.'));
  for (const QChar c : name) {
    bad = bad || forbidden.contains(c) || c.category() == QChar::Other_Control;
  }
  if (bad || card.projectPath.isEmpty()) {
    return {};
  }
  const QString folder = card.projectPath.section(QLatin1Char('/'), 0, -2);
  return folder.isEmpty() ? name + kDesignSuffix : folder + QLatin1Char('/') + name + kDesignSuffix;
}

QString movedPath(const Card& card, const QString& root, const QString& folder, const QVector<ProjectRow>& projects) {
  if (!designEditable(card, projects) || !samePath(card.projectRoot, root) ||
      !placeExists(projects, {card.projectRoot, folder})) {
    return {};
  }
  const ProjectRow* project = findProject(projects, card.projectRoot);
  const auto here = [&card](const auto& row) { return row.path == card.projectPath; };
  bool listed = false;
  switch (card.kind) {
  case Card::Kind::Design:
    listed = std::any_of(project->designs.cbegin(), project->designs.cend(), here);
    break;
  case Card::Kind::File:
    listed = std::any_of(project->files.cbegin(), project->files.cend(), here);
    break;
  case Card::Kind::Folder:
    listed = allFolders(*project).contains(card.projectPath);
    break;
  }
  if (!listed || !movesInto(card.projectPath, card.kind == Card::Kind::Folder, folder)) {
    return {};
  }
  return joinPath(folder, lastPart(card.projectPath));
}

bool foldersEditable(const QString& root, const QVector<ProjectRow>& projects) {
  if (root.isEmpty()) {
    return false;
  }
  const ProjectRow* project = findProject(projects, root);
  return project != nullptr &&
         (project->kind == ProjectRow::Kind::Local || project->kind == ProjectRow::Kind::Cloud);
}

QString newFolderPath(const QString& parent, const QString& typed) {
  const QString name = typed.trimmed();
  static const QString forbidden = QStringLiteral("/\\<>:\"|?*");
  bool bad = name.isEmpty() || name.startsWith(QLatin1Char('.')) || name.endsWith(QLatin1Char('.'));
  for (const QChar c : name) {
    bad = bad || forbidden.contains(c) || c.category() == QChar::Other_Control;
  }
  if (bad) {
    return {};
  }
  return parent.isEmpty() ? name : parent + QLatin1Char('/') + name;
}

QString designFolder(const Card& card) {
  if (card.missing || card.path.isEmpty()) {
    return {};
  }
  const QFileInfo info(card.path);
  if (!info.isAbsolute() || !info.isFile()) {
    return {};
  }
  return cleaned(info.absolutePath());
}

} // namespace mitcad::start
