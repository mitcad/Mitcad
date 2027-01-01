// SPDX-License-Identifier: MIT
// Versions (P12d): in a project with version history (a folder with
// .mitcad/project.json at the root of a git repository; core/vcs), Save
// records a version of the saved file, a commit whose message is made of
// the undo steps since the last save, and File > Save with Description one
// with a description written. The author is the project's (its
// repository's or git's configuration), else Preferences' default author,
// asked when none has one. A file changed outside MitCad since it was
// opened is noticed before Save writes over it, and a file renamed outside
// MitCad takes its display state along and gets its rename recorded.
// Projects are made and opened
// in files/MainWindowProjects.cpp (mitcad#89). Autosave never records a
// version (files/Autosave.hpp). File > Version History (P12e,
// files/VersionHistory.hpp) lists a file's versions and compares them;
// Open makes one a new design, Restore the latest version, Save Copy As a
// file of its own; Save keeps a preview of each version.
#include "../MainWindow.hpp"
#include "framework/ModelMessages.hpp"

#include <utility>

#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QImage>
#include <QJsonArray>
#include <QLabel>
#include <QMessageBox>
#include <QPushButton>
#include <QSaveFile>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Json.hpp"
#include "../framework/OpeningDesign.hpp"
#include "../framework/SavedState.hpp"
#include "../framework/ResultCache.hpp"
#include "../WindowManager.hpp"
#include "../browser/BrowserController.hpp"
#include "../cloud/CloudController.hpp"
#include "BackgroundSync.hpp"
#include "LockController.hpp"
#include "ProjectMenu.hpp"
#include "RemoteController.hpp"
#include "RemoteTask.hpp"
#include "StartPage.hpp"
#include "VersionDialogs.hpp"
#include "VersionHistory.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

QString qstr(const rust::String& text) { return QString::fromUtf8(text.data(), static_cast<qsizetype>(text.size())); }

// A version history command (core/model-api/src/reference/documents.md, "Version
// history"); throws rust::Error when it fails.
QJsonObject vcs(const Project& project, const QJsonObject& command) {
  return parseObject(project.command(rustStr(compactJson(command))));
}

QJsonObject withPath(const char* name, const QString& path) {
  return {{QStringLiteral("cmd"), QLatin1String(name)}, {QStringLiteral("path"), path}};
}

QString shortId(const QString& id) { return id.left(7); }

// What `diff_documents` answers without `text`: the text for a person and
// the CAM's changes (mitcad#7223).
VersionComparisonAnswer comparisonAnswer(const rust::String& diff) {
  const QJsonObject answer = parseObject(diff);
  return {answer.value(QStringLiteral("text")).toString(), answer.value(QStringLiteral("cam")).toObject()};
}

// The number of versions of a file (its history's length).
int versionCount(const Project& project, const QString& path) {
  try {
    return static_cast<int>(vcs(project, withPath("history", path)).value(QStringLiteral("versions")).toArray().size());
  } catch (const std::exception&) {
    return 0;
  }
}

QString projectRoot(const Project& project) {
  return vcs(project, {{QStringLiteral("cmd"), QStringLiteral("info")}}).value(QStringLiteral("root")).toString();
}

// The size of a version's preview (its longer side).
constexpr int kThumbnailSize = 256;

// Whether two paths name the same file.
bool sameFile(const QString& a, const QString& b) {
  const auto normal = [](const QString& path) { return QDir::cleanPath(QFileInfo(path).absoluteFilePath()); };
#ifdef _WIN32
  return normal(a).compare(normal(b), Qt::CaseInsensitive) == 0;
#else
  return normal(a) == normal(b);
#endif
}

} // namespace

// ---------------------------------------------------------------------------
// Commands

void MainWindow::registerVersionCommands() {
  const auto def = [](const char* id, const QString& name, const char* icon, const QString& tooltip,
                      std::function<void()> run) {
    CommandDef d;
    d.id = QString::fromLatin1(id);
    d.name = name;
    d.icon = QString::fromLatin1(icon);
    d.tooltip = tooltip;
    d.kind = CommandDef::Kind::Action;
    d.mode = CommandDef::Mode::Any;
    d.run = std::move(run);
    return d;
  };
  // New Project, Open Project, Open from Cloud, Project Settings, Save to
  // Project (mitcad#89).
  registerProjectCommands();
  // Save with Description (mitcad#175, Save Version before: Save records a
  // version in a project too).
  CommandDef version = def("file.save_version", tr("Save with Description…"), "save-version",
                           tr("Saves the design and records a version of it with a description you write"),
                           [this] { saveVersion(); });
  version.shortcut = QKeySequence(Qt::CTRL | Qt::ALT | Qt::Key_S);
  version.keywords = {QStringLiteral("version"),   QStringLiteral("commit"),       QStringLiteral("description"),
                      QStringLiteral("milestone"), QStringLiteral("save version"), QStringLiteral("message"),
                      QStringLiteral("git")};
  // In a project only (mitcad#2634): a design in none has no versions to
  // record; Save to Project and Save As's project place put it in one.
  version.enabled = [this] { return m_project.isProject(); };
  version.disabledReason = [] { return tr("Save with Description records a version, which a project keeps"); };
  m_registry->add(version);
  // P12e.
  CommandDef versions = def("file.version_history", tr("Version History…"), "versions",
                            tr("The versions of this design: compare, open, restore or save a copy"),
                            [this] { showVersionHistory(); });
  versions.shortcut = QKeySequence(Qt::CTRL | Qt::SHIFT | Qt::Key_H);
  versions.keywords = {QStringLiteral("versions"), QStringLiteral("history"), QStringLiteral("compare"),
                       QStringLiteral("restore"), QStringLiteral("older"), QStringLiteral("git"),
                       QStringLiteral("log"),      QStringLiteral("release"), QStringLiteral("production"),
                       QStringLiteral("milestone"), QStringLiteral("checkpoint")};
  m_registry->add(versions);
  // Remote repositories (P12 remote): Sync, Check for Newer Versions, Open
  // in Browser.
  m_remote->registerCommands(*m_registry);
  // Close Project (mitcad#2628, files/MainWindowProjectMenu.cpp).
  registerProjectMenuCommands();
}

// ---------------------------------------------------------------------------
// Projects

std::optional<rust::Box<Project>> MainWindow::versionedProject(const QString& path, QString* why) const {
  if (path.isEmpty()) {
    return std::nullopt;
  }
  try {
    return std::optional<rust::Box<Project>>(open_project(rustStr(path.toUtf8())));
  } catch (const std::exception& e) {
    if (why != nullptr) {
      *why = errorText(e);
    }
    return std::nullopt;
  }
}

// ---------------------------------------------------------------------------
// Saving versions

std::optional<QString> MainWindow::versionAuthor(const Project& project) {
  QString name;
  QString email;
  try {
    // The repository's own author (New Project, Project Settings), else
    // git's configured user; an error when neither has one.
    const QJsonObject identity = vcs(project, {{QStringLiteral("cmd"), QStringLiteral("identity")}});
    name = identity.value(QStringLiteral("name")).toString();
    email = identity.value(QStringLiteral("email")).toString();
  } catch (const std::exception&) {
  }
  if (!name.isEmpty() && !email.isEmpty()) {
    const QString author = QStringLiteral("%1 <%2>").arg(name, email);
    qInfo().noquote() << QStringLiteral("Version author: %1 (git)").arg(author);
    return author;
  }
  VersionSettings settings = VersionSettings::load();
  if (!settings.complete()) {
    // An older project that nobody named an author for: asked once, kept
    // as Preferences' default author.
    const std::optional<VersionSettings> chosen = askVersionAuthor(this, settings);
    if (!chosen) {
      return std::nullopt;
    }
    settings = *chosen;
    settings.save();
  }
  qInfo().noquote() << QStringLiteral("Version author: %1 (settings)").arg(settings.author());
  return settings.author();
}

