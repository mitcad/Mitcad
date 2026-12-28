// SPDX-License-Identifier: MIT
#include "ProjectsTree.hpp"

#include <algorithm>
#include <atomic>
#include <cstddef>
#include <exception>
#include <memory>
#include <mutex>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QJsonArray>
#include <QJsonValue>
#include <QMutex>
#include <QMutexLocker>
#include <QThread>

#include "../cloud/CloudClient.hpp"
#include "../files/CloudAddress.hpp"
#include "../files/Projects.hpp"
#include "../framework/Json.hpp"
#include "../mcp/LogNames.hpp"
#include "ProjectsReadCache.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {
namespace {

// At most this many projects of the projects folder are listed.
constexpr int kMaxFolderProjects = 500;

QString clean(const QString& path) { return QDir::cleanPath(QDir::fromNativeSeparators(path)); }

bool isProjectFolder(const QString& dir) {
  return QFileInfo(QDir(dir).filePath(QStringLiteral(".mitcad/project.json"))).isFile();
}

// At most this many projects are read at once (mitcad#6128): their reads
// wait for the disk most of the time, and more would slow one another down
// on a hard disk.
constexpr int kMaxReadThreads = 4;

// A closed design's preset as its file says (mitcad#3547): the core's
// `design_preset_of_file` ("hybrid", "assembly", "part", "" custom). A file
// is read again only once it changed (the panel reads its projects after
// every save, sync and return of the focus), also after a restart
// (ProjectsReadCache.hpp).
FilePreset presetOfFile(const QString& path) {
  const QFileInfo info(path);
  if (!info.isFile()) {
    return {};
  }
  const qint64 size = info.size();
  const QDateTime modified = info.lastModified();
  FilePreset preset;
  if (presetReadBefore(path, size, modified, &preset)) {
    return preset;
  }
  try {
    const rust::String id = design_preset_of_file(rustStr(path.toUtf8()));
    preset.id = QString::fromUtf8(id.data(), static_cast<qsizetype>(id.size()));
    preset.read = true;
  } catch (const std::exception&) {
    // Unreadable (no design file, damaged, no access): the plain design
    // icon, "Design".
  }
  rememberPreset(path, size, modified, preset);
  return preset;
}

// A project tree's designs with their presets (`preset`, `preset_read`).
QJsonObject withPresets(const QString& root, QJsonObject tree) {
  QJsonArray designs = tree.value(QStringLiteral("designs")).toArray();
  for (qsizetype i = 0; i < designs.size(); ++i) {
    QJsonObject design = designs.at(i).toObject();
    const FilePreset preset = presetOfFile(QDir(root).filePath(design.value(QStringLiteral("path")).toString()));
    design.insert(QStringLiteral("preset"), preset.id);
    design.insert(QStringLiteral("preset_read"), preset.read);
    designs.replace(i, design);
  }
  tree.insert(QStringLiteral("designs"), designs);
  return tree;
}

// A project read slowly on purpose (MITCAD_TEST_SLOW_PROJECT=<folder
// name>=<ms>, mitcad#5750): the UI test's large or slow other project. With
// a file's path in place of the milliseconds (mitcad#6064) the read waits
// while that file exists, so that the test says when it ends; at most
// kLongestTestHoldMs. On the reading thread.
constexpr qint64 kLongestTestHoldMs = 120000;
void waitForTest(const QString& root) {
  static const QString spec = qEnvironmentVariable("MITCAD_TEST_SLOW_PROJECT");
  const qsizetype separator = spec.lastIndexOf(QLatin1Char('='));
  if (separator <= 0 || QFileInfo(root).fileName() != spec.left(separator)) {
    return;
  }
  const QString wait = spec.mid(separator + 1);
  bool isNumber = false;
  const int ms = wait.toInt(&isNumber);
  if (isNumber) {
    if (ms > 0) {
      QThread::msleep(static_cast<unsigned long>(ms));
    }
    return;
  }
  QElapsedTimer clock;
  clock.start();
  while (QFileInfo::exists(wait) && clock.elapsed() < kLongestTestHoldMs) {
    QThread::msleep(20);
  }
}

// One read of a project at a time (mitcad#6128): the Start page reads the
// project it shows alone beside the whole read, and both read every one of
// its files. The second one waits, and then finds that nothing changed.
std::shared_ptr<QMutex> readLockOf(const QString& root) {
  static QMutex mutex;
  static QHash<QString, std::shared_ptr<QMutex>> locks;
  const QMutexLocker lock(&mutex);
  std::shared_ptr<QMutex>& own = locks[clean(root)];
  if (!own) {
    own = std::make_shared<QMutex>();
  }
  return own;
}

QJsonObject readOne(const QString& root, bool known, const QByteArray& treeJson) {
  QJsonObject entry{{QStringLiteral("root"), root}, {QStringLiteral("known"), known}};
  if (!QFileInfo(root).isDir()) {
    entry.insert(QStringLiteral("missing"), true);
    return entry;
  }
  waitForTest(root);
  const std::shared_ptr<QMutex> own = readLockOf(root);
  const QMutexLocker one(own.get());
  // How long its parts took (mitcad#5090, `read_ms`): the core's
  // project_tree (its folders, designs and their versions) and the designs'
  // presets read from their files.
  QElapsedTimer clock;
  clock.start();
  try {
    // A project of this thread's own.
    const rust::Box<Project> project = open_project(rustStr(root.toUtf8()));
    const QJsonObject tree = parseObject(project->command(rustStr(treeJson)));
    const qint64 treeMs = clock.restart();
    entry.insert(QStringLiteral("tree"), withPresets(root, tree));
    entry.insert(QStringLiteral("read_ms"),
                 QJsonObject{{QStringLiteral("tree"), treeMs}, {QStringLiteral("presets"), clock.elapsed()}});
  } catch (const std::exception& e) {
    // No versions (inside another repository, or an older project), or no
    // project any more: what the folder is.
    const QJsonObject inspection = inspectFolder(root);
    // A MitCad Cloud working copy (mitcad#1957): no git, its tree from
    // the core's cloud commands.
    if (inspection.value(QStringLiteral("mitcad_cloud")).isObject()) {
      const QJsonObject tree = cloudCommandNow(
          {{QStringLiteral("cmd"), QStringLiteral("project_tree")}, {QStringLiteral("root"), root}});
      if (cloudErrorClass(tree).isEmpty()) {
        const qint64 treeMs = clock.restart();
        entry.insert(QStringLiteral("tree"), withPresets(root, tree));
        entry.insert(QStringLiteral("read_ms"),
                     QJsonObject{{QStringLiteral("tree"), treeMs}, {QStringLiteral("presets"), clock.elapsed()}});
        return entry;
      }
    }
    entry.insert(QStringLiteral("problem"), errorText(e));
    entry.insert(QStringLiteral("inspection"), inspection);
  }
  return entry;
}

// A project to read.
struct ListedProject {
  QString root;
  bool known = false;
};

// Reads the projects, several at once (kMaxReadThreads), into their order.
// On the reading thread, which takes its part of them.
QJsonArray readEach(const QVector<ListedProject>& listed, const QByteArray& treeJson) {
  const qsizetype count = listed.size();
  std::vector<QJsonObject> entries(static_cast<std::size_t>(count));
  std::atomic<qsizetype> next{0};
  std::mutex failing;
  std::exception_ptr failure;
  const auto work = [&] {
    for (qsizetype i = next++; i < count; i = next++) {
      try {
        const ListedProject& project = listed.at(i);
        entries[static_cast<std::size_t>(i)] = readOne(project.root, project.known, treeJson);
      } catch (...) {
        const std::lock_guard<std::mutex> lock(failing);
        failure = std::current_exception();
      }
    }
  };
  const qsizetype threads = std::min<qsizetype>(count, std::clamp(QThread::idealThreadCount(), 1, kMaxReadThreads));
  std::vector<std::unique_ptr<QThread>> helpers;
  for (qsizetype i = 1; i < threads; ++i) {
    helpers.emplace_back(QThread::create(work));
    helpers.back()->start();
  }
  work();
  for (const std::unique_ptr<QThread>& helper : helpers) {
    helper->wait();
  }
  if (failure) {
    std::rethrow_exception(failure);
  }
  QJsonArray projects;
  for (const QJsonObject& entry : entries) {
    projects.append(entry);
  }
  return projects;
}

// Whether the repository at `root` may follow a remote: false only when
// its own configuration file (.git/config) is there and names no remote;
// a worktree's or another layout's (.git a file) is not read here.
bool mayHaveRemote(const QString& root) {
  QFile config(QDir(root).filePath(QStringLiteral(".git/config")));
  if (!config.open(QIODevice::ReadOnly)) {
    return true;
  }
  return config.readAll().contains("[remote ");
}

// Whether the project at `root` (its own folder) follows a remote.
bool isRemoteProject(const QString& root) {
  if (!mayHaveRemote(root)) {
    return false;
  }
  const ProjectState state = projectOfInspection(inspectFolder(root));
  return state.kind == ProjectState::Kind::Cloud && sameRoot(state.root, root);
}

} // namespace

