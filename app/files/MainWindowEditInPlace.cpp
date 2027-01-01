// SPDX-License-Identifier: MIT
// Edit in Place (mitcad#2321, GitHub mitcad/Mitcad#598; app/COMMANDS.md
// "Linked designs"): a linked component edited inside the assembly that
// holds it, the changes going to the linked design's own file.
//
// The window takes the linked design's own document: the one its tab has
// (lent while the mode lasts, so that one file is never edited in two
// documents; the tab shows the design as it was and takes nothing in) or
// the file read without a tab. The holder's document waits meanwhile
// (m_inPlaceHolder). The model shows the holder's other bodies around the
// design in a read-only component of its own (begin_edit_in_place), so the
// timeline, the browser, the commands, Undo and Redo are the design's and
// the assembly is drawn, picked and measured; what a command picks on it is
// frozen where it is now, said in the message band (`in_place_notices`).
// A component inside a design linked with its components (a sub-assembly,
// mitcad#3657) is edited the same way: the linked design's file, with that
// component active and the assembly around the linked design shown. One the
// linked design links in turn is edited in the file it is linked from
// (mitcad#7205, owningDesignFile).
// Finish resolves pending source edits before restoring the holder. Only
// an explicit source save writes the source. A lock handover may keep a
// pending edit for recovery without changing the holder.
#include "../MainWindow.hpp"

#include <algorithm>
#include <cstdint>
#include <exception>
#include <initializer_list>
#include <optional>
#include <utility>

#include <QAction>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QList>
#include <QMessageBox>
#include <QMetaObject>
#include <QPoint>
#include <QPointer>
#include <QPushButton>
#include <QSaveFile>
#include <QScopedValueRollback>
#include <QStringList>
#include <QToolButton>
#include <QtLogging>

#include "../WindowManager.hpp"
#include "../cloud/CloudController.hpp"
#include "../drawings/DrawingWorkspace.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/SavedState.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Json.hpp"
#include "../framework/MessageBand.hpp"
#include "../framework/OpeningDesign.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/ResultCache.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/TitleBar.hpp"
#include "Autosave.hpp"
#include "DesignFileWatch.hpp"
#include "DiskChange.hpp"
#include "LinkLines.hpp"
#include "LinkedFiles.hpp"
#include "LockController.hpp"
#include "RemoteController.hpp"
#include "VersionDialogs.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

QString fileNameOf(const QString& path) { return QFileInfo(path).fileName(); }

// The document's `modified`, read on the UI thread while it is idle.
bool documentModified(const Document& document) {
  const QByteArray query = compactJson({{QStringLiteral("query"), QStringLiteral("document")}});
  return parseObject(document.query(rustStr(query))).value(QStringLiteral("modified")).toBool();
}

// Whether somebody changed it, beyond the names its opening took from
// linked designs (mitcad#7823).
bool documentEdited(const Document& document) {
  const QByteArray query = compactJson({{QStringLiteral("query"), QStringLiteral("document")}});
  return editedByUser(parseObject(document.query(rustStr(query))));
}

// The file's content (fileDigest); empty when it cannot be read.
QString contentDigest(const QString& path) { return digestOfFile(path).value_or(QString()); }

// Every widget under `parent` disabled but those `kept` and the ones that
// hold them, whose children are gone through the same way; each one
// disabled here (not one disabled already) added to `disabled`
// (mitcad#3411: a lent design's window).
void disableAllBut(QWidget* parent, const QList<QWidget*>& kept, QList<QPointer<QWidget>>& disabled) {
  const QObjectList children = parent->children();
  for (QObject* child : children) {
    auto* widget = qobject_cast<QWidget*>(child);
    if (widget == nullptr || kept.contains(widget)) {
      continue;
    }
    const bool holdsKept =
        std::any_of(kept.cbegin(), kept.cend(), [widget](const QWidget* keep) { return widget->isAncestorOf(keep); });
    if (holdsKept) {
      disableAllBut(widget, kept, disabled);
    } else if (!widget->testAttribute(Qt::WA_Disabled)) {
      widget->setEnabled(false);
      disabled.append(widget);
    }
  }
}

} // namespace

void MainWindow::registerEditInPlaceCommands() {
  CommandDef finish;
  finish.id = QStringLiteral("assemble.finish_edit_in_place");
  finish.name = tr("Finish Edit in Place");
  finish.icon = QStringLiteral("finish-sketch");
  finish.kind = CommandDef::Kind::Action;
  finish.mode = CommandDef::Mode::Model;
  finish.tooltip = tr("Returns to the assembly, which takes the linked design's changes");
  finish.run = [this] { finishEditInPlace(); };
  finish.enabled = [this] { return m_inPlaceHolder.has_value(); };
  m_registry->add(finish);
  // Update Assembly Projections (mitcad#3496): projections made with Link
  // to Assembly while editing in place, brought up to date from their
  // assemblies' files, as Update Link reads a linked design's file.
  CommandDef update;
  update.id = QStringLiteral("assemble.update_assembly_projections");
  update.name = tr("Update Assembly Projections");
  update.icon = QStringLiteral("update");
  update.kind = CommandDef::Kind::Action;
  update.mode = CommandDef::Mode::Model;
  update.tooltip = tr("Moves projections linked to an assembly to where their sources are now");
  update.keywords = {QStringLiteral("adaptive"), QStringLiteral("refresh"), QStringLiteral("projection"),
                     QStringLiteral("repair")};
  update.run = [this] { updateAssemblyProjections(); };
  m_registry->add(update);
}

QWidget* MainWindow::createFinishInPlaceButton() {
  // The standard labeled button (docs/ui-conventions.md, "The toolbar
  // panel": Finish Edit in Place), the command's own action: its name, icon
  // and tooltip, enabled while it is.
  auto* button = new CapsuleButton(tr("Finish Edit in Place"));
  button->setObjectName(QStringLiteral("finishEditInPlace"));
  if (QAction* action = m_registry->action(QStringLiteral("assemble.finish_edit_in_place"))) {
    button->setDefaultAction(action);
  }
  button->setFocusPolicy(Qt::NoFocus);
  button->hide();
  m_finishInPlaceButton = button;
  new PlaceWatcher(button, [this] { logFinishInPlaceButton(); });
  return button;
}

void MainWindow::updateFinishInPlaceButton() {
  if (m_finishInPlaceButton == nullptr) {
    return;
  }
  const bool editing = m_inPlaceHolder.has_value();
  if (m_finishInPlaceButton->isHidden() == editing) {
    m_finishInPlaceButton->setVisible(editing);
    TestSync::singleShot(0, this, [this] { logFinishInPlaceButton(); });
  }
}

void MainWindow::logFinishInPlaceButton() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (m_finishInPlaceButton == nullptr) {
    return;
  }
  QString line = QStringLiteral("Toolbar Finish Edit in Place hidden");
  if (m_finishInPlaceButton->isVisible()) {
    const QPoint at = GlassCard::mapToHost(m_finishInPlaceButton, m_finishInPlaceButton->rect().center());
    line = QStringLiteral("Toolbar Finish Edit in Place shown at %1,%2").arg(at.x()).arg(at.y());
  }
  if (line != m_loggedFinishInPlace) {
    // Said once the button was there (not at the window's start).
    if (!m_loggedFinishInPlace.isEmpty() || m_finishInPlaceButton->isVisible()) {
      qDebug().noquote() << line;
    }
    m_loggedFinishInPlace = line;
  }
}

bool MainWindow::hasAssemblyProjections() {
  try {
    return !query({{QStringLiteral("query"), QStringLiteral("assembly_projections")}})
                .toObject()
                .value(QStringLiteral("assemblies"))
                .toArray()
                .isEmpty();
  } catch (const std::exception&) {
    return false;
  }
}