bool MainWindow::saveVersion() {
  if (m_inPlaceHolder) {
    return m_mcpRequestActive ? save() : saveInPlaceDesign(true);
  }
  QString why;
  if (m_filePath.isEmpty() && m_project.hasHistory()) {
    // A new design of the project: Save puts it there as its first version.
    return save();
  }
  if (m_filePath.isEmpty() || !versionedProject(m_filePath, &why)) {
    qInfo().noquote() << QStringLiteral("Save with Description: no version history for %1")
                             .arg(logname::design(documentName()));
    QMessageBox box(QMessageBox::Question, tr("Save with Description"),
                    tr("%1 has no version history.").arg(documentName()), QMessageBox::Cancel, this);
    box.setInformativeText(tr("Versions are kept for the designs of projects: Save to Project puts it in "
                              "one."));
    QPushButton* save = box.addButton(tr("&Save to Project…"), QMessageBox::AcceptRole);
    box.setDefaultButton(save);
    prepareModal(&box);
    execDialog(&box);
    if (box.clickedButton() == save) {
      saveToProject();
    }
    return false;
  }
  if (refuseMissingFolder(m_filePath)) {
    return false; // before a description is typed for nothing
  }
  const QJsonObject changes = queryObject({{QStringLiteral("query"), QStringLiteral("changes_since_saved")}});
  QStringList steps;
  for (const QJsonValue& step : changes.value(QStringLiteral("steps")).toArray()) {
    steps << step.toString();
  }
  const std::optional<VersionDescription> description = askVersionDescription(
      this, documentName(), automaticVersionMessage(documentName(), steps), milestoneNames(m_filePath));
  if (!description || !writeFile(m_filePath, description->text)) {
    return false;
  }
  if (!description->milestone.isEmpty()) {
    // Where the design is now: a conflict may have saved it elsewhere.
    markSavedMilestone(m_filePath, description->milestone, description->text);
  }
  return true;
}

std::optional<bool> MainWindow::askVersionConflict(const Project& project, const QString& path, const QString& author,
                                                   QString& failure) {
  QJsonObject status;
  try {
    status = vcs(project, withPath("status", path));
  } catch (const std::exception& e) {
    failure = tr("Could not check %1 before saving: %2. Save As can keep your design in another file.")
                  .arg(QFileInfo(path).fileName(), errorText(e));
    return std::nullopt;
  }
  const QString file = status.value(QStringLiteral("file")).toString(); // "" when gone
  const QString head = status.value(QStringLiteral("head")).toString();
  // History may have been enabled since opening this document. Without a
  // baseline, preserve any unrecorded bytes conservatively; already recorded
  // bytes can safely be replaced. A status read failure still cancels above.
  const bool haveBase = m_versionBase && m_versionBase->path == path;
  const bool fileChanged = haveBase ? file != m_versionBase->file : file != head;
  // A version neither as opened nor as recorded then.
  const bool newer = haveBase && head != m_versionBase->head && head != m_versionBase->file;
  if (!fileChanged && !newer) {
    return true;
  }
  // A change in the folder that no version holds yet.
  const bool unrecorded = fileChanged && !file.isEmpty() && file != head;
  const QString name = QFileInfo(path).fileName();
  qInfo().noquote() << QStringLiteral("Save conflict: %1 changed outside MitCad (%2)")
                           .arg(path, newer ? QStringLiteral("a newer version") : QStringLiteral("the file"));
  for (;;) {
    const std::optional<ExternalChange> choice = askExternalChange(this, name, newer, unrecorded);
    if (!choice) {
      qInfo().noquote() << QStringLiteral("Save conflict: cancelled");
      return std::nullopt;
    }
    switch (*choice) {
    case ExternalChange::SaveAs:
      qInfo().noquote() << QStringLiteral("Save conflict: save as");
      return false;
    case ExternalChange::NewVersion:
      qInfo().noquote() << QStringLiteral("Save conflict: new version");
      if (unrecorded) {
        const VersionRecord recorded =
            recordVersion(project, path, {path}, tr("Save %1 as changed outside MitCad").arg(name), author);
        if (!recorded.preserved) {
          failure = tr("Could not preserve the external changes of %1. Save canceled. %2")
                        .arg(name, recorded.failure);
          return std::nullopt;
        }
      }
      return true;
    case ExternalChange::Compare:
      break;
    }
    // The design as it is in the folder (or, when it is gone, in the latest
    // version) against the open one; nothing is computed.
    try {
      const bool inFolder = QFileInfo::exists(path);
      const rust::Box<Document> theirs =
          inFolder ? load_design(rustStr(path.toUtf8())) : load_version(project, "HEAD", rustStr(path.toUtf8()));
      const QJsonObject options{
          {QStringLiteral("text"), true},
          {QStringLiteral("from"), inFolder ? tr("the file in the folder") : tr("the latest version")},
          {QStringLiteral("to"), tr("the open design")}};
      const QString text = qstr(diff_documents(*theirs, idleDocument(), rustStr(compactJson(options))));
      QStringList lines = text.split(QLatin1Char('\n'), Qt::SkipEmptyParts);
      qInfo().noquote() << QStringLiteral("Save conflict: compare: %1")
                               .arg(logname::text(lines.join(QStringLiteral(" | "))));
      showComparison(this, tr("Compare %1").arg(name), text);
    } catch (const std::exception& e) {
      showError(tr("Could not compare %1: %2").arg(name, errorText(e)));
    }
  }
}

