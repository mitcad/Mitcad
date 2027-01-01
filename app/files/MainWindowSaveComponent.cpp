// SPDX-License-Identifier: MIT
// New Component's In Its Own File (mitcad#6002) asks for its file the same
// way (askComponentDesignFile) and writes an empty Component design there,
// linked, as one undo step.
//
// Save Component as Design (mitcad#1057): a component's browser row writes
// the component as a design file of its own. A dialog lists what it refers
// to outside itself, which the new design freezes at its current geometry
// or leaves out (the model's `save_component_as_design` query), and offers
// Replace with a link to the new file; Save… asks for the file as Save As
// does (the project picker in a project with versions, else the file
// dialog in the design's folder), with the component's name proposed, and
// the model's `save_component_as_design` writes it. Save as Single Body
// (mitcad#3421) writes the solids of the root or an occurrence as one body
// of a design of its own, with the same guard against this design's files.
#include "../MainWindow.hpp"

#include <memory>
#include <optional>

#include <QCheckBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QListWidget>
#include <QMessageBox>
#include <QPushButton>
#include <QSettings>
#include <QStringList>
#include <QTimer>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/InitialFolder.hpp"
#include "../framework/Json.hpp"
#include "../projects/ProjectPicker.hpp"
#include "FileDialogs.hpp"
#include "LeftOutWings.hpp"
#include "LinkedFiles.hpp"
#include "NewDesignPreset.hpp"
#include "OwnDesignPresets.hpp"
#include "Projects.hpp"
#include "RemoteController.hpp"
#include "SaveComponentTarget.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The dialog's answer: Replace with a link, or none when cancelled.
std::optional<bool> askSaveComponent(QWidget* parent, const QString& name, const QStringList& references) {
  QDialog dialog(parent);
  dialog.setWindowTitle(QObject::tr("Save Component as Design"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* intro = new QLabel(QObject::tr("Saves %1 as a design file of its own, with its features, sketches, "
                                       "parameters and the components in it.")
                               .arg(name));
  intro->setWordWrap(true);
  layout->addWidget(intro);
  if (references.isEmpty()) {
    layout->addWidget(new QLabel(QObject::tr("It refers to nothing outside itself.")));
  } else {
    auto* heading = new QLabel(QObject::tr("References to other components, which the new design freezes at "
                                           "their current geometry or leaves out:"));
    heading->setWordWrap(true);
    layout->addWidget(heading);
    auto* list = new QListWidget;
    list->addItems(references);
    list->setSelectionMode(QAbstractItemView::NoSelection);
    list->setObjectName(QStringLiteral("saveComponentReferences"));
    layout->addWidget(list);
  }
  auto* replace = new QCheckBox(QObject::tr("&Replace with a link to the new file"));
  replace->setToolTip(QObject::tr("This design shows the new file's bodies in place of the component"));
  // Logged as it changes, so that a test sees its key took effect before
  // it saves.
  QObject::connect(replace, &QCheckBox::toggled, &dialog, [](bool on) {
    qDebug().noquote() << QStringLiteral("Save Component as Design dialog: replace with a link checked: %1")
                              .arg(on ? QStringLiteral("yes") : QStringLiteral("no"));
  });
  layout->addWidget(replace);
  // Parented to the dialog before Save… is made its default: a default
  // button set outside a dialog is not the dialog's, and the dialog then
  // makes the first auto-default button (Cancel) its default, which Enter
  // pressed.
  auto* buttons = new QDialogButtonBox(&dialog);
  QPushButton* save = buttons->addButton(QObject::tr("&Save…"), QDialogButtonBox::AcceptRole);
  buttons->addButton(QDialogButtonBox::Cancel);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  save->setDefault(true);
  qDebug().noquote() << QStringLiteral("Save Component as Design dialog opened: %1; references: %2")
                            .arg(logname::component(name), references.isEmpty() ? QStringLiteral("none")
                                                            : references.join(QStringLiteral(" | ")));
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << "Save Component as Design cancelled";
    return std::nullopt;
  }
  qDebug().noquote() << QStringLiteral("Save Component as Design dialog: replace with a link: %1")
                            .arg(replace->isChecked() ? QStringLiteral("yes") : QStringLiteral("no"));
  return replace->isChecked();
}

// What to do with a component saved with Replace with a link to a file the
// link would not follow (mitcad#1739): save into the project's parts folder
// instead, or save where it was asked and link that file as it is.
enum class OutsideSaveChoice { IntoProject, There };

// Asked before the file is written, in Insert Component's words for a file
// outside the project (`askOutsideLink`, mitcad#1719); nothing when
// cancelled. `inProject`: the design is in a project (else its own folder
// is what its links are followed in). `title` is the box's, `logName`
// names the work in the log (New Component in Its Own File asks it too,
// mitcad#6002).
std::optional<OutsideSaveChoice> askOutsideSave(QWidget* parent, const QString& title, const QString& logName,
                                                const QString& file, bool inProject) {
  const QString name = QFileInfo(file).fileName();
  const QString text =
      inProject ? QObject::tr("%1 is outside this design's project, so a link to it is not followed: changes to "
                              "the file will not come in.")
                      .arg(name)
                : QObject::tr("%1 is outside this design's folder, so a link to it is not followed: changes to "
                              "the file will not come in.")
                      .arg(name);
  const QString more =
      inProject ? QObject::tr("Save it into the project's parts folder and link that file, or save it where you "
                              "chose and link it as it is.")
                : QObject::tr("Save it into the parts folder beside this design and link that file, or save it "
                              "where you chose and link it as it is.");
  // A question, not a warning: no answer loses anything (docs/ui/feedback.md,
  // "Waiting and confirmation"), as Insert Component's (mitcad#6513).
  QMessageBox box(QMessageBox::Question, title, text, QMessageBox::Cancel, parent);
  box.setObjectName(QStringLiteral("saveComponentOutsideLink"));
  box.setInformativeText(more);
  QPushButton* into = box.addButton(inProject ? QObject::tr("Save into the Project and &Link")
                                              : QObject::tr("Save into the Parts Folder and &Link"),
                                    QMessageBox::AcceptRole);
  into->setToolTip(inProject
                       ? QObject::tr("The file in the project is linked and followed when the design opens")
                       : QObject::tr("The file in the parts folder is linked and followed when the design opens"));
  QPushButton* there = box.addButton(QObject::tr("Save &There and Link"), QMessageBox::AcceptRole);
  there->setToolTip(QObject::tr("The link is not followed: the component keeps the bodies saved with this design"));
  box.setDefaultButton(into);
  QString intoLabel = into->text();
  QString thereLabel = there->text();
  intoLabel.remove(QLatin1Char('&'));
  thereLabel.remove(QLatin1Char('&'));
  qDebug().noquote() << QStringLiteral("%1 outside the project: %2 (%3); choices %4 | %5 | Cancel; icon %6")
                            .arg(logName, logname::file(name),
                                 inProject ? QStringLiteral("project") : QStringLiteral("folder"),
                                 intoLabel, thereLabel, messageIconName(box));
  qDebug().noquote() << QStringLiteral("%1 outside the project text: %2 %3")
                            .arg(logName, logname::text(text), logname::text(more));
  prepareModal(&box);
  execDialog(&box);
  std::optional<OutsideSaveChoice> chosen;
  QString how = QStringLiteral("cancelled");
  if (box.clickedButton() == into) {
    chosen = OutsideSaveChoice::IntoProject;
    how = QStringLiteral("save into the project and link");
  } else if (box.clickedButton() == there) {
    chosen = OutsideSaveChoice::There;
    how = QStringLiteral("save there and link");
  }
  qDebug().noquote() << QStringLiteral("%1 outside the project: %2").arg(logName, how);
  return chosen;
}

// A file of the name `name` in `folder` that is not there yet: the name
// itself, else with a suffix (`Box_2.mitcad`), as the copies of linked
// files are named (mitcad#1719).
QString freeFileIn(const QString& folder, const QString& name) {
  const QFileInfo info(name);
  const QString stem = info.completeBaseName();
  QString suffix = info.suffix();
  if (!suffix.isEmpty()) {
    suffix.prepend(QLatin1Char('.'));
  }
  QString path = QDir(folder).filePath(name);
  for (int n = 2; QFileInfo::exists(path); ++n) {
    path = QDir(folder).filePath(QStringLiteral("%1_%2%3").arg(stem).arg(n).arg(suffix));
  }
  return path;
}

// The files the design's components are linked from (the `components`
// query's `link`), absolute: a relative one in the design's folder `base`.
QStringList linkedFiles(const QJsonObject& components, const QString& base) {
  QStringList files;
  for (const QJsonValue& value : components.value(QStringLiteral("components")).toArray()) {
    const QString link = value.toObject().value(QStringLiteral("link")).toString();
    if (link.isEmpty()) {
      continue;
    }
    if (QDir::isAbsolutePath(link)) {
      files << link;
    } else if (!base.isEmpty()) {
      files << QDir(base).absoluteFilePath(link);
    }
  }
  return files;
}

} // namespace

