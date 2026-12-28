// SPDX-License-Identifier: MIT
// Editing the Bill of Materials across a project (mitcad#3538,
// app/COMMANDS.md "Editing the Bill of Materials"): what the window gives
// the Bill of Materials (build/ProjectBom.hpp). A design of the project is
// read as it is now: the document of the window that has it open (this one
// or another tab), else its saved file read without a window and computed
// as Export Drawing Pack reads it (files/DrawingPack.hpp), kept until the
// list closes. A change goes to the design that owns the value: in its
// window as one undo step there (saved with it), else into its saved file
// under its edit lock, brought up to date first and saved as a version as
// Edit in Place saves a source (writeInPlaceDesign), so that a refused save
// leaves the file as it was. The project's part numbering is its marker's
// (the project's `part_numbers` and `reserve_part_numbers` commands).
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"

#include <algorithm>
#include <map>
#include <memory>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QJsonDocument>
#include <QSet>
#include <QtLogging>

#include "../build/ProjectBom.hpp"
#include "../cloud/CloudController.hpp"
#include "../framework/Json.hpp"
#include "../framework/SavedState.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelWorker.hpp"
#include "../mcp/LogNames.hpp"
#include "../projects/ProjectsTree.hpp"
#include "Autosave.hpp"
#include "DrawingPack.hpp"
#include "LockController.hpp"
#include "Projects.hpp"
#include "RemoteController.hpp"