QStringList MainWindow::recordRename(const Project& project, const QString& path, const QString& author) {
  const QString from = m_renamedFrom;
  m_renamedFrom.clear();
  if (from.isEmpty() || QFileInfo::exists(from)) {
    return {};
  }
  try {
    // Still the content it had there: the rename is a version of its own,
    // so that the history follows it.
    const QString root = projectRoot(project);
    const QString renamed = vcs(project, withPath("status", path)).value(QStringLiteral("renamed_from")).toString();
    if (!renamed.isEmpty() && QDir::cleanPath(QDir(root).filePath(renamed)) == QDir::cleanPath(from)) {
      const QString to = QDir(root).relativeFilePath(path);
      recordVersion(project, path, {path, from}, tr("Rename %1 to %2").arg(renamed, to), author);
      return {};
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Version warning: %1").arg(logname::text(errorText(e)));
  }
  return {from}; // the old path goes with the version of the change
}

MainWindow::VersionRecord MainWindow::recordVersion(const Project& project, const QString& path, QStringList paths,
                                                    const QString& message, const QString& author) {
  const QString name = QFileInfo(path).fileName();
  QJsonObject result;
  try {
    // Aside (mitcad#1895): the window keeps painting while the commit is
    // made; sending it is the remote's background work after it.
    result = projectCommandAside(projectRoot(project), {{QStringLiteral("cmd"), QStringLiteral("commit")},
                                                        {QStringLiteral("paths"), QJsonArray::fromStringList(paths)},
                                                        {QStringLiteral("message"), message},
                                                        {QStringLiteral("author"), author}});
  } catch (const std::exception& e) {
    // No version was recorded. A caller preserving bytes before overwrite
    // must stop; an ordinary save still keeps the bytes it already wrote.
    qWarning().noquote() << QStringLiteral("Version failed: %1").arg(logname::text(errorText(e)));
    return {tr("Saved %1, but the version could not be recorded: %2").arg(name, errorText(e)), true, false,
            tr("The version of %1 could not be recorded: %2").arg(name, errorText(e))};
  }
  QStringList warnings;
  for (const QJsonValue& warning : result.value(QStringLiteral("warnings")).toArray()) {
    warnings << mitcad::modelMessage(warning.toString());
    qWarning().noquote() << QStringLiteral("Version warning: %1").arg(logname::text(warning.toString()));
  }
  const QString skipped = result.value(QStringLiteral("skipped")).toString();
  if (!skipped.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Version not recorded: %1").arg(logname::text(skipped));
    return {tr("Saved %1, but the version was not recorded: %2").arg(name, skipped), true, false,
            tr("The version of %1 was not recorded: %2").arg(name, skipped)};
  }
  const QString commit = result.value(QStringLiteral("commit")).toString();
  const int number = versionCount(project, path);
  QString status;
  if (commit.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Version unchanged: %1 (v%2)").arg(logname::file(name)).arg(number);
    status = number > 0 ? tr("Saved %1, no changes since version %2").arg(name).arg(number) : tr("Saved %1").arg(name);
  } else {
    qInfo().noquote() << QStringLiteral("Version recorded: %1 %2 v%3: %4")
                             .arg(logname::file(name), shortId(commit))
                             .arg(number)
                             .arg(logname::text(message.section(QLatin1Char('\n'), 0, 0)));
    status = tr("Saved %1 as version %2 (%3)").arg(name).arg(number).arg(shortId(commit));
  }
  if (!warnings.isEmpty()) {
    return {tr("%1, but: %2").arg(status, warnings.join(QStringLiteral("; "))), true, true, QString()};
  }
  return {status + QLatin1Char('.'), false, true, QString()};
}

void MainWindow::rememberVersionBase(const Project& project, const QString& path) {
  try {
    const QJsonObject status = vcs(project, withPath("status", path));
    m_versionBase = VersionBase{path, status.value(QStringLiteral("file")).toString(),
                                status.value(QStringLiteral("head")).toString()};
  } catch (const std::exception&) {
    m_versionBase.reset();
  }
  // The file as opened or saved: the release it is, for its drawings
  // (mitcad#3548).
  applyVersionRelease(project, path);
}

void MainWindow::applyVersionRelease(const Project& project, const QString& path) {
  QString release;
  // A design with unsaved changes is no release's content; names its opening
  // took from linked designs (mitcad#7823) are no such change.
  if (!hasOwnChanges()) {
    try {
      const QJsonObject answer = vcs(project, withPath("release_of", path));
      release = answer.value(QStringLiteral("release")).toObject().value(QStringLiteral("name")).toString();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Version release not read: %1").arg(logname::text(errorText(e)));
    }
  }
  try {
    const QJsonObject answer =
        command({{QStringLiteral("cmd"), QStringLiteral("set_version_release")},
                 {QStringLiteral("release"), release.isEmpty() ? QJsonValue() : QJsonValue(release)}});
    if (!answer.value(QStringLiteral("changed")).toBool()) {
      return;
    }
    const QString kept = answer.value(QStringLiteral("release")).toString();
    qInfo().noquote() << QStringLiteral("Version release of %1: %2")
                             .arg(logname::file(QFileInfo(path).fileName()),
                                  kept.isEmpty() ? QStringLiteral("none") : logname::text(kept));
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Version release not given to the design: %1")
                                .arg(logname::text(errorText(e)));
    return;
  }
  // A drawing shown draws its {release} field again.
  followDrawing();
}

VersionReleaseResult MainWindow::markVersionRelease(const QString& file, const FileVersion& version,
                                                    const QString& name) {
  const QString fileName = QFileInfo(file).fileName();
  QString why;
  const std::optional<rust::Box<Project>> project = versionedProject(file, &why);
  if (!project) {
    return {false, tr("%1 has no version history: %2").arg(fileName, why)};
  }
  // A sync moves the project's branch: the release waits for it.
  waitForBranchOf(file);
  const std::optional<QString> author = versionAuthor(**project);
  if (!author) {
    qInfo().noquote() << QStringLiteral("Mark as Release cancelled: no author");
    return {false, QString()};
  }
  QJsonObject answer;
  try {
    answer = vcs(**project, {{QStringLiteral("cmd"), QStringLiteral("mark_release")},
                             {QStringLiteral("path"), file},
                             {QStringLiteral("rev"), version.id},
                             {QStringLiteral("name"), name},
                             {QStringLiteral("author"), *author}});
  } catch (const std::exception& e) {
    const QString failure = tr("Could not mark %1 of %2 as a release: %3").arg(version.label(), fileName, errorText(e));
    qWarning().noquote() << logname::text(failure);
    return {false, failure};
  }
  for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
    qWarning().noquote() << QStringLiteral("Version warning: %1").arg(logname::text(warning.toString()));
  }
  const QJsonObject release = answer.value(QStringLiteral("release")).toObject();
  const QString releaseName = release.value(QStringLiteral("name")).toString();
  const QString commit = answer.value(QStringLiteral("commit")).toString();
  const bool created = answer.value(QStringLiteral("created")).toBool();
  qInfo().noquote() << QStringLiteral("Release %1: %2 of %3 %4%5")
                           .arg(created ? QStringLiteral("marked") : QStringLiteral("made current"),
                                logname::text(releaseName), logname::file(fileName), version.labelWithId(),
                                commit.isEmpty() ? QString() : QStringLiteral(", recorded as %1").arg(shortId(commit)));
  const QString status = created ? tr("Marked %1 of %2 as release %3, the current release.")
                                       .arg(version.label(), fileName, releaseName)
                                 : tr("Release %1 (%2 of %3) is the current release again.")
                                       .arg(releaseName, version.label(), fileName);
  if (!commit.isEmpty()) {
    // Sent to the project's remote, if it has one, as Save's version.
    sendVersionOf(file);
  }
  // The open design, when it is the file and has that content, is that
  // release now.
  if (sameFile(m_filePath, file)) {
    applyVersionRelease(**project, file);
  }
  showHint(status);
  return {true, status};
}

// ---------------------------------------------------------------------------
// Milestones (mitcad#8118)

VersionMilestoneResult MainWindow::changeMilestone(const QString& file, QJsonObject change, const QString& status,
                                                   const std::function<QString(const QString& why)>& failure) {
  const QString fileName = QFileInfo(file).fileName();
  const QString command = change.value(QStringLiteral("cmd")).toString();
  QString why;
  const std::optional<rust::Box<Project>> project = versionedProject(file, &why);
  if (!project) {
    return {false, failure(why)};
  }
  // A sync moves the project's branch: the milestone waits for it.
  waitForBranchOf(file);
  const std::optional<QString> author = versionAuthor(**project);
  if (!author) {
    qInfo().noquote() << QStringLiteral("Milestone not changed: no author");
    return {false, QString()};
  }
  change.insert(QStringLiteral("path"), file);
  change.insert(QStringLiteral("author"), *author);
  QJsonObject answer;
  try {
    answer = vcs(**project, change);
  } catch (const std::exception& e) {
    const QString failed = failure(errorText(e));
    qWarning().noquote() << logname::text(failed);
    return {false, failed};
  }
  for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
    qWarning().noquote() << QStringLiteral("Version warning: %1").arg(logname::text(warning.toString()));
  }
  const QJsonObject milestone = answer.value(QStringLiteral("milestone")).toObject();
  const QString commit = answer.value(QStringLiteral("commit")).toString();
  const QString done = command == QLatin1String("mark_milestone")     ? QStringLiteral("marked")
                       : command == QLatin1String("rename_milestone") ? QStringLiteral("renamed")
                                                                      : QStringLiteral("removed");
  qInfo().noquote() << QStringLiteral("Milestone %1: %2 of %3 v%4%5")
                           .arg(done, logname::text(milestone.value(QStringLiteral("name")).toString()),
                                logname::file(fileName),
                                QString::number(milestone.value(QStringLiteral("number")).toInt()),
                                commit.isEmpty() ? QString() : QStringLiteral(", recorded as %1").arg(shortId(commit)));
  if (!commit.isEmpty()) {
    // Sent to the project's remote, if it has one, as Save's version.
    sendVersionOf(file);
    showMilestonesOfLinks();
  }
  return {true, status};
}