void MainWindow::saveComponentAsDesign(const QString& component, const QString& name) {
  if (m_session && (m_nativeUi || modelBusy())) {
    showHint(tr("Finish the current command before saving."));
    return;
  }
  // The component as the Browser's menu named it when it opened: deleted
  // since (an undo, a command run while the menu was open), the model
  // refuses it, and the refusal ends here instead of escaping the menu's
  // action (mitcad#4158).
  QJsonObject listed;
  try {
    listed = query({{QStringLiteral("query"), QStringLiteral("save_component_as_design")},
                    {QStringLiteral("component"), component}})
                 .toObject();
  } catch (const rust::Error& error) {
    qInfo().noquote() << QStringLiteral("Save Component as Design refused: %1").arg(logname::text(modelText(error)));
    sheetWarning(this, tr("Save Component as Design"),
                 tr("Could not save the component as a design: it is no longer in the design."));
    return;
  }
  const QString shown = listed.value(QStringLiteral("name")).toString(name);
  const QString blocked = listed.value(QStringLiteral("blocked")).toString();
  if (listed.isEmpty() || !blocked.isEmpty()) {
    const QString why = blocked.isEmpty() ? m_lastError : blocked;
    qDebug().noquote() << QStringLiteral("Save Component as Design blocked: %1").arg(logname::text(why));
    sheetWarning(this, tr("Save Component as Design"), tr("Could not save %1 as a design: %2").arg(shown, why));
    return;
  }
  QStringList references;
  for (const QJsonValue& reference : listed.value(QStringLiteral("references")).toArray()) {
    references << reference.toObject().value(QStringLiteral("message")).toString();
  }
  const std::optional<bool> replace = askSaveComponent(this, shown, references);
  if (!replace) {
    return;
  }

  bool picked = false;
  const QString absolute = askComponentDesignFile(tr("Save Component as Design"),
                                                  QStringLiteral("Save Component as Design"), shown, *replace, &picked);
  if (absolute.isEmpty()) {
    return;
  }
  const QString base = documentFolder();

  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("save_component_as_design")},
                      {QStringLiteral("component"), component},
                      {QStringLiteral("path"), absolute},
                      {QStringLiteral("replace"), *replace}};
  if (!base.isEmpty()) {
    command.insert(QStringLiteral("base"), base);
  }
  // In a project with version history the new file is recorded as a
  // version: a sync moving the project's branch is waited for before a file
  // in it is written, as Save does.
  const std::optional<rust::Box<Project>> project = versionedProject(absolute);
  if (project) {
    m_remote->waitForBranch();
  }
  const QString over = cloudContentBefore(absolute);
  // Through runModelCommand, which refreshes the scene, the browser and
  // the timeline afterwards: a replaced component is linked from now on.
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    sheetCritical(this, tr("Save Component as Design"),
                  tr("Could not save %1 as %2:\n%3").arg(shown, QDir::toNativeSeparators(absolute), m_lastError));
    return;
  }
  {
    // The file may have been another design's until now (mitcad#7912).
    QSettings settings;
    initial_folder::forget(settings, absolute);
  }
  const int count = static_cast<int>(result.value(QStringLiteral("references")).toArray().size());
  const bool replaced = result.value(QStringLiteral("replaced")).toBool();
  qInfo().noquote() << QStringLiteral("Saved component %1 as design %2: %3 reference(s), replaced: %4")
                           .arg(shown, absolute)
                           .arg(count)
                           .arg(replaced ? QStringLiteral("yes") : QStringLiteral("no"));

  // In a project with versions the new file is a version of its own.
  QString status = replaced ? tr("Saved %1 as %2 and replaced it with a link to it.")
                                  .arg(shown, QDir::toNativeSeparators(absolute))
                            : tr("Saved %1 as %2.").arg(shown, QDir::toNativeSeparators(absolute));
  bool problem = false;
  if (project) {
    if (const std::optional<QString> author = versionAuthor(**project)) {
      const VersionRecord record = recordVersion(**project, absolute, QStringList{absolute},
                                                 QStringLiteral("Save %1 as a design of its own").arg(shown), *author);
      if (record.problem) {
        status = record.status;
        problem = true;
      }
    }
  }
  if (picked) {
    showDesignInPanel(absolute);
  }
  if (problem) {
    showWarning(status);
  } else {
    showHint(status);
  }
  if (!project) {
    // In a MitCad Cloud project: uploaded as a save is. After the line above,
    // which would hide why it cannot be.
    uploadWrittenDesign(absolute, over);
  }
}