void MainWindow::updateAssemblyProjections() {
  if (!canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  // The design's own file: the linked design's while it is edited in place.
  const QString design = m_inPlaceHolder ? m_inPlaceFile : m_filePath;
  if (design.isEmpty()) {
    showWarning(tr("Save the design first: the assemblies of its projections are found from its folder."));
    return;
  }
  const QString base = QFileInfo(design).absolutePath();
  QJsonArray assemblies;
  try {
    assemblies = query({{QStringLiteral("query"), QStringLiteral("assembly_projections")},
                        {QStringLiteral("base"), base},
                        {QStringLiteral("design"), QFileInfo(design).absoluteFilePath()}})
                     .toObject()
                     .value(QStringLiteral("assemblies"))
                     .toArray();
  } catch (const std::exception& e) {
    showError(errorText(e));
    return;
  }
  if (assemblies.isEmpty()) {
    showHint(tr("This design has no projections linked to an assembly."));
    return;
  }
  QStringList lines;
  bool problem = false;
  for (const QJsonValue& value : std::as_const(assemblies)) {
    const QJsonObject list = value.toObject();
    const QString assembly = list.value(QStringLiteral("assembly")).toString();
    QString file = list.value(QStringLiteral("file")).toString();
    const bool repair = file.isEmpty();
    if (repair) {
      // A moved or missing assembly: repaired only with a file the user
      // chooses; the projections keep their last geometry meanwhile.
      const QString why = list.value(QStringLiteral("problem")).toString();
      const QMessageBox::StandardButton choice =
          sheetQuestion(this, tr("Repair Assembly Projections"),
                        tr("The assembly %1 cannot be read: %2\n\nChoose its file to repair the projections?")
                            .arg(fileNameOf(assembly), why));
      if (choice != QMessageBox::Yes) {
        lines << tr("Projections linked to %1 keep their last geometry.").arg(fileNameOf(assembly));
        problem = true;
        continue;
      }
      file = dialogOpenFileName(this, tr("Choose the Assembly"), base, tr("MitCad designs (*.mitcad)"));
      if (file.isEmpty()) {
        lines << tr("Projections linked to %1 keep their last geometry.").arg(fileNameOf(assembly));
        problem = true;
        continue;
      }
      file = QFileInfo(file).absoluteFilePath();
    }
    // The assembly's document: the holder's own while editing in place,
    // else its file read without a tab.
    QJsonObject sources;
    QString failure;
    const QByteArray request =
        compactJson({{QStringLiteral("query"), QStringLiteral("assembly_projection_sources")},
                     {QStringLiteral("requests"), list.value(QStringLiteral("requests"))},
                     {QStringLiteral("check_names"), repair}});
    try {
      if (m_inPlaceHolder && sameFile(m_filePath, file)) {
        sources = parseObject((*m_inPlaceHolder)->query(rustStr(request)));
      } else {
        QFile read(file);
        if (!read.open(QIODevice::ReadOnly)) {
          failure = read.errorString();
        } else {
          const QByteArray json = read.readAll();
          const QByteArray location = file.toUtf8();
          const QByteArray recompute = compactJson({{QStringLiteral("cmd"), QStringLiteral("recompute")}});
          const bool done =
              runJob(tr("Update Assembly Projections"), tr("Reading %1").arg(fileNameOf(file)), [&](ModelJob& job) {
                const OpeningDesign opening; // the memory guard's words (mitcad#7468)
                rust::Box<Document> holder = load_document_at(rustStr(json), rustStr(location));
                const AttachedJob attached(*holder, job);
                holder->command(rustStr(recompute));
                sources = parseObject(holder->query(rustStr(request)));
              });
          if (!done) {
            failure = tr("reading it was canceled");
          }
        }
      }
    } catch (const std::exception& e) {
      failure = errorText(e);
    }
    if (!failure.isEmpty() || !sources.contains(QStringLiteral("sources"))) {
      lines << tr("%1 could not be read: %2").arg(fileNameOf(file), failure);
      problem = true;
      continue;
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("update_assembly_projections")},
                        {QStringLiteral("assembly"), assembly},
                        {QStringLiteral("file"), file},
                        {QStringLiteral("repair"), repair},
                        {QStringLiteral("sources"), sources.value(QStringLiteral("sources"))},
                        {QStringLiteral("base"), base}};
    QJsonObject result;
    if (!runModelCommand(command, &result)) {
      problem = true;
      continue; // the model's refusal is shown
    }
    for (const QJsonValue& line : result.value(QStringLiteral("messages")).toArray()) {
      lines << line.toString();
    }
    // Projections that kept their last geometry, each said in a line.
    problem = problem || result.value(QStringLiteral("kept")).toInt() > 0;
    qInfo().noquote() << QStringLiteral("Update Assembly Projections from %1: %2 sketches updated%3")
                             .arg(logname::file(fileNameOf(file)))
                             .arg(result.value(QStringLiteral("updated")).toArray().size())
                             .arg(repair ? QStringLiteral(", repaired") : QString());
  }
  if (!lines.isEmpty()) {
    showStatus(lines.join(QStringLiteral("; ")), problem ? NoticeLevel::Warning : NoticeLevel::Information);
  }
}

QString MainWindow::owningDesignFile(const QString& component, const QString& link, bool open) {
  // (Taken before the job, whose wait may close the menu or notice that
  // `component` is kept in.)
  const QString name = m_snapshot.componentName(component);
  const QString logged = logname::component(component);
  const QByteArray request = compactJson({{QStringLiteral("component"), component},
                                          {QStringLiteral("base"), QFileInfo(editedDesignFile()).absolutePath()},
                                          {QStringLiteral("open"), open}});
  QJsonObject target;
  bool done = false;
  try {
    done = runJob(open ? tr("Open Linked Design") : tr("Edit in Place"), tr("Reading %1").arg(fileNameOf(link)),
                  [&](ModelJob&) { target = parseObject(in_place_target(*m_document, rustStr(request))); });
  } catch (const std::exception& e) {
    showError(open ? tr("Could not open %1: %2").arg(name, errorText(e))
                   : tr("%1 cannot be edited in place: %2").arg(name, errorText(e)));
    return QString();
  }
  if (!done) {
    return QString();
  }
  const QString file = QDir::cleanPath(QDir::fromNativeSeparators(target.value(QStringLiteral("file")).toString()));
  const qsizetype through = target.value(QStringLiteral("through")).toArray().size();
  qInfo().noquote() << QStringLiteral("Linked design of %1: %2, linked designs between: %3")
                           .arg(logged, logname::file(fileNameOf(file)))
                           .arg(through);
  return file;
}