void MainWindow::waitForBranchOf(const QString& file) {
  const ProjectState place = projectOfFile(file);
  m_remote->waitForBranch(!place.hasHistory() || isCurrentProject(place) ? QString() : place.root);
}

void MainWindow::sendVersionOf(const QString& file) {
  const ProjectState place = projectOfFile(file);
  if (!place.hasHistory() || isCurrentProject(place)) {
    m_remote->versionRecorded(file);
  } else {
    sendPanelProjectVersions(place.root);
  }
}

bool MainWindow::markSavedMilestone(const QString& file, const QString& name, const QString& note) {
  const QString fileName = QFileInfo(file).fileName();
  const auto failure = [&](const QString& why) {
    return tr("Saved %1, but its version could not be marked as the milestone %2: %3").arg(fileName, name, why);
  };
  FileVersion latest;
  QString why;
  if (const std::optional<rust::Box<Project>> project = versionedProject(file, &why)) {
    try {
      const std::vector<FileVersion> versions = fileVersions(vcs(**project, withPath("history", file)));
      const bool recorded = !vcs(**project, withPath("status", file)).value(QStringLiteral("modified")).toBool(true);
      if (recorded && !versions.empty()) {
        latest = versions.front();
      } else {
        why = tr("no version of it was recorded");
      }
    } catch (const std::exception& e) {
      why = errorText(e);
    }
  }
  if (latest.id.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Milestone not marked: %1").arg(logname::text(why));
    showError(failure(why));
    return false;
  }
  const VersionMilestoneResult result =
      changeMilestone(file,
                      {{QStringLiteral("cmd"), QStringLiteral("mark_milestone")},
                       {QStringLiteral("rev"), latest.id},
                       {QStringLiteral("name"), name},
                       {QStringLiteral("note"), note}},
                      tr("Saved %1: version %2 is the milestone %3.").arg(fileName, QString::number(latest.number), name),
                      failure);
  if (!result.done) {
    if (!result.message.isEmpty()) {
      showError(result.message);
    }
    return false;
  }
  // A problem the save told stays in sight.
  if (m_statusLevel != NoticeLevel::Error) {
    showHint(result.message);
  }
  return true;
}

QStringList MainWindow::milestoneNames(const QString& file) const {
  QStringList names;
  if (const std::optional<rust::Box<Project>> project = versionedProject(file)) {
    try {
      for (const FileMilestone& milestone : fileMilestones(vcs(**project, withPath("milestones", file)))) {
        names << milestone.name;
      }
    } catch (const std::exception& e) {
      // The mark itself refuses a name that is taken.
      qWarning().noquote() << QStringLiteral("Milestones not read: %1").arg(logname::text(errorText(e)));
    }
  }
  return names;
}

QHash<QString, QString> MainWindow::milestonesOfLinks(const QVector<TakenLink>& links) const {
  QHash<QString, QString> found;
  // The files a design's links are followed to are in its own project.
  const std::optional<rust::Box<Project>> project =
      links.isEmpty() ? std::nullopt : versionedProject(editedDesignFile());
  if (!project) {
    return found;
  }
  QHash<QString, QString> asked; // by file and digest
  for (const TakenLink& link : links) {
    const QString key = link.digest + QLatin1Char(' ') + link.file;
    if (!asked.contains(key)) {
      QString name;
      try {
        QJsonObject query = withPath("milestone_of", link.file);
        query.insert(QStringLiteral("digest"), link.digest);
        name = vcs(**project, query).value(QStringLiteral("milestone")).toObject().value(QStringLiteral("name")).toString();
      } catch (const std::exception& e) {
        qWarning().noquote() << QStringLiteral("Milestone of %1 not read: %2")
                                    .arg(logname::file(QFileInfo(link.file).fileName()), logname::text(errorText(e)));
      }
      asked.insert(key, name);
    }
    if (const QString name = asked.value(key); !name.isEmpty()) {
      found.insert(link.component, name);
    }
  }
  return found;
}

void MainWindow::showMilestonesOfLinks() {
  QList<MainWindow*> windows;
  if (m_windowManager != nullptr) {
    windows = m_windowManager->windows();
  }
  if (!windows.contains(this)) {
    windows << this;
  }
  for (MainWindow* window : std::as_const(windows)) {
    window->followChangedLinks();
  }
}

QString MainWindow::followRename(const Project& project, const QString& path) {
  try {
    const QJsonObject answer = vcs(project, withPath("follow_rename", path));
    const QString from = answer.value(QStringLiteral("renamed_from")).toString();
    if (from.isEmpty()) {
      return {};
    }
    qInfo().noquote() << QStringLiteral("Renamed from %1%2")
                             .arg(logname::file(from), answer.value(QStringLiteral("display_moved")).toBool()
                                            ? QStringLiteral(": its display state moved along")
                                            : QString());
    return QDir::cleanPath(QDir(projectRoot(project)).filePath(from));
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Version warning: %1").arg(logname::text(errorText(e)));
    return {};
  }
}

QJsonObject MainWindow::savedVersion() const {
  if (m_filePath.isEmpty() || isModified()) {
    return {};
  }
  const auto day = [](const QDateTime& time) { return time.toLocalTime().date().toString(Qt::ISODate); };
  if (const std::optional<rust::Box<Project>> project = versionedProject(m_filePath)) {
    try {
      const std::vector<FileVersion> versions = fileVersions(vcs(**project, withPath("history", m_filePath)));
      const bool recorded =
          !vcs(**project, withPath("status", m_filePath)).value(QStringLiteral("modified")).toBool(true);
      if (recorded && !versions.empty() && !versions.front().deleted()) {
        return {{QStringLiteral("number"), versions.front().number},
                {QStringLiteral("date"), day(versions.front().time)}};
      }
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Version of the design not read: %1").arg(logname::text(errorText(e)));
    }
  }
  const QFileInfo file(m_filePath);
  return file.exists() ? QJsonObject{{QStringLiteral("date"), day(file.lastModified())}} : QJsonObject();
}

void MainWindow::updateVersionStatus() {
  QString logged = QStringLiteral("none");
  int count = 0;
  if (std::optional<rust::Box<Project>> project = versionedProject(m_filePath)) {
    try {
      const QJsonObject info = vcs(**project, {{QStringLiteral("cmd"), QStringLiteral("info")}});
      const QString root = info.value(QStringLiteral("root")).toString();
      const QString name = logname::project(QFileInfo(root).fileName());
      const QString branch = info.value(QStringLiteral("branch")).isString()
                                 ? logname::text(info.value(QStringLiteral("branch")).toString())
                                 : QStringLiteral("detached");
      const QJsonArray versions =
          vcs(**project, withPath("history", m_filePath)).value(QStringLiteral("versions")).toArray();
      count = static_cast<int>(versions.size());
      logged = versions.isEmpty() ? QStringLiteral("%1, %2, no version").arg(name, branch)
                                  : QStringLiteral("%1, %2, v%3").arg(name, branch).arg(versions.size());
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Version warning: %1").arg(logname::text(errorText(e)));
    }
  }
  if (logged != m_loggedVersionStatus) {
    m_loggedVersionStatus = logged;
    qInfo().noquote() << QStringLiteral("Version status: %1").arg(logged);
  }
  // The project indicator's version, and its remote's state (P12 remote).
  m_indicator->setVersions(count);
  m_remote->refreshStatus();
  // The open design, as live updates tell others (mitcad#89).
  updateLive();
  // The Projects panel after a save, a sync or another design (mitcad#145).
  refreshProjectsPanel();
}

// ---------------------------------------------------------------------------
// Remote repositories (P12 remote)