namespace mitcad {
namespace {

// A command of the project in `root`; throws with the core's message when
// it is refused.
QJsonObject projectAnswer(const QString& root, const QJsonObject& command) {
  const rust::Box<Project> project = open_project(rustStr(root.toUtf8()));
  return parseObject(project->command(rustStr(compactJson(command))));
}

// The designs read without a window while the list is open, and the edit
// locks other people hold (read once).
struct ReadDesigns {
  std::map<QString, rust::Box<Document>> documents;
  QSet<QString> lockedElsewhere;
  // MitCad Cloud: why a design cannot be set, by its file (mitcad#6900).
  QHash<QString, QString> cloudReadOnly;
  bool locksRead = false;
};

// Why a design open in `window` cannot be changed from the list; empty
// when it can.
QString readOnlyIn(const QString& reason, bool readOnly) {
  if (!readOnly) {
    return QString();
  }
  return reason.isEmpty() ? QObject::tr("This design is open read-only.") : reason;
}

} // namespace

MainWindow* MainWindow::windowOfDesign(const QString& file) {
  if (hasDesign() && !m_filePath.isEmpty() && sameFolderPath(m_filePath, file)) {
    return this;
  }
  MainWindow* other = m_windowManager != nullptr ? m_windowManager->findByPath(file) : nullptr;
  return other != nullptr && other->hasDesign() ? other : nullptr;
}

std::shared_ptr<build::ProjectBomHost> MainWindow::projectBom() {
  auto host = std::make_shared<build::ProjectBomHost>();
  if (!m_project.isProject()) {
    return host;
  }
  const QString root = m_project.root;
  host->root = root;
  host->name = m_project.name();
  if (!m_filePath.isEmpty()) {
    const QString own = QDir::cleanPath(QDir(root).relativeFilePath(m_filePath));
    if (!own.startsWith(QLatin1String("../")) && !QDir::isAbsolutePath(own)) {
      host->currentPath = own;
    }
  }
  const auto read = std::make_shared<ReadDesigns>();
  const QPointer<MainWindow> self(this);
  const QString session = m_autosave != nullptr ? m_autosave->session() : QString();

  host->designs = [root] {
    QStringList paths;
    for (const QJsonValue& value : inspectFolder(root).value(QStringLiteral("designs")).toArray()) {
      paths << value.toObject().value(QStringLiteral("path")).toString();
    }
    std::sort(paths.begin(), paths.end(),
              [](const QString& a, const QString& b) { return a.compare(b, Qt::CaseInsensitive) < 0; });
    return paths;
  };

  host->read = [self, root, read, session](const QString& path, const QJsonObject& query) {
    build::ProjectBomDesign design;
    design.path = path;
    design.name = QFileInfo(path).completeBaseName();
    if (!self) {
      design.error = QObject::tr("The window is closed.");
      return design;
    }
    const QString file = QDir::cleanPath(QDir(root).filePath(path));
    // Open in a window: as it is there, unsaved changes too.
    if (MainWindow* window = self->windowOfDesign(file)) {
      design.current = window == self.data();
      design.readOnly = readOnlyIn(window->readOnlyReason(), window->windowReadOnly());
      try {
        design.answer = window->model().queryObject(query);
      } catch (const std::exception& e) {
        design.error = modelMessage(errorText(e));
      }
      return design;
    }
    // The edit locks other people hold, read once.
    if (!read->locksRead) {
      read->locksRead = true;
      for (const ProjectRow& row : projectRows(readProjects({root}, QString(), QStringList(), session))) {
        if (!sameRoot(row.root, root)) {
          continue;
        }
        for (const ProjectDesignRow& listed : row.designs) {
          if (listed.locked && !listed.lockMine) {
            read->lockedElsewhere.insert(listed.path);
          }
        }
      }
      // A MitCad Cloud project's, and the user's right to change each one.
      QStringList files;
      for (const QJsonValue& value : inspectFolder(root).value(QStringLiteral("designs")).toArray()) {
        const QString listed =
            QDir::cleanPath(QDir(root).filePath(value.toObject().value(QStringLiteral("path")).toString()));
        if (self->windowOfDesign(listed) == nullptr) {
          files << listed;
        }
      }
      read->cloudReadOnly = self->m_cloud->readOnlyDesigns(root, files);
    }
    if (read->lockedElsewhere.contains(path)) {
      design.readOnly = QObject::tr("Someone else is editing this design: its rows can be set when they finish.");
    } else if (!QFileInfo(file).isWritable()) {
      design.readOnly = QObject::tr("The design's file is read-only.");
    } else {
      design.readOnly = read->cloudReadOnly.value(file);
    }
    try {
      std::optional<rust::Box<Document>> made;
      QJsonObject answer;
      const auto found = read->documents.find(path);
      const bool done =
          self->runJob(QStringLiteral("bill of materials"), QObject::tr("Reading %1").arg(QFileInfo(path).fileName()),
                       [&](ModelJob& job) {
                         if (found != read->documents.end()) {
                           answer = parseObject(found->second->query(rustStr(compactJson(query))));
                           return;
                         }
                         rust::Box<Document> document = pack::readDesign(root, path, QString(), &job.control());
                         answer = parseObject(document->query(rustStr(compactJson(query))));
                         made.emplace(std::move(document));
                       });
      if (!done) {
        design.error = QObject::tr("Canceled.");
        return design;
      }
      if (made) {
        read->documents.erase(path);
        read->documents.emplace(path, std::move(*made));
      }
      design.answer = answer;
    } catch (const std::exception& e) {
      design.error = modelMessage(errorText(e));
    }
    return design;
  };

  host->run = [self, root, read](const QString& path, const QJsonArray& commands, const QString& label,
                                 QString& error) {
    const QString file = QDir::cleanPath(QDir(root).filePath(path));
    const QString name = QFileInfo(path).fileName();
    if (!self) {
      error = QObject::tr("The window is closed.");
      return false;
    }
    // Open in a window: one undo step there, saved with it.
    if (MainWindow* window = self->windowOfDesign(file)) {
      if (window->windowReadOnly()) {
        error = QStringLiteral("%1: %2").arg(name, readOnlyIn(window->readOnlyReason(), true));
        return false;
      }
      if (!window->canChangeModel() || window->modelBusy()) {
        error = QStringLiteral("%1: %2").arg(name, window->changeBlockedReason());
        return false;
      }
      if (!window->runNamedModelCommands(commands, label)) {
        error = QStringLiteral("%1: %2").arg(name, modelMessage(window->lastError()));
        return false;
      }
      qInfo().noquote() << QStringLiteral("Build BOM: %1 changed in its window: %2").arg(path, label);
      return true;
    }
    // Its saved file, under its edit lock, saved as a version.
    if (!QFileInfo(file).isWritable()) {
      error = QObject::tr("%1: the design's file is read-only.").arg(name);
      return false;
    }
    if (self->m_locks != nullptr) {
      const LockController::WriteLock lock = self->m_locks->holdLock(file);
      if (!lock.allowed) {
        error = lock.refusal.isEmpty() ? QObject::tr("%1 was not changed.").arg(name) : lock.refusal;
        return false;
      }
      if (lock.taken && self->m_remote != nullptr) {
        const RemoteController::UpToDate update = self->m_remote->bringUpToDate(file, lock.newer, false);
        if (!update.allowed) {
          self->m_locks->releaseHeld(file);
          error = update.refusal.isEmpty() ? QObject::tr("%1 was not changed.").arg(name) : update.refusal;
          return false;
        }
      }
    }
    const auto release = [self, file] {
      if (self && self->m_locks != nullptr) {
        self->m_locks->releaseHeld(file);
      }
      if (self) {
        self->m_cloud->releaseHeld(file, CloudController::LockUse::BillOfMaterials);
      }
    };
    // In a MitCad Cloud project the service's edit lock, held until the
    // change is saved (mitcad#6900).
    const CloudController::WriteLock lock =
        self->m_cloud->holdLock(file, CloudController::LockUse::BillOfMaterials);
    if (!lock.allowed) {
      release();
      error = lock.refusal.isEmpty() ? QObject::tr("%1 was not changed.").arg(name) : lock.refusal;
      return false;
    }
    const std::optional<SourceSaveBase> base = self->sourceSaveBase(file);
    if (!base) {
      release();
      error = QObject::tr("%1 could not be checked before it is changed.").arg(name);
      return false;
    }
    // Read again as the file is now (a sync may have brought a newer one),
    // the commands run on it, then saved.
    std::optional<rust::Box<Document>> document;
    QString failure;
    try {
      const bool done =
          self->runJob(QStringLiteral("bill of materials"), QObject::tr("Changing %1").arg(name), [&](ModelJob& job) {
            rust::Box<Document> made = pack::readDesign(root, path, QString(), &job.control());
            markSavedState(*made, name); // never throws (mitcad#4281)
            for (const QJsonValue& command : commands) {
              made->command(rustStr(compactJson(command.toObject())));
            }
            document.emplace(std::move(made));
          });
      if (!done) {
        failure = QObject::tr("Canceled.");
      }
    } catch (const std::exception& e) {
      failure = modelMessage(errorText(e));
    }
    if (!document || !failure.isEmpty()) {
      release();
      error = QStringLiteral("%1: %2").arg(name, failure);
      return false;
    }
    if (!self->writeInPlaceDesign(**document, file, *base, nullptr, false)) {
      release();
      error = QObject::tr("%1 was not saved: it stays as it was.").arg(name);
      return false;
    }
    release();
    read->documents.erase(path);
    read->documents.emplace(path, std::move(*document));
    qInfo().noquote() << QStringLiteral("Build BOM: %1 changed and saved: %2").arg(path, label);
    return true;
  };

  host->partNumbers = [root] {
    try {
      return projectAnswer(root, {{QStringLiteral("cmd"), QStringLiteral("part_numbers")}});
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Part numbers not read: %1").arg(logname::text(errorText(e)));
      return QJsonObject();
    }
  };

  host->reserve = [self, root](int count, const QStringList& used, QString& error) {
    QStringList numbers;
    if (!self) {
      error = QObject::tr("The window is closed.");
      return numbers;
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("reserve_part_numbers")},
                        {QStringLiteral("count"), count},
                        {QStringLiteral("used"), QJsonArray::fromStringList(used)}};
    // The reservation is a version of the project, by its author.
    if (const std::optional<rust::Box<Project>> project = self->versionedProject(root)) {
      if (self->m_remote != nullptr) {
        self->m_remote->waitForBranch();
      }
      const std::optional<QString> author = self->versionAuthor(**project);
      if (!author) {
        error = QObject::tr("Canceled.");
        return numbers;
      }
      command.insert(QStringLiteral("author"), *author);
    }
    try {
      const QJsonObject answer = projectAnswer(root, command);
      for (const QJsonValue& number : answer.value(QStringLiteral("numbers")).toArray()) {
        numbers << number.toString();
      }
      qInfo().noquote() << QStringLiteral("Part numbers reserved: %1").arg(numbers.join(QStringLiteral(", ")));
      // Sent to the project's remote as a recorded version is.
      if (!answer.value(QStringLiteral("commit")).toString().isEmpty() && self->m_remote != nullptr) {
        self->m_remote->versionRecorded(QDir(root).filePath(QStringLiteral(".mitcad/project.json")));
      }
    } catch (const std::exception& e) {
      error = modelMessage(errorText(e));
      numbers.clear();
    }
    return numbers;
  };
  return host;
}