bool sameRoot(const QString& a, const QString& b) {
#ifdef _WIN32
  return clean(a).compare(clean(b), Qt::CaseInsensitive) == 0;
#else
  return clean(a) == clean(b);
#endif
}

QString defaultProjectName(const QString& root, const QString& remoteUrl) {
  const QString cloud = remoteUrl.isEmpty() ? QString() : repositoryAddressOf(remoteUrl);
  return cloud.isEmpty() ? QFileInfo(clean(root)).fileName() : cloud;
}

bool anyProjectConfigured(const QStringList& known, const QString& projectsFolder, const QStringList& hidden) {
  for (const QString& root : known) {
    if (!root.isEmpty() && isProjectFolder(clean(root))) {
      return true;
    }
  }
  if (projectsFolder.isEmpty()) {
    return false;
  }
  const QDir folder(projectsFolder);
  for (const QString& name : folder.entryList(QDir::Dirs | QDir::NoDotAndDotDot)) {
    const QString root = clean(folder.filePath(name));
    if (!isProjectFolder(root)) {
      continue;
    }
    bool isHidden = false;
    for (const QString& other : hidden) {
      isHidden = isHidden || sameRoot(other, root);
    }
    if (!isHidden) {
      return true;
    }
  }
  return false;
}

bool anyRemoteProject(const QStringList& known, const QString& projectsFolder, const QStringList& hidden) {
  QStringList seen;
  const auto isSeen = [&seen](const QString& root) {
    for (const QString& other : std::as_const(seen)) {
      if (sameRoot(other, root)) {
        return true;
      }
    }
    return false;
  };
  for (const QString& given : known) {
    const QString root = clean(given);
    if (root.isEmpty() || isSeen(root) || !isProjectFolder(root)) {
      continue;
    }
    seen << root;
    if (isRemoteProject(root)) {
      return true;
    }
  }
  if (projectsFolder.isEmpty()) {
    return false;
  }
  const QDir folder(projectsFolder);
  int count = 0;
  for (const QString& name : folder.entryList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name | QDir::IgnoreCase)) {
    const QString root = clean(folder.filePath(name));
    if (!isProjectFolder(root) || isSeen(root)) {
      continue;
    }
    bool isHidden = false;
    for (const QString& other : hidden) {
      isHidden = isHidden || sameRoot(other, root);
    }
    if (isHidden) {
      continue;
    }
    if (++count > kMaxFolderProjects) {
      break;
    }
    seen << root;
    if (isRemoteProject(root)) {
      return true;
    }
  }
  return false;
}