void MainWindow::createRemote() {
  RemoteController::Host host;
  host.projectRoot = [this] { return projectRootWithHistory(); };
  host.filePath = [this] { return m_filePath; };
  host.modified = [this] { return hasOwnChanges(); }; // (mitcad#7823)
  host.titleBlockChanged = [this] { return titleBlockChanged(); };
  host.save = [this] { return save(); };
  host.author = [this](const Project& project) { return versionAuthor(project); };
  host.open = [this](const QString& path, QString& error) { return openFile(path, error); };
  host.versionsChanged = [this] {
    if (const std::optional<rust::Box<Project>> project = versionedProject(m_filePath)) {
      rememberVersionBase(**project, m_filePath);
    }
    updateVersionStatus();
    // The others' milestones came along, without a change of a linked file
    // (mitcad#8118).
    showMilestonesOfLinks();
  };
  host.status = [this](const QString& message, bool error) {
    if (error) {
      showError(message);
    } else {
      showHint(message);
    }
  };
  host.projectSettings = [this] { showProjectSettings(); };
  host.whenIdle = [this](std::function<void()> call) { whenIdle(m_remote, std::move(call)); };
  // Edit locks (mitcad#89): Send Anyway, and a newer version of a design
  // with a lock.
  host.confirmSend = [this] { return m_locks == nullptr || m_locks->confirmSend(); };
  host.newerVersion = [this](const QString& file, const QJsonObject& incoming) {
    return m_locks != nullptr && m_locks->newerVersion(file, incoming);
  };
  // Get newer versions automatically (mitcad#2348): not while a design of
  // the project, in any window, has unsaved changes, nor while one of the
  // files they change is open.
  host.takeBlocked = [this](const QString& root, const QStringList& changed) -> QString {
    QList<MainWindow*> windows;
    if (m_windowManager != nullptr) {
      windows = m_windowManager->windows();
    }
    if (!windows.contains(this)) {
      windows << this;
    }
    const QDir folder(root);
    for (MainWindow* window : windows) {
      const QString file = window != nullptr ? window->documentFilePath() : QString();
      if (file.isEmpty()) {
        continue;
      }
      const QString relative = QDir::fromNativeSeparators(folder.relativeFilePath(file));
      if (relative.startsWith(QLatin1String("../")) || QDir::isAbsolutePath(relative)) {
        continue; // another project's
      }
      const QString name = QFileInfo(file).fileName();
      if (window->hasUnsavedChanges()) {
        return QStringLiteral("%1 has unsaved changes").arg(name);
      }
      if (changed.contains(relative)) {
        return QStringLiteral("%1 is open").arg(name);
      }
    }
    return {};
  };
  // One Sync and Open in Browser for every kind of project (mitcad#2628,
  // files/MainWindowProjectMenu.cpp): a Git project's come back here, a
  // MitCad Cloud project's are its controller's.
  host.syncProject = [this] { syncProject(); };
  host.openProjectPage = [this] { openProjectInBrowser(); };
  host.offered = [this](const QString& id) {
    const bool cloudOn = m_cloud != nullptr && m_cloud->enabled();
    return id == QLatin1String("file.sync") ? projectmenu::syncWay(m_project.kind, cloudOn) != projectmenu::SyncWay::None
                                            : projectmenu::hasWebPage(m_project.kind, cloudOn);
  };
  host.refusal = [this](const QString& id) {
    const bool cloudOn = m_cloud != nullptr && m_cloud->enabled();
    if (id == QLatin1String("file.sync")) {
      return projectmenu::syncRefusal(m_project.kind, cloudOn);
    }
    return m_project.isProject() ? tr("the project has no web page: its versions are on this computer")
                                 : tr("no project is open");
  };
  m_remote = new RemoteController(*this, std::move(host), this);
  // The listed git projects' background sync (mitcad#2348): this window's
  // current project is its own remote work's; a project synced in the
  // background shows its new marks.
  BackgroundSync::instance().addWindow(this, [this] { return projectRootWithHistory(); });
  connect(&BackgroundSync::instance(), &BackgroundSync::projectSynced, this, [this] {
    refreshProjectsPanel();
    if (m_startPage != nullptr && m_startPage->isVisible()) {
      m_startPage->reloadProjects();
    }
  });
  // Its state in the project indicator.
  connect(m_remote, &RemoteController::stateChanged, this, [this] {
    if (m_indicator != nullptr) {
      m_indicator->setRemote(m_remote->indicatorState());
    }
  });
}

// ---------------------------------------------------------------------------
// Version History (P12e)

void MainWindow::showVersionHistory() {
  QString why;
  if (m_filePath.isEmpty() || !versionedProject(m_filePath, &why)) {
    qInfo().noquote() << QStringLiteral("Version History: no version history for %1")
                             .arg(logname::design(documentName()));
    QMessageBox box(QMessageBox::Question, tr("Version History"),
                    tr("%1 has no version history.").arg(documentName()), QMessageBox::Cancel, this);
    if (m_filePath.isEmpty() && m_project.hasHistory()) {
      box.setInformativeText(tr("Save it in the project to keep its versions."));
    } else {
      box.setInformativeText(tr("Versions are kept for the designs of projects: Save to Project puts it in "
                                "one."));
      QPushButton* save = box.addButton(tr("&Save to Project…"), QMessageBox::AcceptRole);
      box.setDefaultButton(save);
    }
    prepareModal(&box);
    execDialog(&box);
    if (box.clickedButton() != nullptr && box.buttonRole(box.clickedButton()) == QMessageBox::AcceptRole) {
      saveToProject();
    }
    return;
  }
  showVersionsOf(m_filePath);
}

void MainWindow::showVersionHistory(const QString& design) {
  const QString file = design; // the window's own path may change below
  MainWindow* holder = !m_filePath.isEmpty() && sameFile(m_filePath, file) ? this
                       : m_windowManager != nullptr                        ? m_windowManager->findByPath(file)
                                                                           : nullptr;
  if (holder == this) {
    showVersionHistory();
    return;
  }
  if (holder != nullptr) {
    // Open in another window or tab: brought forward, its own history.
    QString error;
    if (MainWindow* shown = m_windowManager->openFile(this, file, error)) {
      shown->showVersionHistory();
    } else if (!error.isEmpty()) {
      sheetWarning(this, tr("Version History"), error);
    }
    return;
  }
  if (!QFileInfo(file).isFile()) {
    sheetWarning(this, tr("Version History"),
                 tr("Could not open %1:\n%2").arg(QDir::toNativeSeparators(file), tr("The file does not exist.")));
    return;
  }
  QString why;
  if (!versionedProject(file, &why)) {
    qInfo().noquote() << QStringLiteral("Version History: no version history for %1").arg(logname::file(file));
    sheetInformation(this, tr("Version History"),
                     tr("%1 has no version history: %2").arg(QFileInfo(file).fileName(), why));
    return;
  }
  showVersionsOf(file);
}