void MainWindow::editInPlace(const QString& component) {
  if (m_inPlaceHolder) {
    editNextInPlace(component);
    return;
  }
  if (!canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  if (m_filePath.isEmpty()) {
    showWarning(tr("Save the design first: its links are followed from its folder."));
    return;
  }
  QString link;
  QString name;
  bool inside = false;
  for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
    if (c.uid == component && c.linked && !c.library) {
      link = c.link;
      name = m_snapshot.componentName(component);
    }
    // A component inside a design linked with its components (mitcad#3657):
    // that design's file, edited with this component active, or the file
    // that design links it from (mitcad#7205).
    const DocumentSnapshot::Component* holder = c.linkedIn.isEmpty() ? nullptr : m_snapshot.component(c.linkedIn);
    if (c.uid == component && holder != nullptr && holder->linked && !holder->library) {
      link = holder->link;
      name = m_snapshot.componentName(component);
      inside = true;
    }
  }
  if (link.isEmpty()) {
    showError(tr("%1 is not a linked design.").arg(m_snapshot.componentName(component)));
    return;
  }
  QString file = QFileInfo(linkedFilePath(m_filePath, link)).absoluteFilePath();
  if (inside && QFileInfo::exists(file)) {
    file = owningDesignFile(component, link, false);
    if (file.isEmpty()) {
      return; // said why
    }
  }
  if (file.isEmpty() || !QFileInfo::exists(file)) {
    showFileStatus(tr("%1 is not there (%2).").arg(fileNameOf(file), QDir::toNativeSeparators(file)),
                   NoticeLevel::Warning, {file});
    return;
  }
  if (!QFileInfo(file).isWritable()) {
    showFileStatus(tr("%1 is read-only. Open the linked design to view it.").arg(fileNameOf(file)),
                   NoticeLevel::Error, {file});
    return;
  }
  // The linked design takes this one's place in the window (mitcad#6418).
  if (!mayDropTitleBlock()) {
    return;
  }
  // The design's own document: its tab's, lent while the mode lasts, else
  // the file read without a tab.
  QPointer<MainWindow> tab = m_windowManager != nullptr ? m_windowManager->findByPath(file) : nullptr;
  if (tab == this) {
    tab = nullptr;
  }
  std::optional<rust::Box<Document>> linked;
  QByteArray json;
  // Unsaved edits made in place before: the same design again, or written
  // before another is edited.
  bool fromKept = false;
  if (m_inPlaceKept && !tab && sameFile(m_inPlaceKeptFile, file)) {
    linked.emplace(std::move(*m_inPlaceKept));
    m_inPlaceKept.reset();
    fromKept = true;
  } else if (m_inPlaceKept && !settleInPlaceEdits()) {
    return;
  }
  // The project's edit lock (mitcad#2389), as opening the design in a tab of
  // its own takes it: a tab holds it already (or is read-only, refused
  // below); without one it is taken now and held until the mode ends. A
  // design someone else edits is not edited in place.
  if (!tab && m_locks != nullptr) {
    const LockController::WriteLock lock = m_locks->holdLock(file);
    if (!lock.allowed) {
      if (fromKept && linked) {
        m_inPlaceKept.emplace(std::move(*linked)); // its unsaved edits stay
      }
      if (lock.refusal.isEmpty()) {
        showHint(tr("Edit in Place canceled."));
      } else {
        showError(lock.refusal);
      }
      return;
    }
    // Brought up to date as its own tab brings it when it takes the lock
    // (mitcad#2397): a newer version on the remote is synced in before the
    // file is read, or the mode does not start when that needs a choice.
    if (lock.taken && m_remote != nullptr) {
      const RemoteController::UpToDate update = m_remote->bringUpToDate(file, lock.newer, fromKept);
      if (!update.allowed) {
        m_locks->releaseHeld(file);
        if (fromKept && linked) {
          m_inPlaceKept.emplace(std::move(*linked)); // its unsaved edits stay
        }
        if (update.refusal.isEmpty()) {
          showHint(tr("Edit in Place canceled."));
        } else {
          showError(update.refusal);
        }
        return;
      }
    }
  }
  // In a MitCad Cloud project the service's edit lock, held the same way,
  // and the user's right to change the design (mitcad#6900). A design that
  // is not reached there is edited as it opens then.
  if (!tab) {
    const CloudController::WriteLock lock = m_cloud->holdLock(file, CloudController::LockUse::EditInPlace);
    if (!lock.allowed) {
      releaseInPlaceLock(file);
      if (fromKept && linked) {
        m_inPlaceKept.emplace(std::move(*linked)); // its unsaved edits stay
      }
      if (lock.refusal.isEmpty()) {
        showHint(tr("Edit in Place canceled."));
      } else {
        showError(lock.refusal);
      }
      return;
    }
  }
  if (linked) {
    // Taken from what the last Edit in Place left.
  } else if (tab) {
    if (!tab->documentFreeNow() || tab->m_mode != Mode::Idle || tab->m_inPlaceHolder || tab->m_inPlaceBorrower) {
      showWarning(tr("%1 is busy in its tab: finish there first.").arg(fileNameOf(file)));
      return;
    }
    if (tab->windowReadOnly()) {
      // Who edits it, as its tab says (mitcad#2389).
      const QString reason = tab->readOnlyReason();
      qInfo().noquote() << QStringLiteral("Edit in Place: %1 is read-only in its tab: not started")
                               .arg(logname::file(fileNameOf(file)));
      showWarning(reason.isEmpty() ? tr("%1 is open read-only: it cannot be edited in place.").arg(fileNameOf(file))
                                   : tr("%1 It cannot be edited in place.").arg(reason));
      return;
    }
    // The tab keeps a copy it does not compute or show until Finish.
    const rust::String text = tab->m_document->to_json();
    linked.emplace(load_document(text));
    std::swap(*linked, tab->m_document);
    tab->lendForInPlace(this);
  } else {
    QFile read(file);
    if (!read.open(QIODevice::ReadOnly)) {
      releaseInPlaceLock(file);
      showFileStatus(tr("Could not open %1: %2").arg(fileNameOf(file), read.errorString()), NoticeLevel::Error,
                     {file});
      return;
    }
    json = read.readAll();
  }
  const QByteArray location = file.toUtf8();
  const QByteArray links = compactJson({{QStringLiteral("cmd"), QStringLiteral("update_links")},
                                        {QStringLiteral("base"), QFileInfo(file).absolutePath()}});
  const QByteArray recompute = compactJson({{QStringLiteral("cmd"), QStringLiteral("recompute")}});
  // The holder's file: projections made with Link to Assembly record it
  // (mitcad#3496).
  const QByteArray request =
      compactJson({{QStringLiteral("component"), component},
                   {QStringLiteral("holder"), documentName()},
                   {QStringLiteral("path"), QFileInfo(m_filePath).absoluteFilePath()}});
  QJsonObject begun;
  QJsonObject followed; // what following the links of a file read here did
  QString failure;
  bool done = false;
  try {
    done = runJob(tr("Edit in Place"), tr("Reading %1").arg(fileNameOf(file)), [&](ModelJob& job) {
      if (!linked) {
        const OpeningDesign opening; // the memory guard's words (mitcad#7468)
        rust::Box<Document> document = load_document_at(rustStr(json), rustStr(location));
        useResultStore(*document, fileNameOf(file));
        {
          const AttachedJob attached(*document, job);
          followed = parseObject(document->command(rustStr(links)));
          reportLinkedDesigns(followed, fileNameOf(file));
          document->command(rustStr(recompute));
        }
        // As read: its design file's (P8), but for names that went for
        // those of its own linked designs (mitcad#7823); not marked
        // (logged, mitcad#4281), it shows as changed.
        markOpenedState(*document, followed, fileNameOf(file));
        linked.emplace(std::move(document));
      }
      job.setStage(tr("Showing the assembly around %1").arg(name));
      const AttachedJob attached(**linked, job);
      begun = parseObject(begin_edit_in_place(**linked, *m_document, rustStr(request)));
      (*linked)->keep_flat_patterns(); // for its first refresh here (mitcad#6624)
    });
  } catch (const std::exception& e) {
    failure = errorText(e);
  }
  if (!done || !failure.isEmpty()) {
    if (tab && linked) {
      tab->returnFromInPlace(std::move(*linked));
    } else if (fromKept && linked) {
      m_inPlaceKept.emplace(std::move(*linked)); // its unsaved edits stay
    }
    if (!tab) {
      releaseInPlaceLock(file); // the mode did not start
    }
    if (!failure.isEmpty()) {
      showError(tr("%1 cannot be edited in place: %2").arg(name, failure));
    }
    return;
  }
  const std::optional<SourceSaveBase> base =
      fromKept ? std::optional<SourceSaveBase>(m_inPlaceKeptBase) : sourceSaveBase(file);
  const QString readDigest = tab ? tab->m_autosave->baseDigest() : fromKept ? QString() : fileDigest(json);
  if (!base || (!readDigest.isEmpty() && base->digest != readDigest)) {
    if (base) {
      showError(tr("%1 changed while it was being opened. Open the linked design again.").arg(fileNameOf(file)));
    }
    const QByteArray rollback = compactJson({{QStringLiteral("component"), component},
                                             {QStringLiteral("discard"), true}});
    try {
      finish_edit_in_place(*m_document, **linked, rustStr(rollback));
    } catch (const std::exception& e) {
      showError(errorText(e));
    }
    if (tab) {
      tab->returnFromInPlace(std::move(*linked));
    } else {
      releaseInPlaceLock(file);
    }
    return;
  }
  // The window's document is the design's now; the holder's waits, and its
  // components' own opacities with it (mitcad#8085).
  m_inPlaceOpacities = m_viewer->inactiveOpacity().individuals();
  resetCommandState();
  std::swap(m_document, *linked);
  m_inPlaceHolder.emplace(std::move(*linked));
  m_inPlaceComponent = component;
  m_inPlaceName = name;
  m_inPlaceFile = file;
  m_inPlaceTab = tab;
  m_inPlaceBase = *base;
  if (!fromKept) {
    m_sourceAutosave->saved({base->digest, {}});
  }
  // Drawn faded from the first refresh on (mitcad#2353).
  m_inPlaceOccurrence = begun.value(QStringLiteral("occurrence")).toString();
  m_measureHistory.clear();
  m_selection.clear();
  refreshScene();
  m_viewer->fitAll();
  updateWindowTitle();
  updateActions();
  qInfo().noquote() << QStringLiteral("Edit in Place %1: %2 %3, %4 bodies of the assembly")
                           .arg(logname::component(component), logname::file(fileNameOf(file)),
                                tab ? QStringLiteral("from its tab")
                                                                 : QStringLiteral("read"))
                           .arg(begun.value(QStringLiteral("bodies")).toArray().size());
  // Why it is modified before any edit (mitcad#7823): the names taken, in
  // the log and the message history; the band keeps Finish.
  if (!followed.value(QStringLiteral("names_replaced")).toArray().isEmpty()) {
    const QJsonArray messages = followed.value(QStringLiteral("messages")).toArray();
    for (const QJsonValue& message : messages) {
      qInfo().noquote() << logname::text(agentText(message.toString()));
    }
    for (const LinkLine& line : linkLines(messages)) {
      if (line.level == NoticeLevel::Information) {
        showStatus(line.text, line.level);
      }
    }
  }
  showActionStatus(tr("Editing shared source %1. Saving it affects other assemblies that link it. "
                      "Geometry picked from this assembly is fixed at its current position, unless Project "
                      "links it with Link to Assembly.")
                       .arg(fileNameOf(file)),
                   NoticeLevel::Information, tr("Finish"), [this] { finishEditInPlace(); }, QString(),
                   tr("Finish Edit in Place"));
}