QJsonObject readProjects(const QStringList& known, const QString& projectsFolder, const QStringList& hidden,
                         const QString& session) {
  // Where the core keeps what it found of each project (mitcad#6128).
  static std::once_flag kept;
  std::call_once(kept, [] {
    keep_project_reads_in(rustStr(projectReadsFolder().toUtf8()), rustStr(QCoreApplication::applicationVersion().toUtf8()));
  });
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("project_tree")}};
  if (!session.isEmpty()) {
    command.insert(QStringLiteral("session"), session);
  }
  const QByteArray treeJson = compactJson(command);
  QVector<ListedProject> toRead;
  QStringList listed;
  const auto isListed = [&listed](const QString& root) {
    for (const QString& other : std::as_const(listed)) {
      if (sameRoot(other, root)) {
        return true;
      }
    }
    return false;
  };
  for (const QString& given : known) {
    const QString root = clean(given);
    if (root.isEmpty() || isListed(root)) {
      continue;
    }
    listed << root;
    toRead.append(ListedProject{root, true});
  }
  if (!projectsFolder.isEmpty()) {
    const QDir folder(projectsFolder);
    const QStringList names = folder.entryList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name | QDir::IgnoreCase);
    int count = 0;
    for (const QString& name : names) {
      const QString root = clean(folder.filePath(name));
      if (!isProjectFolder(root) || isListed(root)) {
        continue;
      }
      bool isHidden = false;
      for (const QString& other : hidden) {
        isHidden = isHidden || sameRoot(other, root);
      }
      if (isHidden) {
        continue;
      }
      if (++count > kMaxFolderProjects) {
        break;
      }
      listed << root;
      toRead.append(ListedProject{root, false});
    }
  }
  const QJsonObject answer{{QStringLiteral("projects"), readEach(toRead, treeJson)}};
  // For the project picker's next opening (mitcad#5090) and the Start page
  // at the next start (mitcad#6128).
  rememberProjectsRead(answer);
  if (!projectsFolder.isEmpty()) {
    keepOnlyProjectsRead(answer);
  }
  saveProjectsRead();
  return answer;
}