void MainWindow::showVersionsOf(const QString& design) {
  const QString file = design; // the window's own path may change below
  // A design that is not this window's is not read: no comparison with it
  // and no rows of its Browser (mitcad#8207).
  const bool open = !m_filePath.isEmpty() && sameFile(m_filePath, file);
  VersionHistoryHost host;
  if (open) {
    host.compareWithOpen = [this, file](const FileVersion& version) { return compareWithOpenDesign(file, version); };
    // mitcad#7223.
    host.selectCam = [this](const QJsonObject& target) {
      return m_controller != nullptr && m_controller->revealCam(target);
    };
  }
  host.compareGeometry = [this, file](const FileVersion* before, const FileVersion& version) {
    return compareVersionGeometry(file, before, version);
  };
  host.saveCopy = [this, file](QWidget* parent, const FileVersion& version) {
    saveVersionCopy(parent, file, version);
  };
  // mitcad#3548.
  host.markRelease = [this, file](const FileVersion& version, const QString& name) {
    return markVersionRelease(file, version, name);
  };
  // mitcad#8118.
  const auto shown = [this](const VersionMilestoneResult& result) {
    if (result.done) {
      showHint(result.message);
    }
    return result;
  };
  const QString fileName = QFileInfo(file).fileName();
  host.markMilestone = [this, file, fileName, shown](const FileVersion& version, const QString& name,
                                                     const QString& note) {
    return shown(changeMilestone(
        file,
        {{QStringLiteral("cmd"), QStringLiteral("mark_milestone")},
         {QStringLiteral("rev"), version.id},
         {QStringLiteral("name"), name},
         {QStringLiteral("note"), note}},
        tr("Marked %1 of %2 as the milestone %3.").arg(version.label(), fileName, name), [&](const QString& why) {
          return tr("Could not mark %1 of %2 as a milestone: %3").arg(version.label(), fileName, why);
        }));
  };
  host.renameMilestone = [this, file, shown](const FileMilestone& milestone, const QString& name) {
    return shown(changeMilestone(
        file,
        {{QStringLiteral("cmd"), QStringLiteral("rename_milestone")},
         {QStringLiteral("id"), milestone.id},
         {QStringLiteral("name"), name}},
        tr("Renamed the milestone %1 to %2.").arg(milestone.name, name),
        [&](const QString& why) { return tr("Could not rename the milestone %1: %2").arg(milestone.name, why); }));
  };
  host.removeMilestone = [this, file, shown](const FileMilestone& milestone) {
    return shown(changeMilestone(
        file,
        {{QStringLiteral("cmd"), QStringLiteral("remove_milestone")}, {QStringLiteral("id"), milestone.id}},
        tr("Removed the milestone %1; its version stays.").arg(milestone.name),
        [&](const QString& why) { return tr("Could not remove the milestone %1: %2").arg(milestone.name, why); }));
  };
  VersionHistoryDialog::Choice choice = VersionHistoryDialog::Choice::None;
  FileVersion chosen;
  int count = 0;
  {
    // The window and its thread are gone before the choice is carried out.
    VersionHistoryDialog dialog(this, file, open && isModified(), host);
    prepareModal(&dialog);
    execDialog(&dialog);
    choice = dialog.choice();
    chosen = dialog.chosen();
    count = dialog.versionCount();
  }
  switch (choice) {
  case VersionHistoryDialog::Choice::Open:
    openChosenVersion(file, chosen, open);
    break;
  case VersionHistoryDialog::Choice::Restore:
    if (open) {
      restoreVersion(file, chosen, count + 1);
    } else {
      restoreClosedVersion(file, chosen, count + 1);
    }
    break;
  case VersionHistoryDialog::Choice::None:
    qInfo().noquote() << QStringLiteral("Version History closed");
    break;
  }
}

VersionComparisonAnswer MainWindow::compareWithOpenDesign(const QString& file, const FileVersion& version) {
  try {
    // Read from its commit, nothing computed; the open design as it is.
    const rust::Box<Project> project = open_project(rustStr(file.toUtf8()));
    const rust::Box<Document> old =
        load_version(*project, rustStr(version.id.toUtf8()), rustStr(file.toUtf8()));
    // For a person (mitcad#1741): names, no internal ids.
    const QJsonObject options{{QStringLiteral("plain"), true}};
    return comparisonAnswer(diff_documents(*old, idleDocument(), rustStr(compactJson(options))));
  } catch (const std::exception& e) {
    return {tr("Could not compare them: %1").arg(errorText(e)), QJsonObject()};
  }
}

std::optional<VersionComparisonAnswer> MainWindow::compareVersionGeometry(const QString& file,
                                                                          const FileVersion* before,
                                                                          const FileVersion& version) {
  const QByteArray path = file.toUtf8();
  const QByteArray id = version.id.toUtf8();
  const QByteArray beforeId = before != nullptr ? before->id.toUtf8() : QByteArray();
  const QByteArray options =
      compactJson({{QStringLiteral("geometry"), true}, {QStringLiteral("plain"), true}});
  // The versions take what the result store has (P7d).
  const QByteArray store = resultStoreDirectory().toUtf8();
  const QByteArray buildId = resultStoreBuildId().toUtf8();
  const QByteArray storeLabel = QFileInfo(file).fileName().toUtf8();
  const QString labels = before != nullptr ? tr("%1 and %2").arg(before->label(), version.label())
                                           : tr("%1 and the open design").arg(version.label());
  Document& open = *m_document;
  VersionComparisonAnswer answer;
  const bool done = runJob(QStringLiteral("compare"), tr("Comparing %1").arg(labels), [&](ModelJob& job) {
    // A project of the worker's own: a project is used by one thread.
    const rust::Box<Project> project = open_project(rustStr(path));
    const auto computed = [&](const QByteArray& rev, const QString& name) {
      job.setStage(tr("Computing %1").arg(name));
      const OpeningDesign opening; // the memory guard's words (mitcad#7468)
      rust::Box<Document> document = load_version(*project, rustStr(rev), rustStr(path));
      document->set_result_store(rustStr(store), rustStr(buildId), rustStr(storeLabel));
      {
        const AttachedJob attached(*document, job);
        document->command(rustStr(compactJson({{QStringLiteral("cmd"), QStringLiteral("recompute")}})));
      }
      return document;
    };
    const rust::Box<Document> to = computed(id, version.label());
    if (before != nullptr) {
      const rust::Box<Document> from = computed(beforeId, before->label());
      answer = comparisonAnswer(diff_documents(*from, *to, rustStr(options)));
    } else {
      // The open design's bodies as last computed; read on the worker,
      // which has the document during the job.
      job.setStage(tr("Comparing %1").arg(labels));
      answer = comparisonAnswer(diff_documents(*to, open, rustStr(options)));
    }
  });
  if (!done) {
    return std::nullopt;
  }
  return answer;
}

void MainWindow::openChosenVersion(const QString& file, const FileVersion& version, bool open) {
  const QPointer<MainWindow> guard(this);
  QString error;
  if (open || m_windowManager == nullptr) {
    openVersion(file, version, error);
  } else {
    // The design is not this window's: the version goes where the Start
    // page's Open puts a design (mitcad#8207).
    m_windowManager->openUnsaved(
        this, QStringLiteral("%1 %2").arg(QFileInfo(file).completeBaseName(), version.label()),
        [&file, &version](MainWindow& target, QString& failure) { return target.openVersion(file, version, failure); },
        error);
  }
  if (guard && !error.isEmpty()) {
    const QString message = tr("Could not open %1 of %2:\n%3").arg(version.label(), QFileInfo(file).fileName(), error);
    qWarning().noquote() << logname::text(message);
    sheetWarning(this, tr("MitCad"), message);
  }
}