void MainWindow::editNextInPlace(const QString& component) {
  if (m_savingSource) {
    return;
  }
  if (!canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  const QString name = m_snapshot.componentName(component);
  // (Taken before the job and the question, whose waits may close the menu
  // that `component` is kept in.)
  const QString logged = logname::component(component);
  const auto linkOf = [this](const QString& uid) {
    const DocumentSnapshot::Component* c = uid.isEmpty() ? nullptr : m_snapshot.component(uid);
    return c != nullptr && c->linked && !c->library ? c->link : QString();
  };
  const DocumentSnapshot::Component* picked = m_snapshot.component(component);
  const QString around = picked != nullptr ? linkOf(picked->linkedIn) : QString();
  const QString link = around.isEmpty() ? linkOf(component) : around;
  if (link.isEmpty()) {
    showError(tr("%1 is not a linked design.").arg(name));
    return;
  }
  // What can be refused before the current edit ends is.
  QString file = linkedFilePath(editedDesignFile(), link);
  if (!around.isEmpty() && QFileInfo::exists(file)) {
    file = owningDesignFile(component, link, false);
    if (file.isEmpty()) {
      return; // said why
    }
  }
  if (file.isEmpty() || !QFileInfo::exists(file)) {
    showFileStatus(tr("%1 is not there (%2).").arg(fileNameOf(file), QDir::toNativeSeparators(file)),
                   NoticeLevel::Warning, {file});
    return;
  }
  if (!QFileInfo(file).isWritable()) {
    showFileStatus(tr("%1 is read-only. Open the linked design to view it.").arg(fileNameOf(file)),
                   NoticeLevel::Error, {file});
    return;
  }
  bool modified = false;
  try {
    modified = documentModified(idleDocument());
  } catch (const std::exception& e) {
    showError(errorText(e));
    return;
  }
  const QString current = fileNameOf(m_inPlaceFile);
  QMessageBox box(QMessageBox::Question, tr("Edit in Place"),
                  tr("Finish Edit in Place of %1 and edit %2 in place?").arg(m_inPlaceName, name),
                  QMessageBox::Ok | QMessageBox::Cancel, this);
  if (modified) {
    box.setInformativeText(tr("The pending changes to %1 are saved first. Saving the shared source affects other "
                              "assemblies that link it.")
                               .arg(current));
  }
  box.setDefaultButton(QMessageBox::Cancel);
  box.setEscapeButton(QMessageBox::Cancel);
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() != box.button(QMessageBox::Ok)) {
    qInfo().noquote() << QStringLiteral("Edit in Place of %1: the current one goes on")
                             .arg(logged);
    return;
  }
  // The question's own event loop: a lock request may have ended the mode.
  if (!m_inPlaceHolder || !canChangeModel()) {
    showHint(tr("Edit in Place canceled."));
    return;
  }
  if (!mayDropTitleBlock() || (modified && !saveInPlaceDesign())) {
    return; // said why; the current edit stays
  }
  const QString edited = m_inPlaceComponent;
  if (!finishInPlace(false)) {
    return;
  }
  if (modified) {
    showSourceSaveProblem();
  }
  const QString next = holderComponentFor(edited, name, file);
  if (!next.isEmpty()) {
    editInPlace(next);
    return;
  }
  // The holder shows the design without its components.
  qInfo().noquote() << QStringLiteral("Edit in Place: the holder has no component of %1; Open Linked Design offered")
                           .arg(logname::file(fileNameOf(file)));
  showActionStatus(tr("%1 is not a component of its own in %2, so it cannot be edited in place there. Open its "
                      "linked design to edit it.")
                       .arg(name, documentName()),
                   NoticeLevel::Warning, tr("Open Linked Design"), [this, file] { openLinkedFile(file); });
}

QString MainWindow::holderComponentFor(const QString& edited, const QString& name, const QString& file) {
  // The components of the holder's linked design that was edited, or that
  // links the one edited in turn: those of the same name first.
  const DocumentSnapshot::Component* was = m_snapshot.component(edited);
  const QString outer = was != nullptr && !was->linkedIn.isEmpty() ? was->linkedIn : edited;
  QStringList inside;
  QString direct; // linked by the holder itself too
  for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
    if (c.linkedIn == outer && c.uid != outer) {
      if (c.name == name) {
        inside.prepend(c.uid);
      } else {
        inside.append(c.uid);
      }
    } else if (c.linked && !c.library && direct.isEmpty() && sameFile(linkedFilePath(m_filePath, c.link), file)) {
      direct = c.uid;
    }
  }
  if (inside.isEmpty()) {
    return direct;
  }
  const QString folder = QFileInfo(m_filePath).absolutePath();
  QString found;
  try {
    const bool done = runJob(tr("Edit in Place"), tr("Reading %1").arg(fileNameOf(file)), [&](ModelJob&) {
      for (const QString& uid : std::as_const(inside)) {
        const QByteArray request = compactJson({{QStringLiteral("component"), uid}, {QStringLiteral("base"), folder}});
        try {
          const QJsonObject target = parseObject(in_place_target(*m_document, rustStr(request)));
          if (sameFile(target.value(QStringLiteral("file")).toString(), file)) {
            found = uid;
            return;
          }
        } catch (const std::exception&) {
          // Not edited in place itself (a library part): not the one looked for.
        }
      }
    });
    if (!done) {
      return QString();
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Edit in Place: the holder's component not found: %1")
                                .arg(logname::text(errorText(e)));
  }
  return found.isEmpty() ? direct : found;
}