QString readTimesText(const QJsonObject& answer) {
  QStringList parts;
  for (const QJsonValue& value : answer.value(QStringLiteral("projects")).toArray()) {
    const QJsonObject entry = value.toObject();
    // For log lines only: marked for a report's masker.
    const QString name =
        logname::project(entry.value(QStringLiteral("root")).toString().section(QLatin1Char('/'), -1));
    const QJsonObject times = entry.value(QStringLiteral("read_ms")).toObject();
    if (times.isEmpty()) {
      parts << QStringLiteral("%1 not read as a project").arg(name);
      continue;
    }
    const QJsonObject read = entry.value(QStringLiteral("tree")).toObject().value(QStringLiteral("read")).toObject();
    const qint64 files = read.value(QStringLiteral("files")).toInteger();
    const bool history = read.value(QStringLiteral("history")).toBool();
    QString part = QStringLiteral("%1 project_tree %2 ms, presets %3 ms")
                       .arg(name)
                       .arg(times.value(QStringLiteral("tree")).toInteger())
                       .arg(times.value(QStringLiteral("presets")).toInteger());
    if (files == 0 && !history) {
      part += QStringLiteral(", unchanged");
    } else {
      part += QStringLiteral(", %1 files read%2").arg(files).arg(history ? QStringLiteral(", history read") : QString());
    }
    parts << part;
  }
  return parts.isEmpty() ? QStringLiteral("none") : parts.join(QStringLiteral(" | "));
}