bool MainWindow::openVersion(const QString& file, const FileVersion& version, QString& error) {
  error.clear();
  if (!maybeSave()) {
    return false;
  }
  const QString name = QStringLiteral("%1 %2").arg(QFileInfo(file).completeBaseName(), version.label());
  const QByteArray path = file.toUtf8();
  const QByteArray id = version.id.toUtf8();
  QString root;
  if (const std::optional<rust::Box<Project>> project = versionedProject(file)) {
    try {
      root = projectRoot(**project);
    } catch (const std::exception&) {
    }
  }
  QStringList warnings;
  QString release;
  const DocumentMaker read = [&](ModelJob& job) {
    job.setStage(tr("Reading %1").arg(name));
    // From the version's commit, its B-rep data from the same tree; links
    // are not followed (its bodies are those saved with it).
    const rust::Box<Project> project = open_project(rustStr(path));
    rust::Box<Document> document = load_version(*project, rustStr(id), rustStr(path));
    for (const rust::String& warning : document->load_warnings()) {
      warnings << qstr(warning);
    }
    // As recorded: nothing to save until it changes. Not marked (logged,
    // mitcad#4281), it opens as changed.
    markSavedState(*document, name);
    // The release that has its content (mitcad#3548), for its drawings'
    // {release} field; none for a version no release has.
    try {
      const QJsonObject of = vcs(*project, {{QStringLiteral("cmd"), QStringLiteral("release_of")},
                                            {QStringLiteral("path"), QString::fromUtf8(path)},
                                            {QStringLiteral("rev"), QString::fromUtf8(id)}});
      release = of.value(QStringLiteral("release")).toObject().value(QStringLiteral("name")).toString();
      if (!release.isEmpty()) {
        document->command(rustStr(compactJson(
            {{QStringLiteral("cmd"), QStringLiteral("set_version_release")}, {QStringLiteral("release"), release}})));
      }
    } catch (const std::exception& e) {
      warnings << QStringLiteral("its release could not be read: %1").arg(errorText(e));
      release.clear();
    }
    return document;
  };
  if (!installDocument(name, QString(), read, error)) {
    if (error.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Opening %1 cancelled").arg(logname::file(name));
      showHint(tr("Opening %1 canceled.").arg(name));
    }
    return false;
  }
  m_documentName = name;
  // Save As offers the project's folder.
  m_projectDir = root;
  updateWindowTitle();
  for (const QString& warning : std::as_const(warnings)) {
    qWarning().noquote() << QStringLiteral("Version warning: %1").arg(logname::text(warning));
  }
  qInfo().noquote() << QStringLiteral("Opened version %1 of %2 as %3")
                           .arg(version.labelWithId(), logname::file(QFileInfo(file).fileName()), logname::file(name));
  if (release.isEmpty()) {
    showHint(tr("Opened %1 of %2 as a new design; Save As keeps it as a file of its own.")
                 .arg(version.label(), QFileInfo(file).fileName()));
  } else {
    qInfo().noquote() << QStringLiteral("Opened version %1 is release %2").arg(version.label(), logname::text(release));
    showHint(tr("Opened %1 of %2, release %3, as a new design; Save As keeps it as a file of its own.")
                 .arg(version.label(), QFileInfo(file).fileName(), release));
  }
  // A version saved elsewhere gets its preview here.
  saveVersionThumbnail(version.blob);
  return true;
}

void MainWindow::restoreClosedVersion(const QString& file, const FileVersion& version, int next) {
  const QString name = QFileInfo(file).fileName();
  // Asked before the design is read, which may take long.
  if (!askRestoreVersion(this, name, version.labelWithId(), version.time.toString(QStringLiteral("yyyy-MM-dd HH:mm")),
                         next, false)) {
    return;
  }
  // Restore writes the file: the design opens first, where Open puts it, so
  // that its edit lock, a newer version on the server and the window that
  // shows the result are those of an open design (mitcad#8207).
  const QPointer<MainWindow> guard(this);
  QString error;
  QPointer<MainWindow> target;
  if (m_windowManager != nullptr) {
    target = m_windowManager->openFile(this, file, error);
  } else if (maybeSave() && openFile(file, error)) {
    target = this;
  }
  if (target == nullptr) {
    if (guard && !error.isEmpty()) {
      const QString message = tr("Could not open %1:\n%2").arg(QDir::toNativeSeparators(file), error);
      qWarning().noquote() << logname::text(message);
      sheetWarning(this, tr("MitCad"), message);
    } else if (guard) {
      showHint(tr("Restore canceled."));
    }
    return;
  }
  const bool settled = target->m_locks == nullptr || target->m_locks->waitUntilTaken();
  if (target == nullptr) {
    return;
  }
  if (!settled) {
    qInfo().noquote() << QStringLiteral("Restore: cancelled while taking the edit lock");
    target->showHint(tr("Restore canceled."));
    return;
  }
  target->restoreVersion(file, version, next, true);
}

void MainWindow::restoreVersion(const QString& file, const FileVersion& version, int next, bool asked) {
  // Restore writes the file: not while someone else edits it (mitcad#89).
  if (refuseReadOnly(QStringLiteral("restore %1").arg(version.label()))) {
    return;
  }
  // The restored design replaces the open one (mitcad#6418).
  if (sameFile(m_filePath, file) && !mayDropTitleBlock()) {
    return;
  }
  const QString name = QFileInfo(file).fileName();
  const bool modified = sameFile(m_filePath, file) && isModified();
  // Asked before the design opened (restoreClosedVersion): its opening made
  // no change of the user's to ask about.
  const std::optional<bool> saveFirst =
      asked && !hasOwnChanges()
          ? std::optional<bool>(false)
          : askRestoreVersion(this, name, version.labelWithId(),
                              version.time.toString(QStringLiteral("yyyy-MM-dd HH:mm")), next, modified);
  if (!saveFirst) {
    return;
  }
  if (modified) {
    if (*saveFirst) {
      // The changes are a version of their own, before the restore. Without
      // that version the restore would write over them: it stops, saying
      // why (mitcad#114).
      VersionRecord saved;
      if (!writeFile(file, QString(), &saved)) {
        if (saved.failure.isEmpty()) {
          qInfo().noquote() << QStringLiteral("Restore: cancelled while saving the changes");
          showHint(tr("Restore canceled."));
        } else if (!isModified()) {
          showError(tr("Restore canceled: your changes are saved in %1, but not as a version. %2")
                        .arg(name, saved.failure));
        } else {
          showError(tr("Restore canceled: your changes could not be saved. %1").arg(saved.failure));
        }
        return;
      }
    } else {
      qInfo().noquote() << QStringLiteral("Restore: the unsaved changes dropped");
    }
  }
  QString why;
  const std::optional<rust::Box<Project>> project = versionedProject(file, &why);
  if (!project) {
    showError(tr("Could not restore %1 of %2: %3").arg(version.label(), name, why));
    return;
  }
  // A sync moves the project's branch: the restore waits for it.
  m_remote->waitForBranch();
  const std::optional<QString> author = versionAuthor(**project);
  if (!author) {
    showHint(tr("Restore canceled."));
    return;
  }
  try {
    // The restore writes over the file: a change made there by another
    // program, which no version holds, is recorded first.
    const QJsonObject status = vcs(**project, withPath("status", file));
    const QString inFolder = status.value(QStringLiteral("file")).toString();
    if (!inFolder.isEmpty() && inFolder != status.value(QStringLiteral("head")).toString()) {
      const VersionRecord recorded =
          recordVersion(**project, file, {file}, tr("Save %1 as changed outside MitCad").arg(name), *author);
      if (!recorded.preserved) {
        showError(tr("Could not preserve the external changes of %1. Restore canceled. %2")
                      .arg(name, recorded.failure));
        return;
      }
      qInfo().noquote() << QStringLiteral("Restore: %1 changed outside MitCad, recorded first")
                               .arg(logname::file(name));
    }
  } catch (const std::exception& e) {
    showError(tr("Could not check %1 before restoring: %2. Restore canceled.").arg(name, errorText(e)));
    return;
  }
  const QString message = tr("Restore %1 of %2 (%3)").arg(version.label(), name, version.shortId);
  QJsonObject result;
  try {
    result = vcs(**project, {{QStringLiteral("cmd"), QStringLiteral("restore")},
                             {QStringLiteral("path"), file},
                             {QStringLiteral("rev"), version.id},
                             {QStringLiteral("message"), message},
                             {QStringLiteral("author"), *author}});
  } catch (const std::exception& e) {
    const QString failure = tr("Could not restore %1 of %2:\n%3").arg(version.label(), name, errorText(e));
    qWarning().noquote() << logname::text(failure);
    sheetWarning(this, tr("MitCad"), failure);
    return;
  }
  QStringList warnings;
  for (const QJsonValue& warning : result.value(QStringLiteral("warnings")).toArray()) {
    warnings << mitcad::modelMessage(warning.toString());
    qWarning().noquote() << QStringLiteral("Version warning: %1").arg(logname::text(warning.toString()));
  }
  const QString skipped = result.value(QStringLiteral("skipped")).toString();
  const QString commit = result.value(QStringLiteral("commit")).toString();
  const int number = versionCount(**project, file);
  QString status;
  bool problem = false;
  if (!skipped.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Version not recorded: %1").arg(logname::text(skipped));
    status = tr("Restored %1 of %2 into the file, but the version was not recorded: %3")
                 .arg(version.label(), name, skipped);
    problem = true;
  } else if (commit.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Version unchanged: %1 (v%2)").arg(logname::file(name)).arg(number);
    status = tr("%1 of %2 is the latest version's design already.").arg(version.label(), name);
  } else {
    qInfo().noquote() << QStringLiteral("Version restored: %1 %2 as v%3 (%4)")
                             .arg(logname::file(name), version.labelWithId())
                             .arg(number)
                             .arg(shortId(commit));
    status = tr("Restored %1 of %2 as version %3 (%4).").arg(version.label(), name).arg(number).arg(shortId(commit));
  }
  if (!warnings.isEmpty()) {
    status += QLatin1Char(' ') + warnings.join(QStringLiteral("; "));
    problem = true;
  }
  // The window's design is the restored one now: the file as written, with
  // what Save compares it with (rememberVersionBase) and the status bar.
  QString error;
  if (loadDesign(file, error)) {
    saveVersionThumbnail(version.blob);
  } else if (error.isEmpty()) {
    status += QLatin1Char(' ') + tr("Opening it was canceled: open %1 to see it.").arg(name);
    problem = true;
  } else {
    status += QLatin1Char(' ') + tr("It could not be opened: %1").arg(error);
    problem = true;
  }
  if (problem) {
    showError(status);
  } else {
    showHint(status);
  }
}