void MainWindow::releaseInPlaceLock(const QString& file) {
  if (m_locks != nullptr) {
    m_locks->releaseHeld(file);
  }
  m_cloud->releaseHeld(file, CloudController::LockUse::EditInPlace);
}

void MainWindow::finishEditInPlace() {
  if (!m_inPlaceHolder || m_savingSource) {
    return;
  }
  if (!canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  // This window's own design comes back in its place (mitcad#6418).
  if (!mayDropTitleBlock()) {
    return;
  }
  try {
    if (!documentModified(idleDocument())) {
      finishInPlace(false);
      return;
    }
  } catch (const std::exception& e) {
    showError(errorText(e));
    return;
  }
  const QString name = fileNameOf(m_inPlaceFile);
  QMessageBox box(QMessageBox::Question, tr("Finish Edit in Place"),
                  tr("Save the pending changes to %1?").arg(name), QMessageBox::NoButton, this);
  box.setInformativeText(tr("Saving the shared source affects other assemblies that link it."));
  QPushButton* save = box.addButton(tr("&Save Source %1").arg(name), QMessageBox::AcceptRole);
  QPushButton* discard = box.addButton(tr("&Discard"), QMessageBox::DestructiveRole);
  QPushButton* keep = box.addButton(tr("&Continue Editing"), QMessageBox::RejectRole);
  box.setDefaultButton(keep);
  box.setEscapeButton(keep);
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() == discard) {
    finishInPlace(true);
  } else if (box.clickedButton() == save && saveInPlaceDesign()) {
    finishInPlace(false);
    showSourceSaveProblem();
  }
}

bool MainWindow::finishInPlace(bool discard, bool keepPending) {
  if (!m_inPlaceHolder || m_savingSource || !canChangeModel()) {
    return false;
  }
  const QByteArray request = compactJson({{QStringLiteral("component"), m_inPlaceComponent},
                                          {QStringLiteral("base"), QFileInfo(m_filePath).absolutePath()},
                                          {QStringLiteral("discard"), discard},
                                          {QStringLiteral("keep_pending"), keepPending}});
  QJsonObject answer;
  QString failure;
  bool done = false;
  try {
    done = runJob(tr("Finish Edit in Place"), tr("Taking %1").arg(m_inPlaceName), [&](ModelJob& job) {
      const AttachedJob attached(**m_inPlaceHolder, job);
      answer = parseObject(finish_edit_in_place(**m_inPlaceHolder, *m_document, rustStr(request)));
    });
  } catch (const std::exception& e) {
    // The design leaves the mode before the holder takes it: the holder is
    // given back as it was, with why.
    failure = errorText(e);
  }
  // Canceled, or refused, before the design left the mode: it stays.
  const bool stillInPlace = !query({{QStringLiteral("query"), QStringLiteral("document")}})
                                 .toObject()
                                 .value(QStringLiteral("in_place"))
                                 .isUndefined();
  if (stillInPlace && (!done || !failure.isEmpty())) {
    if (failure.isEmpty()) {
      showHint(tr("Finish Edit in Place canceled."));
    } else {
      showError(tr("Edit in Place of %1 could not finish: %2").arg(m_inPlaceName, failure));
    }
    return false;
  }
  // The holder's document is the window's again.
  resetCommandState();
  std::swap(m_document, *m_inPlaceHolder);
  rust::Box<Document> linked = std::move(*m_inPlaceHolder);
  m_inPlaceHolder.reset();
  m_inPlaceOccurrence.clear();
  const bool unsaved = documentModified(*linked);
  const bool edited = documentEdited(*linked);
  const QPointer<MainWindow> tab = m_inPlaceTab;
  m_inPlaceTab = nullptr;
  if (tab) {
    tab->returnFromInPlace(std::move(linked));
  } else if (edited && keepPending) {
    m_inPlaceKept.emplace(std::move(linked));
    m_inPlaceKeptFile = m_inPlaceFile;
    m_inPlaceKeptBase = m_inPlaceBase;
  }
  m_inPlaceBase = {};
  if (!m_inPlaceKept) {
    m_sourceAutosave->replaced();
  }
  releaseInPlaceLock(m_inPlaceFile);
  m_measureHistory.clear();
  m_selection.clear();
  m_viewer->setIndividualOpacities(std::exchange(m_inPlaceOpacities, {}));
  refreshScene();
  m_viewer->fitAll();
  updateWindowTitle();
  updateActions();
  const QString label = answer.value(QStringLiteral("label")).toString();
  qInfo().noquote() << QStringLiteral("Finish Edit in Place %1: %2, %3; %4")
                           .arg(logname::component(m_inPlaceComponent),
                                answer.value(QStringLiteral("changed")).toBool() ? QStringLiteral("changed")
                                                                                  : QStringLiteral("unchanged"),
                                unsaved ? QStringLiteral("unsaved") : QStringLiteral("saved"),
                                label.isEmpty() ? QStringLiteral("no undo step") : label);
  if (!failure.isEmpty()) {
    showError(tr("%1 did not take the changes made in place: %2").arg(m_inPlaceName, failure));
  } else if (!done) {
    // Canceled while the assembly took the saved source (mitcad#6946): it
    // keeps the bodies it had, and its link counts as changed.
    showWarning(tr("Finish Edit in Place was canceled before %1 took the saved changes; Update Link brings them in.")
                    .arg(m_inPlaceName));
  } else if (answer.value(QStringLiteral("changed")).toBool()) {
    showLinkMessages(answer.value(QStringLiteral("messages")).toArray(), QJsonArray());
  } else {
    showHint(tr("Edit in Place of %1 finished.").arg(m_inPlaceName));
  }
  m_inPlaceComponent.clear();
  m_inPlaceName.clear();
  m_inPlaceFile.clear();
  return true;
}

bool MainWindow::saveInPlaceDesign(bool withDescription) {
  if (!m_inPlaceHolder) {
    return false;
  }
  if (m_session || m_mode != Mode::Idle) {
    showHint(tr("Finish the current command before saving."));
    return false;
  }
  try {
    static_cast<void>(idleDocument()); // a job in the background gives way first
  } catch (const std::exception& e) {
    showError(tr("Could not save %1:\n%2").arg(QDir::toNativeSeparators(m_inPlaceFile), errorText(e)));
    return false;
  }
  if (!writeInPlaceDesign(*m_document, m_inPlaceFile, m_inPlaceBase, m_inPlaceTab, withDescription)) {
    return false;
  }
  if (const auto base = sourceSaveBase(m_inPlaceFile)) {
    m_inPlaceBase = *base;
    m_sourceAutosave->saved({base->digest, {}});
  }
  updateWindowTitle();
  qInfo().noquote() << QStringLiteral("Edit in Place: saved %1").arg(m_inPlaceFile);
  return true;
}