QString MainWindow::askComponentDesignFile(const QString& title, const QString& logName, const QString& shown,
                                           bool replace, bool* picked) {
  *picked = false;
  // The file, as Save As asks for it: the project picker in a project with
  // versions, else the file dialog in the design's folder.
  QString path;
  const std::pair<QString, QString> place = saveAsProjectPlace();
  if (!place.first.isEmpty()) {
    ProjectPickerOptions options;
    options.title = tr("Save in a Project");
    options.text = tr("The project and the folder for %1, and its name there:").arg(shown);
    options.acceptText = tr("&Save");
    options.otherText = tr("&Another Folder…");
    options.root = place.first;
    options.folder = place.second;
    options.name = shown;
    offerNewFolder(options);
    const std::optional<ProjectPickerResult> chosen = pickInProjects(this, options);
    if (!chosen) {
      qDebug().noquote() << QStringLiteral("%1 cancelled").arg(logName);
      return QString();
    }
    if (!chosen->other) {
      path = chosen->path;
      *picked = true;
    }
  }
  if (path.isEmpty()) {
    const QString folder =
        m_filePath.isEmpty() ? dialogFolder(DialogGroup::Open) : documentFolder();
    path = dialogSaveFileName(this, tr("Save Design File"),
                              QDir(folder).filePath(shown + QStringLiteral(".mitcad")),
                              tr("MitCad designs (*.mitcad)"));
    if (path.isEmpty()) {
      qDebug().noquote() << QStringLiteral("%1 cancelled").arg(logName);
      return QString();
    }
    if (QFileInfo(path).suffix().isEmpty()) {
      path += QStringLiteral(".mitcad");
    }
    rememberDialogFolder(DialogGroup::Open, path);
  }
  QString absolute = QFileInfo(path).absoluteFilePath();
  const QString base = documentFolder();
  // Replace with a link to a file outside the design's project: the link
  // would not be followed when the design opens again (mitcad#929). Said
  // before saving, with the project's parts folder offered instead, as
  // Insert Component does (mitcad#1719, mitcad#1739). A design not saved
  // yet has no project to tell.
  if (replace && !base.isEmpty()) {
    QJsonObject check;
    try {
      check = queryObject({{QStringLiteral("query"), QStringLiteral("link_check")},
                           {QStringLiteral("path"), absolute},
                           {QStringLiteral("base"), base}});
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("%1: the link not checked: %2").arg(logName, logname::text(errorText(e)));
    }
    const QString folder = check.value(QStringLiteral("folder")).toString();
    if (check.value(QStringLiteral("followed")) == QJsonValue(false) && !folder.isEmpty()) {
      const QString root = QFileInfo(folder).absolutePath();
      const bool inProject = QFileInfo::exists(QDir(root).filePath(QStringLiteral(".mitcad/project.json")));
      const std::optional<OutsideSaveChoice> choice = askOutsideSave(this, title, logName, absolute, inProject);
      if (!choice) {
        qDebug().noquote() << QStringLiteral("%1 cancelled").arg(logName);
        return QString();
      }
      if (*choice == OutsideSaveChoice::IntoProject) {
        // The folder is made when the first file goes into it; a name
        // taken there is not written over.
        if (!QDir().mkpath(folder)) {
          qWarning().noquote() << QStringLiteral("%1: could not make %2").arg(logName, folder);
        }
        absolute = freeFileIn(folder, QFileInfo(absolute).fileName());
        const QString savedInto = QDir(root).relativeFilePath(absolute);
        qInfo().noquote() << QStringLiteral("%1: saving into the project as %2").arg(logName, savedInto);
      }
    }
  }
  if (m_inPlaceHolder && saveComponentClash(absolute, m_filePath, {}) == SaveComponentClash::Design) {
    // The assembly around the design edited in place waits unsaved in this
    // window: its file is not written over either (mitcad#8060).
    qDebug().noquote() << QStringLiteral("%1 refused: %2 is the holder's file").arg(logName, absolute);
    sheetWarning(this, title,
                 tr("Could not save %1 over %2, the assembly this design is edited in place in: choose another file.")
                     .arg(shown, QDir::toNativeSeparators(absolute)));
    return QString();
  }
  // Not over the design's own file or a file it links, however the path is
  // spelled (mitcad#1148): a name that differs only in case on a disk that
  // ignores it, a path through a link or with "..".
  const QStringList linked = linkedFiles(queryObject({{QStringLiteral("query"), QStringLiteral("components")}}), base);
  const SaveComponentClash clash = saveComponentClash(absolute, editedDesignFile(), linked);
  if (clash != SaveComponentClash::None) {
    const bool own = clash == SaveComponentClash::Design;
    qDebug().noquote() << QStringLiteral("%1 refused: %2 is %3")
                              .arg(logName, absolute,
                                   own ? QStringLiteral("this design's own file")
                                       : QStringLiteral("a linked component's file"));
    sheetWarning(this, title,
                 own ? tr("Could not save %1 over this design's own file: choose another file.").arg(shown)
                     : tr("Could not save %1 over %2, which a component of this design is linked from: "
                          "choose another file.")
                           .arg(shown, QDir::toNativeSeparators(absolute)));
    return QString();
  }
  return absolute;
}