void MainWindow::saveVersionCopy(QWidget* parent, const QString& file, const FileVersion& version) {
  const QFileInfo info(file);
  const QString suggested = QStringLiteral("%1 %2.mitcad").arg(info.completeBaseName(), version.label());
  qInfo().noquote() << QStringLiteral("Save Copy As dialog: %1").arg(logname::file(suggested));
  QString chosen;
  // In its project: the project, folder and name chosen in the project
  // picker (mitcad#176); Another Folder... the file dialog.
  const ProjectState fileProject = projectOfFile(file);
  if (fileProject.hasHistory()) {
    ProjectPickerOptions options;
    options.title = tr("Save a Copy in a Project");
    options.text = tr("The project and the folder for the copy of %1 of %2, and its name there:")
                       .arg(version.label(), info.fileName());
    options.acceptText = tr("&Save");
    options.otherText = tr("&Another Folder…");
    options.root = fileProject.root;
    options.folder = folderInProject(fileProject.root, info.absolutePath());
    options.name = QFileInfo(suggested).completeBaseName();
    offerNewFolder(options);
    const std::optional<ProjectPickerResult> picked = pickInProjects(parent, options);
    if (!picked) {
      qInfo().noquote() << QStringLiteral("Save Copy As cancelled");
      return;
    }
    chosen = picked->other ? QString() : picked->path;
  }
  if (chosen.isEmpty()) {
    // Always the design's own folder: no remembered one (mitcad#498).
    QFileDialog dialog(parent, tr("Save Copy As"), dialogStartFolder(DialogGroup::SaveCopy, info.absolutePath()),
                       tr("MitCad designs (*.mitcad)"));
    prepareFileDialog(&dialog);
    dialog.setAcceptMode(QFileDialog::AcceptSave);
    dialog.setDefaultSuffix(QStringLiteral("mitcad"));
    dialog.selectFile(suggested);
    if (execDialog(&dialog) != QDialog::Accepted || dialog.selectedFiles().isEmpty()) {
      qInfo().noquote() << QStringLiteral("Save Copy As cancelled");
      return;
    }
    chosen = dialog.selectedFiles().constFirst();
  }
  const QString target = QFileInfo(chosen).absoluteFilePath();
  const QString name = info.fileName();
  if (sameFile(target, file) || sameFile(target, m_filePath)) {
    sheetInformation(parent, tr("Save Copy As"),
                             tr("%1 is the design's own file: Restore makes %2 its latest version.")
                                 .arg(QFileInfo(target).fileName(), version.label()));
    return;
  }
  // The version as recorded, nothing computed: in a project its B-rep data
  // goes to the project's store, elsewhere into the file (P12a). Its links
  // keep their targets from the copy's folder too (mitcad#6254), or in
  // another project their copies there, asked first (mitcad#6383).
  const ProjectState place = projectOfFile(target);
  CopiedDesignFiles copied{};
  try {
    const QByteArray from = file.toUtf8();
    const QByteArray to = target.toUtf8();
    const rust::Box<Project> project = open_project(rustStr(from));
    rust::Box<Document> document = load_version(*project, rustStr(version.id.toUtf8()), rustStr(from));
    const std::optional<bool> bring =
        askBringLinked(parent, tr("Save Copy As"), pathList(document->designs_to_bring(rustStr(from), rustStr(to))),
                       target);
    if (!bring) {
      qInfo().noquote() << QStringLiteral("Save Copy As cancelled");
      return;
    }
    if (place.hasHistory()) {
      // A sync of that project's branch ends first.
      m_remote->waitForBranch(isCurrentProject(place) ? QString() : place.root);
    }
    copied = document->save_design_copy(rustStr(from), rustStr(to), "auto", *bring);
  } catch (const std::exception& e) {
    const QString failure = tr("Could not save %1 of %2 as %3:\n%4")
                                .arg(version.label(), name, QDir::toNativeSeparators(target), errorText(e));
    qWarning().noquote() << logname::text(failure);
    sheetWarning(parent, tr("Save Copy As"), failure);
    return;
  }
  qInfo().noquote() << QStringLiteral("Saved a copy of %1 %2 as %3")
                           .arg(logname::file(name), version.labelWithId(), logname::file(target));
  VersionRecord status;
  status.status = tr("Saved %1 of %2 as %3.").arg(version.label(), name, QDir::toNativeSeparators(target));
  // In a project with version history the copy is a version of its own,
  // with the linked designs brought along.
  bool recorded = false;
  if (const std::optional<rust::Box<Project>> project = versionedProject(target)) {
    if (const std::optional<QString> author = versionAuthor(**project)) {
      const QString copy = QFileInfo(target).fileName();
      status = recordVersion(**project, target, QStringList{target} + pathList(copied.brought),
                             tr("Save %1: a copy of %2 of %3 (%4)").arg(copy, version.label(), name, version.shortId),
                             *author);
      recorded = true;
    }
  }
  finishDesignCopy(target, copied, status, recorded);
}

void MainWindow::saveVersionThumbnail(const QString& blob, const QImage& shown) {
  const QString path = versionThumbnailPath(blob);
  if (path.isEmpty() || QFileInfo::exists(path) || !m_viewer->isVisible()) {
    return;
  }
  // The view as it is now (with Mesa in tests and in session 0 too).
  const QImage frame = shown.isNull() ? m_viewer->grabPicture() : shown;
  if (frame.isNull()) {
    return;
  }
  const QImage image = frame.scaled(kThumbnailSize, kThumbnailSize, Qt::KeepAspectRatio, Qt::SmoothTransformation);
  QDir().mkpath(QFileInfo(path).absolutePath());
  QSaveFile out(path);
  if (!out.open(QIODevice::WriteOnly) || !image.save(&out, "PNG") || !out.commit()) {
    qWarning().noquote() << QStringLiteral("Version preview not saved: %1").arg(out.errorString());
    return;
  }
  qInfo().noquote() << QStringLiteral("Version preview saved: %1 (%2 x %3)")
                           .arg(blob.left(7))
                           .arg(image.width())
                           .arg(image.height());
}

} // namespace mitcad