std::optional<MainWindow::SourceSaveBase> MainWindow::sourceSaveBase(const QString& file) {
  const QFileInfo info(file);
  SourceSaveBase base{info.canonicalFilePath(), contentDigest(file), {}};
  if (base.canonicalPath.isEmpty() || base.digest.isEmpty()) {
    showError(tr("Could not verify the identity of %1.").arg(fileNameOf(file)));
    return std::nullopt;
  }
  try {
    if (const auto project = versionedProject(file)) {
      const QByteArray request =
          compactJson({{QStringLiteral("cmd"), QStringLiteral("status")}, {QStringLiteral("path"), file}});
      base.version = parseObject((*project)->command(rustStr(request))).value(QStringLiteral("head")).toString();
    }
  } catch (const std::exception& e) {
    showError(tr("Could not check the version of %1: %2").arg(fileNameOf(file), errorText(e)));
    return std::nullopt;
  }
  return base;
}

bool MainWindow::restoreSourceFile(const QString& path, const QByteArray& previous,
                                   const QString& writtenDigest) {
  QSaveFile rollback(path);
  return contentDigest(path) == writtenDigest && rollback.open(QIODevice::WriteOnly) &&
         rollback.write(previous) == previous.size() && rollback.commit();
}

bool MainWindow::writeInPlaceDesign(Document& document, const QString& file, const SourceSaveBase& base,
                                    const QPointer<MainWindow>& tab, bool withDescription) {
  if (m_savingSource) {
    return false;
  }
  const QScopedValueRollback<bool> saving(m_savingSource, true);
  m_sourceSaveProblem.clear();
  const QString name = fileNameOf(file);
  // Its folder renamed or removed meanwhile (mitcad#7821), as Save says it.
  if (const QString folder = QFileInfo(file).absolutePath(); !QFileInfo(folder).isDir()) {
    showError(tr("Could not save %1:\n%2")
                  .arg(QDir::toNativeSeparators(file),
                       tr("The folder %1 does not exist.").arg(QDir::toNativeSeparators(folder))));
    return false;
  }
  // What the design's file has that this MitCad did not read (fields a
  // newer MitCad wrote, mitcad#1132; a CAM section it could not read,
  // mitcad#2581): writing over the file drops it, so it asks first as Save
  // does (Save As has no place here: the link names this file); an agent's
  // save is refused.
  {
    FieldsNotRead notRead;
    try {
      const QByteArray request = compactJson(
          {{QStringLiteral("query"), QStringLiteral("unknown_fields")}, {QStringLiteral("path"), file}});
      notRead = fieldsNotRead(parseObject(document.query(rustStr(request))));
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Unknown fields not read: %1").arg(logname::text(errorText(e)));
    }
    if (!askDropFieldsNotRead(notRead, file, false)) {
      return false;
    }
  }
  LockController::WriteLock lock;
  LockController* controller = tab ? tab->m_locks : m_locks;
  const bool held = tab || (controller != nullptr && controller->heldLock(file));
  const auto release = [&lock, &file, held, controller] {
    if (!held && lock.taken && controller != nullptr) {
      controller->releaseAfterWrite(file);
    }
  };
  // In a project with version history the save records a version, as Save
  // in the design's own tab does: by the author, with the automatic
  // message of the design's steps since it was saved.
  const std::optional<rust::Box<Project>> project = versionedProject(file);
  if (withDescription && !project) {
    release();
    showHint(tr("%1 has no version history.").arg(name));
    return false;
  }
  QString author;
  QString message;
  VersionDescription described; // mitcad#8118
  if (project) {
    // A sync moves the project's branch: the save waits for it.
    m_remote->waitForBranch();
    const std::optional<QString> chosen = versionAuthor(**project);
    if (!chosen) {
      release();
      showHint(tr("Save canceled."));
      return false;
    }
    author = *chosen;
    QStringList steps;
    const QByteArray changes = compactJson({{QStringLiteral("query"), QStringLiteral("changes_since_saved")}});
    for (const QJsonValue& step :
         parseObject(document.query(rustStr(changes))).value(QStringLiteral("steps")).toArray()) {
      steps << step.toString();
    }
    message = automaticVersionMessage(name, steps);
    if (withDescription) {
      const std::optional<VersionDescription> description =
          askVersionDescription(this, name, message, milestoneNames(file));
      if (!description) {
        release();
        return false;
      }
      described = *description;
      if (!described.text.isEmpty()) {
        message = described.text;
      }
    }
  }
  MainWindow* openTab = m_windowManager != nullptr ? m_windowManager->findByPath(file) : nullptr;
  if ((openTab != nullptr && openTab != tab.data()) || (tab && tab->windowReadOnly())) {
    showError(tr("%1 cannot be saved from this window.").arg(name));
    return false;
  }
  if (controller != nullptr) {
    lock = controller->recheckSourceWrite(file);
    if (!lock.allowed || lock.newer) {
      release();
      // A newer version saved elsewhere says so (mitcad#4278).
      showError(!lock.refusal.isEmpty() ? lock.refusal
                : lock.newer ? tr("Newer versions of the project are on the server: Sync Now takes them, then save "
                                  "%1 again. The pending edits are still open.")
                                   .arg(name)
                             : tr("Could not verify the current version and edit lock of %1.").arg(name));
      return false;
    }
  }
  const QFileInfo currentFile(file);
  const auto current = sourceSaveBase(file);
  if (!current || current->canonicalPath != base.canonicalPath ||
      current->digest != base.digest || current->version != base.version) {
    release();
    showError(tr("%1 changed since editing started. The pending edits are still open.").arg(name));
    return false;
  }
  if (!currentFile.isWritable() || !QFileInfo(currentFile.absolutePath()).isWritable()) {
    release();
    showError(tr("Write access to %1 is required to save the shared source.").arg(name));
    return false;
  }
  QByteArray previous;
  if (project) {
    QFile read(file);
    if (read.open(QIODevice::ReadOnly)) {
      previous = read.readAll();
    }
    if (fileDigest(previous) != base.digest) {
      release();
      showError(tr("Could not preserve the current contents of %1.").arg(name));
      return false;
    }
  }
  // MitCad Cloud knows a version by its SHA-256: what the save goes over, so
  // that an update that replaces the file from here on makes the upload ask
  // (mitcad#6895).
  QString over;
  if (!project && m_cloud->enabled()) {
    const DiskLook look = lookAtDisk(file, base.digest, true);
    if (look.state != DiskState::AsKnown) {
      release();
      showError(tr("%1 changed since editing started. The pending edits are still open.").arg(name));
      return false;
    }
    over = look.sha256;
  }
  // No picture of the view, which shows the assembly around it: the
  // design keeps the preview it has.
  static const std::uint8_t none = 0;
  QString error;
  FileContent written;
  if (tab) {
    tab->m_fileWatch->stopReading(); // a file being read is not renamed over everywhere
  }
  try {
    // The tab that lent the design counts its times (mitcad#6378); a design
    // open only in place has no session of its own.
    if (tab) {
      tab->countWorkTime(document);
    }
    const rust::String content =
        document.save_design_stamped(rustStr(file.toUtf8()), "auto", rust::Slice<const std::uint8_t>(&none, 0));
    written = fileContentOf(QByteArrayView(content.data(), static_cast<qsizetype>(content.size())));
  } catch (const std::exception& e) {
    error = errorText(e);
  }
  if (written.digest.isEmpty()) {
    if (tab) {
      tab->scheduleFileWatch();
    }
    release();
    showError(tr("Could not save %1:\n%2").arg(QDir::toNativeSeparators(file), error));
    return false;
  }
  QString status = tr("Saved %1").arg(QDir::toNativeSeparators(file));
  bool problem = false;
  if (project) {
    const VersionRecord record = recordVersion(**project, file, QStringList{file}, message, author);
    if (!record.preserved) {
      // A refused version leaves the pending document open. Restore the
      // previous file only while the bytes still belong to this attempt.
      const bool restored = restoreSourceFile(file, previous, written.digest);
      release();
      showError(restored ? record.failure
                         : tr("Could not restore %1 after its version was refused. %2").arg(name, record.failure));
      return false;
    }
    status = record.status;
    problem = record.problem;
    // Sent to the project's remote, if it has one, as Save's version.
    m_remote->versionRecorded(file);
    if (tab) {
      // The tab's design is that version now: not a change made outside
      // MitCad when the tab saves next.
      tab->rememberVersionBase(**project, file);
    }
  }
  // The document is its design file's, as saved (P8). The file is
  // written: a refused mark only leaves its state as changed, and the
  // status line says so (mitcad#4281).
  if (const QString notMarked = markSavedState(document, file); !notMarked.isEmpty()) {
    const QString failure = savedStateFailureText(QDir::toNativeSeparators(file), notMarked);
    status = problem ? status + QLatin1Char('\n') + failure : failure;
    problem = true;
  }
  release();
  if (tab && tab->m_locks != nullptr) {
    // Its lock's base is the version just recorded.
    tab->m_locks->designSaved(file);
    tab->m_autosave->saved(written);
  } else if (held && project) {
    m_locks->heldSaved(file);
  }
  if (problem) {
    m_sourceSaveProblem = status;
    showError(status);
  } else {
    showHint(status);
  }
  if (!project) {
    queueInPlaceUpload(file, over);
  } else if (!described.milestone.isEmpty()) {
    markSavedMilestone(file, described.milestone, described.text);
  }
  // The other tabs that link the design offer to take it (mitcad#1416).
  if (m_windowManager != nullptr) {
    m_windowManager->designSaved(this, file);
  }
  return true;
}