// New Component's In Its Own File (mitcad#6002): the steps of New
// Component, Design Policy… › Component and Save Component as Design with
// Replace with a link to the new file in one go. The file is asked for
// before anything changes; the component is made, written and linked as
// one undo step, which Undo takes back (the file stays on disk, as Save
// Component as Design leaves it).
bool MainWindow::newComponentInOwnFile(const QString& requested, bool editAfter) {
  const QString title = tr("New Component");
  const QString logName = QStringLiteral("New Component in Its Own File");
  // The name: the Name field's, else the next free ComponentN, as the
  // model names a new component (Assembly::unused_name), so that the file
  // is proposed under the component's name.
  QStringList names;
  try {
    for (const QJsonValue& value :
         queryObject({{QStringLiteral("query"), QStringLiteral("components")}}).value(QStringLiteral("components")).toArray()) {
      names << value.toObject().value(QStringLiteral("name")).toString();
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("%1: the components not read: %2").arg(logName, logname::text(errorText(e)));
  }
  QString name = requested.trimmed();
  if (name.isEmpty()) {
    for (int n = 1;; ++n) {
      name = QStringLiteral("Component%1").arg(n);
      if (!names.contains(name)) {
        break;
      }
    }
  } else if (names.contains(name)) {
    // Said before the file is asked for: the model would refuse the name.
    qDebug().noquote() << QStringLiteral("%1 refused: the name %2 is taken").arg(logName, logname::component(name));
    sheetWarning(this, title, tr("A component named %1 is in the design already: choose another name.").arg(name));
    return false;
  }

  bool picked = false;
  const QString absolute = askComponentDesignFile(title, logName, name, true, &picked);
  if (absolute.isEmpty()) {
    return false;
  }

  // The Component preset, unless the file's project enforces a design
  // policy that does not allow it: then the project's default preset (an
  // allowed one), as a new design there would have.
  QString preset = QStringLiteral("part");
  const ProjectState project = projectOfFile(absolute);
  if (project.isProject()) {
    const ProjectDesignPolicy policy = projectDesignPolicyAt(project.root);
    if (policy.present && policy.enforced && !policy.allowed.isEmpty() && !policy.allowed.contains(preset)) {
      preset = policy.allowed.contains(policy.defaultPreset) ? policy.defaultPreset : policy.allowed.first();
      qInfo().noquote() << QStringLiteral("%1: the project's design policy does not allow the Component preset: %2")
                               .arg(logName, preset);
    }
  }

  // In a project with version history the new file is recorded as a
  // version: a sync moving the project's branch is waited for before a file
  // in it is written, as Save does.
  const std::optional<rust::Box<Project>> versioned = versionedProject(absolute);
  if (versioned) {
    m_remote->waitForBranch();
  }
  const QString over = cloudContentBefore(absolute);
  const QString base = documentFolder();
  const QString label = QStringLiteral("New Component %1 in Its Own File").arg(name);
  beforeCountedSteps();
  const UndoSteps steps = undoSteps();
  // Not activated: a linked component cannot be active.
  QJsonObject made;
  if (!runCommand({{QStringLiteral("cmd"), QStringLiteral("create_component")},
                   {QStringLiteral("name"), name},
                   {QStringLiteral("policy"), preset},
                   {QStringLiteral("activate"), false}},
                  &made)) {
    sheetCritical(this, title, tr("Could not make %1:\n%2").arg(name, m_lastError));
    return false;
  }
  // By its uid: a name that reads as another component's uid is not
  // mistaken for it.
  const QString component = made.value(QStringLiteral("component")).toString();
  QJsonObject save{{QStringLiteral("cmd"), QStringLiteral("save_component_as_design")},
                   {QStringLiteral("component"), component},
                   {QStringLiteral("path"), absolute},
                   {QStringLiteral("replace"), true}};
  if (!base.isEmpty()) {
    save.insert(QStringLiteral("base"), base);
  }
  if (!runCommand(save)) {
    // Nothing of it stays: the design as it was before OK.
    const QString error = m_lastError;
    takeBack(steps);
    refreshScene();
    qDebug().noquote() << QStringLiteral("%1: not written, taken back: %2")
                              .arg(logName, logname::text(QString(error).replace(QLatin1Char('\n'), QLatin1Char(' '))));
    sheetCritical(this, title,
                  tr("Could not save %1 as %2:\n%3").arg(name, QDir::toNativeSeparators(absolute), error));
    return false;
  }
  steps.merge(label);
  refreshScene();
  qInfo().noquote() << QStringLiteral("%1: %2 (%3) written to %4 with the %5 preset and linked")
                           .arg(logName, name, component, absolute, preset);

  QString status = tr("Made %1 in its own file %2 and linked it.").arg(name, QDir::toNativeSeparators(absolute));
  bool problem = false;
  if (versioned) {
    if (const std::optional<QString> author = versionAuthor(**versioned)) {
      const VersionRecord record = recordVersion(**versioned, absolute, QStringList{absolute},
                                                 QStringLiteral("New component %1 in its own file").arg(name), *author);
      if (record.problem) {
        status = record.status;
        problem = true;
      }
    }
  }
  if (picked) {
    showDesignInPanel(absolute);
  }
  if (problem) {
    showWarning(status);
  } else {
    showHint(status);
  }
  // In a MitCad Cloud project: uploaded as a save is, before the design that
  // links it is.
  const QString notQueued = versioned ? QString() : uploadWrittenDesign(absolute, over);

  // Edit in Place once New Component's panel has closed: the window takes
  // no change while a command is open.
  if (editAfter) {
    const auto start = [this, component, absolute, notQueued] {
      qDebug().noquote() << QStringLiteral("New Component in Its Own File: Edit in Place of %1").arg(component);
      editInPlace(component);
      if (!notQueued.isEmpty() && m_inPlaceHolder && sameFile(m_inPlaceFile, absolute)) {
        // The mode's own line hides it: said again once the mode has ended,
        // unless a save in it is queued.
        m_sourceSaveProblem = notQueued;
      }
    };
    if (m_session != nullptr) {
      auto connection = std::make_shared<QMetaObject::Connection>();
      *connection = connect(m_session, &CommandSession::finished, this, [this, connection, start](bool committed) {
        QObject::disconnect(*connection);
        if (committed) {
          QTimer::singleShot(0, this, start);
        }
      });
    } else {
      QTimer::singleShot(0, this, start);
    }
  }
  return true;
}

// Save as Single Body (mitcad#3421): the solids the root or an occurrence
// shows, placed as they are now, written as one body of a design file of
// its own (the model's `save_as_single_body`). The file dialog proposes
// the name; nothing in this design changes and the file does not follow it.
void MainWindow::saveAsSingleBody(const QString& occurrence, const QString& name) {
  const QString title = tr("Save as Single Body");
  if (m_session && (m_nativeUi || modelBusy())) {
    showHint(tr("Finish the current command before saving."));
    return;
  }
  QJsonObject plan;
  try {
    plan = queryObject(
        {{QStringLiteral("query"), QStringLiteral("save_as_single_body")}, {QStringLiteral("occurrence"), occurrence}});
  } catch (const std::exception& e) {
    plan.insert(QStringLiteral("blocked"), errorText(e));
  }
  // The root goes by the design's file name where it has one.
  const QString shown = occurrence.isEmpty() && !m_filePath.isEmpty()
                            ? QFileInfo(m_filePath).completeBaseName()
                            : plan.value(QStringLiteral("name")).toString(name);
  const QString blocked = plan.value(QStringLiteral("blocked")).toString();
  if (!blocked.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Save as Single Body blocked: %1").arg(logname::text(blocked));
    sheetWarning(this, title, tr("Nothing was saved: %1").arg(blocked));
    return;
  }
  const int solids = plan.value(QStringLiteral("solids")).toInt();
  const int leftOut =
      plan.value(QStringLiteral("surfaces")).toInt() + plan.value(QStringLiteral("meshes")).toInt();
  qDebug().noquote() << QStringLiteral("Save as Single Body of %1: %2 solid(s), %3 left out")
                            .arg(occurrence.isEmpty() ? QStringLiteral("the root") : occurrence)
                            .arg(solids)
                            .arg(leftOut);

  const QString folder =
      m_filePath.isEmpty() ? dialogFolder(DialogGroup::Open) : documentFolder();
  QString path = dialogSaveFileName(this, tr("Save Single Body Design"),
                                    QDir(folder).filePath(tr("%1 Single Body").arg(shown) + QStringLiteral(".mitcad")),
                                    tr("MitCad designs (*.mitcad)"));
  if (path.isEmpty()) {
    qDebug().noquote() << "Save as Single Body cancelled";
    return;
  }
  if (QFileInfo(path).suffix().isEmpty()) {
    path += QStringLiteral(".mitcad");
  }
  rememberDialogFolder(DialogGroup::Open, path);
  const QString absolute = QFileInfo(path).absoluteFilePath();
  // Not over the design's own file or a file it links, however the path is
  // spelled (as Save Component as Design, mitcad#1148).
  const QString base = documentFolder();
  const QStringList linked = linkedFiles(queryObject({{QStringLiteral("query"), QStringLiteral("components")}}), base);
  SaveComponentClash clash = saveComponentClash(absolute, editedDesignFile(), linked);
  if (clash == SaveComponentClash::None && m_inPlaceHolder) {
    clash = saveComponentClash(absolute, m_filePath, {}); // nor over the assembly around it
  }
  if (clash != SaveComponentClash::None) {
    const bool own = clash == SaveComponentClash::Design;
    qDebug().noquote() << QStringLiteral("Save as Single Body refused: %1 is %2")
                              .arg(absolute, own ? QStringLiteral("this design's own file")
                                                 : QStringLiteral("a linked component's file"));
    sheetWarning(this, title,
                 own ? tr("Could not save over this design's own file: choose another file.")
                     : tr("Could not save over a file that a component of this design is linked from: "
                          "choose another file."));
    return;
  }
  // In a project with version history the new file is recorded as a
  // version, after a sync moving the project's branch, as Save does.
  const std::optional<rust::Box<Project>> project = versionedProject(absolute);
  if (project) {
    m_remote->waitForBranch();
  }
  const QString over = cloudContentBefore(absolute);
  // The design does not change: no refresh of the scene.
  QJsonObject result;
  if (!runCommand({{QStringLiteral("cmd"), QStringLiteral("save_as_single_body")},
                   {QStringLiteral("occurrence"), occurrence},
                   {QStringLiteral("path"), absolute},
                   {QStringLiteral("name"), shown}},
                  &result)) {
    sheetCritical(this, title,
                  tr("Could not save %1 as a single body:\n%2").arg(QDir::toNativeSeparators(absolute), m_lastError));
    return;
  }
  {
    // The file may have been another design's until now (mitcad#7912).
    QSettings settings;
    initial_folder::forget(settings, absolute);
  }
  qInfo().noquote() << QStringLiteral("Saved %1 as a single body: %2, %3 solid(s)")
                           .arg(logname::component(shown), absolute)
                           .arg(result.value(QStringLiteral("solids")).toInt());
  QString status = tr("Saved %1 as one body in %2.").arg(shown, QDir::toNativeSeparators(absolute));
  bool problem = false;
  if (leftOut > 0) {
    status += QLatin1Char(' ') +
              tr("%n surface or mesh body(s) left out: only solid bodies go into the single body.", nullptr, leftOut);
    problem = true;
  }
  for (const QString& wing : leftOutWings(result.value(QStringLiteral("left_out")).toArray())) {
    qInfo().noquote() << QStringLiteral("Save as Single Body: %1").arg(wing);
    status += QLatin1Char(' ') + wing; // mitcad#7196
    problem = true;
  }
  if (project) {
    if (const std::optional<QString> author = versionAuthor(**project)) {
      const VersionRecord record = recordVersion(**project, absolute, QStringList{absolute},
                                                 QStringLiteral("Save %1 as a single body").arg(shown), *author);
      if (record.problem) {
        status = record.status;
        problem = true;
      }
    }
  }
  if (problem) {
    showWarning(status);
  } else {
    showHint(status);
  }
  if (!project) {
    uploadWrittenDesign(absolute, over); // as Save Component as Design's file
  }
}

} // namespace mitcad
