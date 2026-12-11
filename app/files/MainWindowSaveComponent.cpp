// SPDX-License-Identifier: MIT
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
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../projects/ProjectPicker.hpp"
#include "RemoteController.hpp"
#include "SaveComponentTarget.hpp"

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
                            .arg(name, references.isEmpty() ? QStringLiteral("none")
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
// is what its links are followed in).
std::optional<OutsideSaveChoice> askOutsideSave(QWidget* parent, const QString& file, bool inProject) {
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
  QMessageBox box(QMessageBox::Warning, QObject::tr("Save Component as Design"), text, QMessageBox::Cancel, parent);
  box.setObjectName(QStringLiteral("saveComponentOutsideLink"));
  box.setInformativeText(more);
  QPushButton* into = box.addButton(QObject::tr("Save into the Project and &Link"), QMessageBox::AcceptRole);
  into->setToolTip(QObject::tr("The file in the project is linked and followed when the design opens"));
  QPushButton* there = box.addButton(QObject::tr("Save &There and Link"), QMessageBox::AcceptRole);
  there->setToolTip(QObject::tr("The link is not followed: the component keeps the bodies saved with this design"));
  box.setDefaultButton(into);
  QString intoLabel = into->text();
  QString thereLabel = there->text();
  intoLabel.remove(QLatin1Char('&'));
  thereLabel.remove(QLatin1Char('&'));
  qDebug().noquote() << QStringLiteral("Save Component as Design outside the project: %1 (%2); choices %3 | %4 | "
                                       "Cancel")
                            .arg(name, inProject ? QStringLiteral("project") : QStringLiteral("folder"), intoLabel,
                                 thereLabel);
  qDebug().noquote() << QStringLiteral("Save Component as Design outside the project text: %1 %2").arg(text, more);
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
  qDebug().noquote() << QStringLiteral("Save Component as Design outside the project: %1").arg(how);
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
    qInfo().noquote() << QStringLiteral("Save Component as Design refused: %1").arg(modelText(error));
    sheetWarning(this, tr("Save Component as Design"),
                 tr("Could not save the component as a design: it is no longer in the design."));
    return;
  }
  const QString shown = listed.value(QStringLiteral("name")).toString(name);
  const QString blocked = listed.value(QStringLiteral("blocked")).toString();
  if (listed.isEmpty() || !blocked.isEmpty()) {
    const QString why = blocked.isEmpty() ? m_lastError : blocked;
    qDebug().noquote() << QStringLiteral("Save Component as Design blocked: %1").arg(why);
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

  // The file, as Save As asks for it: the project picker in a project with
  // versions, else the file dialog in the design's folder.
  QString path;
  bool picked = false;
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
      qDebug().noquote() << "Save Component as Design cancelled";
      return;
    }
    if (!chosen->other) {
      path = chosen->path;
      picked = true;
    }
  }
  if (path.isEmpty()) {
    const QString folder =
        m_filePath.isEmpty() ? dialogFolder(DialogGroup::Open) : QFileInfo(m_filePath).absolutePath();
    path = dialogSaveFileName(this, tr("Save Design File"),
                              QDir(folder).filePath(shown + QStringLiteral(".mitcad")),
                              tr("MitCad designs (*.mitcad)"));
    if (path.isEmpty()) {
      qDebug().noquote() << "Save Component as Design cancelled";
      return;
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
  if (*replace && !base.isEmpty()) {
    QJsonObject check;
    try {
      check = queryObject({{QStringLiteral("query"), QStringLiteral("link_check")},
                           {QStringLiteral("path"), absolute},
                           {QStringLiteral("base"), base}});
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Save Component as Design: the link not checked: %1").arg(errorText(e));
    }
    const QString folder = check.value(QStringLiteral("folder")).toString();
    if (check.value(QStringLiteral("followed")) == QJsonValue(false) && !folder.isEmpty()) {
      const QString root = QFileInfo(folder).absolutePath();
      const bool inProject = QFileInfo::exists(QDir(root).filePath(QStringLiteral(".mitcad/project.json")));
      const std::optional<OutsideSaveChoice> choice = askOutsideSave(this, absolute, inProject);
      if (!choice) {
        qDebug().noquote() << "Save Component as Design cancelled";
        return;
      }
      if (*choice == OutsideSaveChoice::IntoProject) {
        // The folder is made when the first file goes into it; a name
        // taken there is not written over.
        if (!QDir().mkpath(folder)) {
          qWarning().noquote() << QStringLiteral("Save Component as Design: could not make %1").arg(folder);
        }
        absolute = freeFileIn(folder, QFileInfo(absolute).fileName());
        const QString savedInto = QDir(root).relativeFilePath(absolute);
        qInfo().noquote() << QStringLiteral("Save Component as Design: saving into the project as %1").arg(savedInto);
      }
    }
  }
  // Not over the design's own file or a file it links, however the path is
  // spelled (mitcad#1148): a name that differs only in case on a disk that
  // ignores it, a path through a link or with "..".
  const QStringList linked = linkedFiles(queryObject({{QStringLiteral("query"), QStringLiteral("components")}}), base);
  const SaveComponentClash clash = saveComponentClash(absolute, m_filePath, linked);
  if (clash != SaveComponentClash::None) {
    const bool own = clash == SaveComponentClash::Design;
    qDebug().noquote() << QStringLiteral("Save Component as Design refused: %1 is %2")
                              .arg(absolute, own ? QStringLiteral("this design's own file")
                                                 : QStringLiteral("a linked component's file"));
    sheetWarning(this, tr("Save Component as Design"),
                 own ? tr("Could not save %1 over this design's own file: choose another file.").arg(shown)
                     : tr("Could not save %1 over %2, which a component of this design is linked from: "
                          "choose another file.")
                           .arg(shown, QDir::toNativeSeparators(absolute)));
    return;
  }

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
  // Through runModelCommand, which refreshes the scene, the browser and
  // the timeline afterwards: a replaced component is linked from now on.
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    sheetCritical(this, tr("Save Component as Design"),
                  tr("Could not save %1 as %2:\n%3").arg(shown, QDir::toNativeSeparators(absolute), m_lastError));
    return;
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
    qDebug().noquote() << QStringLiteral("Save as Single Body blocked: %1").arg(blocked);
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
      m_filePath.isEmpty() ? dialogFolder(DialogGroup::Open) : QFileInfo(m_filePath).absolutePath();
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
  const SaveComponentClash clash = saveComponentClash(absolute, m_filePath, linked);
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
  qInfo().noquote() << QStringLiteral("Saved %1 as a single body: %2, %3 solid(s)")
                           .arg(shown, absolute)
                           .arg(result.value(QStringLiteral("solids")).toInt());
  QString status = tr("Saved %1 as one body in %2.").arg(shown, QDir::toNativeSeparators(absolute));
  bool problem = false;
  if (leftOut > 0) {
    status += QLatin1Char(' ') +
              tr("%n surface or mesh body(s) left out: only solid bodies go into the single body.", nullptr, leftOut);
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
}

} // namespace mitcad