QVector<ProjectRow> projectRows(const QJsonObject& answer) {
  QVector<ProjectRow> rows;
  for (const QJsonValue& value : answer.value(QStringLiteral("projects")).toArray()) {
    const QJsonObject entry = value.toObject();
    ProjectRow row;
    row.root = clean(entry.value(QStringLiteral("root")).toString());
    row.folderName = QFileInfo(row.root).fileName();
    row.name = row.folderName;
    row.known = entry.value(QStringLiteral("known")).toBool();
    // The panel, the pages and the pickers log their rows by these names: a
    // report masks them (mitcad#6885).
    logname::remember(logname::Kind::Project, row.folderName);
    if (entry.value(QStringLiteral("missing")).toBool()) {
      row.kind = ProjectRow::Kind::Missing;
      rows << row;
      continue;
    }
    if (!entry.contains(QStringLiteral("tree"))) {
      const QJsonObject inspection = entry.value(QStringLiteral("inspection")).toObject();
      const ProjectState state = projectOfInspection(inspection);
      if (state.kind == ProjectState::Kind::NoHistory && sameRoot(state.root, row.root)) {
        row.kind = ProjectRow::Kind::NoHistory;
        row.problem = state.outer.isEmpty() ? QString() : state.outer;
      } else {
        row.kind = ProjectRow::Kind::Unreadable;
        row.problem = entry.value(QStringLiteral("problem")).toString();
      }
      rows << row;
      continue;
    }
    const QJsonObject tree = entry.value(QStringLiteral("tree")).toObject();
    if (!tree.value(QStringLiteral("error")).isNull() && tree.value(QStringLiteral("error")).isObject()) {
      row.kind = ProjectRow::Kind::Unreadable;
      row.problem = errorMessageOf(tree);
      rows << row;
      continue;
    }
    const QJsonValue remote = tree.value(QStringLiteral("remote"));
    if (tree.value(QStringLiteral("kind")).toString() == QLatin1String("mitcad_cloud")) {
      row.kind = ProjectRow::Kind::MitCadCloud;
      const QJsonObject cloud = tree.value(QStringLiteral("mitcad_cloud")).toObject();
      row.cloudSpace = cloud.value(QStringLiteral("space")).toString();
      row.cloudWaiting = cloud.value(QStringLiteral("waiting_files")).toInt();
      row.cloudNeedsChoice = cloud.value(QStringLiteral("needs_choice")).toInt();
      row.cloudSpaceId = cloud.value(QStringLiteral("space_id")).toString();
      row.cloudProjectId = cloud.value(QStringLiteral("project_id")).toString();
    } else if (remote.isObject()) {
      row.kind = ProjectRow::Kind::Cloud;
      row.remoteUrl = remote.toObject().value(QStringLiteral("url")).toString();
    } else {
      row.kind = ProjectRow::Kind::Local;
      row.noRemoteChosen = !tree.value(QStringLiteral("remotes")).toArray().isEmpty();
    }
    row.displayName = tree.value(QStringLiteral("display_name")).toString().trimmed();
    row.name = row.displayName.isEmpty() ? defaultProjectName(row.root, row.remoteUrl) : row.displayName;
    logname::remember(logname::Kind::Project, row.name);
    row.ahead = tree.value(QStringLiteral("ahead")).isDouble() ? tree.value(QStringLiteral("ahead")).toInt() : -1;
    row.behind = tree.value(QStringLiteral("behind")).isDouble() ? tree.value(QStringLiteral("behind")).toInt() : -1;
    row.truncated = tree.value(QStringLiteral("truncated")).toBool();
    for (const QJsonValue& folder : tree.value(QStringLiteral("folders")).toArray()) {
      row.folders << folder.toString();
    }
    for (const QJsonValue& item : tree.value(QStringLiteral("designs")).toArray()) {
      const QJsonObject design = item.toObject();
      ProjectDesignRow d;
      d.path = design.value(QStringLiteral("path")).toString();
      logname::remember(logname::Kind::File, d.path.section(QLatin1Char('/'), -1));
      d.recorded = design.value(QStringLiteral("recorded")).toBool();
      d.changed = design.value(QStringLiteral("changed")).toBool();
      d.modified = QDateTime::fromString(design.value(QStringLiteral("modified")).toString(), Qt::ISODate);
      // Its preset as its file says (mitcad#3547, withPresets).
      d.preset = design.value(QStringLiteral("preset")).toString();
      d.presetRead = design.value(QStringLiteral("preset_read")).toBool();
      const QJsonObject version = design.value(QStringLiteral("version")).toObject();
      if (!version.isEmpty()) {
        d.version = version.value(QStringLiteral("number")).toInt();
        d.versionId = version.value(QStringLiteral("short_id")).toString();
        d.versionTime = version.value(QStringLiteral("time")).toInteger();
        d.versionAuthor = version.value(QStringLiteral("author")).toObject().value(QStringLiteral("name")).toString();
      }
      const QJsonObject lock = design.value(QStringLiteral("lock")).toObject();
      if (!lock.isEmpty()) {
        d.locked = true;
        d.lockOwner = lock.value(QStringLiteral("owner")).toObject().value(QStringLiteral("name")).toString();
        d.lockMine = lock.value(QStringLiteral("mine")).toBool();
        d.lockSameOwner = lock.value(QStringLiteral("same_owner")).toBool();
      }
      row.designs << d;
    }
    // Other files (mitcad#2204).
    for (const QJsonValue& item : tree.value(QStringLiteral("files")).toArray()) {
      const QJsonObject file = item.toObject();
      ProjectFileRow f;
      f.path = file.value(QStringLiteral("path")).toString();
      logname::remember(logname::Kind::File, f.path.section(QLatin1Char('/'), -1));
      f.size = file.value(QStringLiteral("size")).toInteger();
      f.recorded = file.value(QStringLiteral("recorded")).toBool();
      f.changed = file.value(QStringLiteral("changed")).toBool();
      f.modified = QDateTime::fromString(file.value(QStringLiteral("modified")).toString(), Qt::ISODate);
      row.files << f;
    }
    rows << row;
  }
  return rows;
}

} // namespace mitcad