void MainWindow::assignNewPartNumbers() {
  if (!m_project.isProject() || m_filePath.isEmpty() || windowReadOnly() || !hasDesign()) {
    return;
  }
  const std::shared_ptr<build::ProjectBomHost> host = projectBom();
  if (!host || host->currentPath.isEmpty()) {
    return;
  }
  const QJsonObject numbering = host->partNumbers();
  if (!numbering.value(QStringLiteral("numbering")).isObject()) {
    return;
  }
  // The parts the saved file already has: their numbers are given by
  // Assign Missing Part Numbers only, when asked.
  QSet<QString> saved;
  {
    QFile file(m_filePath);
    if (file.open(QIODevice::ReadOnly)) {
      const QJsonObject top = QJsonDocument::fromJson(file.readAll()).object();
      for (const char* list : {"components", "bodies"}) {
        for (const QJsonValue& value : top.value(QLatin1String(list)).toArray()) {
          saved.insert(value.toObject().value(QStringLiteral("uid")).toString());
        }
      }
    }
  }
  QVector<QJsonObject> rows;
  try {
    const QJsonObject query{{QStringLiteral("query"), QStringLiteral("parts_list")},
                            {QStringLiteral("equal_parts"), true}};
    for (const QJsonValue& value : model().queryObject(query).value(QStringLiteral("rows")).toArray()) {
      rows.append(value.toObject());
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Part numbers not assigned: %1").arg(logname::text(errorText(e)));
    return;
  }
  QVector<build::MissingNumber> missing;
  // Of equal library parts one new is enough: the row gets its number, a new
  // part the number its equals have (mitcad#7323).
  for (const build::MissingNumber& item : build::missingNumbers(rows, host->currentPath)) {
    if (std::any_of(item.owners.cbegin(), item.owners.cend(),
                    [&saved](const build::UnnumberedOwner& one) { return !saved.contains(one.owner); })) {
      missing.append(item);
    }
  }
  if (missing.isEmpty()) {
    return;
  }
  QStringList used;
  for (const build::NumberUse& use :
       build::numberUses(numbering.value(QStringLiteral("numbers")).toArray(), rows, host->currentPath)) {
    if (!use.number.isEmpty()) {
      used << use.number;
    }
  }
  QStringList numbers;
  if (const int count = build::newNumberCount(missing); count > 0) {
    QString error;
    numbers = host->reserve(count, used, error);
    if (numbers.size() != count) {
      showHint(tr("No part numbers were assigned: %1").arg(error));
      return;
    }
  }
  for (const auto& entry : build::assignCommands(missing, numbers)) {
    if (runNamedModelCommands(entry.second, tr("Assign Part Numbers"))) {
      QStringList given;
      for (const QJsonValue& command : entry.second) {
        const QString number = command.toObject().value(QStringLiteral("value")).toString();
        if (!given.contains(number)) {
          given << number;
        }
      }
      qInfo().noquote() << QStringLiteral("Part numbers assigned on save: %1").arg(given.join(QStringLiteral(", ")));
    }
  }
}

} // namespace mitcad