QString MainWindow::uploadWrittenDesign(const QString& file, const QString& over) {
  if (m_cloud->holds(file)) {
    // No picture of the project: the view shows another design.
    return m_cloud->designSaved(file, QImage(), over);
  }
  if (m_cloud->enabled()) {
    // A design of another project than the window's.
    const ProjectState place = projectOfFile(file);
    if (place.kind == ProjectState::Kind::MitCadCloud) {
      return m_cloud->designsAdded(place.root, QStringList{file}, over);
    }
  }
  return QString();
}

QString MainWindow::cloudContentBefore(const QString& file) const {
  if (!m_cloud->enabled() || !QFileInfo::exists(file) ||
      (!m_cloud->holds(file) && projectOfFile(file).kind != ProjectState::Kind::MitCadCloud)) {
    return QString();
  }
  return lookAtDisk(file, QString(), true).sha256;
}

void MainWindow::queueInPlaceUpload(const QString& file, const QString& over) {
  const QString failure = uploadWrittenDesign(file, over);
  if (!failure.isEmpty()) {
    m_sourceSaveProblem = failure;
  }
}

void MainWindow::showSourceSaveProblem() {
  const QString problem = std::exchange(m_sourceSaveProblem, QString());
  if (!problem.isEmpty() && m_statusLevel != NoticeLevel::Error) {
    showError(problem);
  }
}

bool MainWindow::saveInPlaceEdits() {
  if (!m_inPlaceKept) {
    return true;
  }
  if (!writeInPlaceDesign(**m_inPlaceKept, m_inPlaceKeptFile, m_inPlaceKeptBase, nullptr)) {
    return false;
  }
  const QString file = m_inPlaceKeptFile;
  m_inPlaceKept.reset();
  m_inPlaceKeptBase = {};
  m_sourceAutosave->replaced();
  checkLinkedFiles(file);
  return true;
}

bool MainWindow::settleInPlaceEdits() {
  if (m_savingSource) {
    return false;
  }
  if (m_inPlaceHolder) {
    finishEditInPlace();
    return !m_inPlaceHolder;
  }
  if (m_inPlaceKept) {
    QString error;
    return settleKeptForOpen(error);
  }
  return true;
}

void MainWindow::showInPlaceNotices(const QJsonObject& answer) {
  const QJsonArray notices = answer.value(QStringLiteral("in_place_notices")).toArray();
  if (notices.isEmpty()) {
    return;
  }
  QPointer<MainWindow> self(this);
  // After the command's own messages.
  QMetaObject::invokeMethod(
      this,
      [self, notices] {
        if (!self) {
          return;
        }
        for (const QJsonValue& notice : notices) {
          qInfo().noquote() << QStringLiteral("Edit in Place notice: %1").arg(logname::text(notice.toString()));
          self->showStatus(notice.toString(), NoticeLevel::Information);
        }
      },
      Qt::QueuedConnection);
}

void MainWindow::lendForInPlace(MainWindow* borrower) {
  m_inPlaceBorrower = borrower;
  m_lentNoticeRefused = false;
  // Its content, not its tabs (mitcad#3411): the document tabs hosted in
  // its top row and the notice's action stay usable.
  disableLentContent();
  // None of its commands, by key either (isAvailable).
  m_registry->updateEnabled([this](const CommandDef& def) { return isAvailable(def); });
  if (m_locks != nullptr) {
    m_locks->setLent(true); // its lock held for the mode (mitcad#2389)
  }
  qInfo().noquote() << QStringLiteral("Edit in Place: %1 lent to %2")
                           .arg(logname::design(documentName()), logname::design(borrower->documentName()));
  showLentNotice();
}

void MainWindow::returnFromInPlace(rust::Box<Document> document) {
  // The stand-in goes with `document` at the end of this scope.
  std::swap(m_document, document);
  m_inPlaceBorrower = nullptr;
  enableLentContent();
  if (m_locks != nullptr) {
    m_locks->setLent(false);
  }
  // The lent notice and its Show action go with the mode (mitcad#3411).
  if (m_freshSourceError == lentNoticeSource()) {
    m_freshSourceError.clear();
  }
  closeMessageSource(lentNoticeSource());
  refreshScene();
  updateWindowTitle();
  updateActions();
  // A button that shows a command's action again has its state (enabled
  // above before the actions were).
  for (const QPointer<QWidget>& widget : std::as_const(m_lentDisabled)) {
    if (auto* button = qobject_cast<QToolButton*>(widget.data()); button && button->defaultAction()) {
      button->setEnabled(button->defaultAction()->isEnabled());
    }
  }
  m_lentDisabled.clear();
  qInfo().noquote() << QStringLiteral("Edit in Place: %1 back in its tab").arg(logname::design(documentName()));
}

void MainWindow::disableLentContent() {
  // Qt enables no widget under a disabled one, and the document frame puts
  // its shared tab bar into the shown design's top row
  // (DocumentFrame::placeTabs): the window itself stays enabled, and so do
  // the widgets on the way to those kept, while every other widget is
  // disabled at the highest level it can be.
  QList<QWidget*> kept;
  if (auto* row = findChild<TitleBar*>(); row != nullptr && row->documentTabsPlace() != nullptr) {
    kept.append(row->documentTabsPlace());
  }
  // The notice with its Show action: the Floating message band, the Docked
  // status line's message and its button.
  for (QWidget* notice : std::initializer_list<QWidget*>{m_messageBand, m_statusIcon, m_statusLabel,
                                                         m_statusLeadButton, m_statusActionButton}) {
    if (notice != nullptr && isAncestorOf(notice)) {
      kept.append(notice);
    }
  }
  m_lentDisabled.clear();
  disableAllBut(this, kept, m_lentDisabled);
  // No design name: the log goes into feedback reports.
  qDebug().noquote() << QStringLiteral("Edit in Place: the lent design's window has %1 controls disabled, %2 kept")
                            .arg(m_lentDisabled.size())
                            .arg(kept.size());
}

void MainWindow::enableLentContent() {
  for (const QPointer<QWidget>& widget : std::as_const(m_lentDisabled)) {
    if (widget != nullptr) {
      widget->setEnabled(true);
    }
  }
}

QString MainWindow::lentNoticeSource() { return QStringLiteral("editInPlace/lent"); }

void MainWindow::showLentNotice(bool refused) {
  if (!m_inPlaceBorrower) {
    return;
  }
  // Once a close was refused, the warning stays the notice: an information
  // would not take its place in the band, and its action would be lost.
  m_lentNoticeRefused = m_lentNoticeRefused || refused;
  refused = m_lentNoticeRefused;
  const QString holder = m_inPlaceBorrower->documentName();
  const QString text = refused
                           ? lentReason()
                           : tr("%1 is edited in place in %2. Finish there to edit it here again.")
                                 .arg(documentName(), holder);
  showActionStatus(text, refused ? NoticeLevel::Warning : NoticeLevel::Information, tr("Show %1").arg(holder),
                   [this] { showInPlaceBorrower(); }, lentNoticeSource(),
                   tr("Shows the design that edits this one in place, with its pending changes"));
}

void MainWindow::showInPlaceBorrower() {
  const QPointer<MainWindow> borrower = m_inPlaceBorrower;
  if (!borrower || m_windowManager == nullptr) {
    return;
  }
  // No design name: the log goes into feedback reports.
  qInfo().noquote() << QStringLiteral("Edit in Place: the lent design's Show went to the window that edits it");
  // Its tab chosen or its window raised; the edit goes on as it was.
  m_windowManager->present(borrower.data());
}

QString MainWindow::lentReason() const {
  if (!m_inPlaceBorrower) {
    return QString();
  }
  return tr("%1 is edited in place in %2: finish there first.")
      .arg(documentName(), m_inPlaceBorrower->documentName());
}

MainWindow* MainWindow::inPlaceEditorOf(const QString& path) {
  if (m_inPlaceHolder && sameFile(m_inPlaceFile, path)) {
    return this;
  }
  if (m_inPlaceBorrower && sameFile(m_filePath, path) && m_inPlaceBorrower->m_inPlaceHolder) {
    return m_inPlaceBorrower.data();
  }
  return nullptr;
}

bool MainWindow::inPlaceModifiedFor(const QString& path) {
  MainWindow* editor = inPlaceEditorOf(path);
  // While a job computes the document it is not read: taken as changed.
  return editor != nullptr && (editor->modelBusy() || editor->hasOwnChanges());
}

bool MainWindow::endInPlaceFor(const QString& path, InPlaceEnd how) {
  MainWindow* editor = inPlaceEditorOf(path);
  if (editor == nullptr) {
    return false;
  }
  if (editor != this) {
    return editor->endInPlaceFor(path, how); // the borrower of this tab's design
  }
  const QString name = fileNameOf(m_inPlaceFile);
  if (!canChangeModel()) {
    showError(tr("%1 is not released: %2").arg(name, changeBlockedReason()));
    return false;
  }
  // Nobody is asked here: a title block being edited goes into the design,
  // as with Done, unless its changes are to go (mitcad#6418).
  if (how != InPlaceEnd::Discard && drawingOpen() && !m_drawingWorkspace->keepTitleBlock()) {
    return false;
  }
  bool modified = false;
  bool openingOnly = false; // changed by its opening alone: nothing to save or keep (mitcad#7823)
  try {
    modified = documentEdited(idleDocument());
    openingOnly = !modified && documentModified(idleDocument());
  } catch (const std::exception& e) {
    showError(tr("%1 is not released: %2").arg(name, errorText(e)));
    return false;
  }
  qInfo().noquote() << QStringLiteral("Edit in Place: ending for a lock request: %1 (%2, %3)")
                           .arg(logname::file(name),
                                how == InPlaceEnd::Save      ? QStringLiteral("save")
                                : how == InPlaceEnd::Discard ? QStringLiteral("discard")
                                                             : QStringLiteral("keep"),
                                modified ? QStringLiteral("unsaved changes") : QStringLiteral("saved"));
  if (modified && how == InPlaceEnd::Save) {
    if (!saveInPlaceDesign()) {
      return false;
    }
    const bool finished = finishInPlace(false);
    showSourceSaveProblem();
    return finished;
  }
  return finishInPlace(how == InPlaceEnd::Discard || openingOnly, how == InPlaceEnd::Keep);
}

void MainWindow::dropKeptInPlaceEdits() {
  const QString name = fileNameOf(m_inPlaceKeptFile);
  m_inPlaceKept.reset();
  m_inPlaceKeptBase = {};
  m_sourceAutosave->replaced();
  showStatus(tr("Discarded the pending edits to %1.").arg(name), NoticeLevel::Information);
}

bool MainWindow::settleInPlaceForOpen(const QString& path, QString& error) {
  if (m_windowManager == nullptr) {
    return true;
  }
  QList<QPointer<MainWindow>> windows;
  for (MainWindow* window : m_windowManager->windows()) {
    windows << window;
  }
  for (const QPointer<MainWindow>& window : windows) {
    if (!window) {
      continue; // closed while a question was open
    }
    // Edited in place without a tab: one file is never edited in two
    // documents.
    if (window->m_inPlaceHolder && !window->m_inPlaceTab && sameFile(window->m_inPlaceFile, path)) {
      qInfo().noquote() << QStringLiteral("Edit in Place: %1 not opened: edited in place in %2")
                               .arg(logname::file(fileNameOf(path)), logname::design(window->documentName()));
      error = tr("%1 is edited in place in %2: finish there first.").arg(fileNameOf(path), window->documentName());
      return false;
    }
    if (window->m_inPlaceKept && sameFile(window->m_inPlaceKeptFile, path) && !window->settleKeptForOpen(error)) {
      return false;
    }
  }
  return true;
}

bool MainWindow::settleKeptForOpen(QString& error) {
  const QString name = fileNameOf(m_inPlaceKeptFile);
  // Their save records the file in this window's link: not while a job
  // computes its document.
  if (modelBusy() || m_savingSource) {
    qInfo().noquote() << QStringLiteral("Edit in Place: %1 not opened: %2 is busy with changes made in place to it")
                             .arg(logname::file(name), logname::design(documentName()));
    error = tr("%1 has changes made in place to %2 that are not saved yet: try again when %1 is done computing.")
                .arg(documentName(), name);
    return false;
  }
  qInfo().noquote() << QStringLiteral("Save question: %1 (in place, before it opens in a tab)")
                           .arg(logname::file(name));
  QMessageBox box(QMessageBox::Warning, tr("MitCad"),
                  tr("Save the changes made in place to %1 before it opens?").arg(name),
                  QMessageBox::Save | QMessageBox::Discard | QMessageBox::Cancel, this);
  box.setInformativeText(tr("Saving the shared source affects other assemblies that link it."));
  box.button(QMessageBox::Save)->setText(tr("&Save Source %1").arg(name));
  box.button(QMessageBox::Discard)->setText(tr("&Discard"));
  box.button(QMessageBox::Cancel)->setText(tr("&Continue Editing"));
  box.setDefaultButton(QMessageBox::Cancel);
  prepareModal(&box);
  switch (execDialog(&box)) {
  case QMessageBox::Save:
    return saveInPlaceEdits();
  case QMessageBox::Discard:
    dropKeptInPlaceEdits();
    return true;
  default:
    qInfo().noquote() << QStringLiteral("Save question: %1 canceled").arg(logname::file(name));
    return false;
  }
}

} // namespace mitcad
