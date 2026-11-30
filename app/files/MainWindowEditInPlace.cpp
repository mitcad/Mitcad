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
// Finish Edit in Place (the message band's Finish, the command, the
// browser's root row, Esc on an idle view) gives the holder back, which
// takes the design's bodies as one undo step (finish_edit_in_place). Save
// in the mode writes the design's file; the holder's Save writes unsaved
// in-place edits first, and closing asks about them.
//
// In a Cloud project with edit locks (mitcad#2389) the mode holds the
// design's lock from its start to its end: a tab that lends the design keeps
// its own lock, held and active while lent; without a tab the window takes
// it (LockController::holdLock) and releases it when the mode ends. A design
// someone else edits does not enter the mode; who edits it is said. A lock
// the mode takes brings the design up to date first, as its own tab does
// (RemoteController::bringUpToDate, mitcad#2397), and a request for a lock
// the mode holds (or a lending tab holds) is answered by ending the mode
// (endInPlaceFor) before the lock is handed over.
//
// Kept edits never go over the design's own saves unasked (mitcad#2527):
// opening the design in a tab asks about them first (settleInPlaceForOpen),
// and a write without a tab asks when a tab has the file open or the file
// changed on disk since it was read (askInPlaceWrite); while the mode edits
// a design without a tab, the design does not open in a tab.
#include "../MainWindow.hpp"

#include <cstdint>
#include <exception>
#include <optional>
#include <utility>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QMessageBox>
#include <QMetaObject>
#include <QPointer>
#include <QPushButton>
#include <QStringList>
#include <QtLogging>

#include "../WindowManager.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "Autosave.hpp"
#include "LinkedFiles.hpp"
#include "LockController.hpp"
#include "RemoteController.hpp"
#include "VersionDialogs.hpp"

namespace mitcad {
namespace {

QString fileNameOf(const QString& path) { return QFileInfo(path).fileName(); }

// The document is its design file's, as saved or read (P8).
void markSaved(Document& document) {
  document.command(rustStr(compactJson({{QStringLiteral("cmd"), QStringLiteral("mark_saved")}})));
}

// The document's `modified`, read on the UI thread while it is idle.
bool documentModified(const Document& document) {
  const QByteArray query = compactJson({{QStringLiteral("query"), QStringLiteral("document")}});
  return parseObject(document.query(rustStr(query))).value(QStringLiteral("modified")).toBool();
}

// The file's content (fileDigest); empty when it cannot be read.
QString digestOfFile(const QString& path) {
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly)) {
    return QString();
  }
  return fileDigest(file.readAll());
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
}

void MainWindow::editInPlace(const QString& component) {
  if (m_inPlaceHolder) {
    showHint(tr("Finish Edit in Place of %1 first.").arg(m_inPlaceName));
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
  for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
    if (c.uid == component && c.linked && !c.library) {
      link = c.link;
      name = m_snapshot.componentName(component);
    }
  }
  if (link.isEmpty()) {
    showError(tr("%1 is not a linked design.").arg(m_snapshot.componentName(component)));
    return;
  }
  const QString file = QFileInfo(linkedFilePath(m_filePath, link)).absoluteFilePath();
  if (file.isEmpty() || !QFileInfo::exists(file)) {
    showWarning(tr("%1 is not there (%2).").arg(fileNameOf(link), QDir::toNativeSeparators(file)));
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
  } else if ((m_inPlaceKept || m_inPlaceKeptTab) && !saveInPlaceEdits()) {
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
  if (linked) {
    // Taken from what the last Edit in Place left.
  } else if (tab) {
    if (tab->modelBusy() || tab->m_mode != Mode::Idle || tab->m_inPlaceHolder || tab->m_inPlaceBorrower) {
      showWarning(tr("%1 is busy in its tab: finish there first.").arg(fileNameOf(file)));
      return;
    }
    if (tab->windowReadOnly()) {
      // Who edits it, as its tab says (mitcad#2389).
      const QString reason = tab->readOnlyReason();
      qInfo().noquote() << QStringLiteral("Edit in Place: %1 is read-only in its tab: not started")
                               .arg(fileNameOf(file));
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
      showError(tr("Could not open %1: %2").arg(fileNameOf(file), read.errorString()));
      return;
    }
    json = read.readAll();
  }
  const QByteArray location = file.toUtf8();
  const QByteArray links = compactJson({{QStringLiteral("cmd"), QStringLiteral("update_links")},
                                        {QStringLiteral("base"), QFileInfo(file).absolutePath()}});
  const QByteArray recompute = compactJson({{QStringLiteral("cmd"), QStringLiteral("recompute")}});
  const QByteArray request =
      compactJson({{QStringLiteral("component"), component}, {QStringLiteral("holder"), documentName()}});
  QJsonObject begun;
  QString failure;
  bool done = false;
  try {
    done = runJob(tr("Edit in Place"), tr("Reading %1").arg(fileNameOf(file)), [&](ModelJob& job) {
      if (!linked) {
        rust::Box<Document> document = load_document_at(rustStr(json), rustStr(location));
        {
          const AttachedJob attached(*document, job);
          document->command(rustStr(links));
          document->command(rustStr(recompute));
        }
        markSaved(*document);
        linked.emplace(std::move(document));
      }
      job.setStage(tr("Showing the assembly around %1").arg(name));
      const AttachedJob attached(**linked, job);
      begun = parseObject(begin_edit_in_place(**linked, *m_document, rustStr(request)));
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
    if (!tab && m_locks != nullptr) {
      m_locks->releaseHeld(file); // the mode did not start
    }
    if (!failure.isEmpty()) {
      showError(tr("%1 cannot be edited in place: %2").arg(name, failure));
    }
    return;
  }
  // The window's document is the design's now; the holder's waits.
  resetCommandState();
  std::swap(m_document, *linked);
  m_inPlaceHolder.emplace(std::move(*linked));
  m_inPlaceComponent = component;
  m_inPlaceName = name;
  m_inPlaceFile = file;
  m_inPlaceTab = tab;
  // The file as read, for the writes without a tab (askInPlaceWrite): the
  // kept edits' when they come back.
  m_inPlaceDigest = tab ? QString() : fromKept ? m_inPlaceKeptDigest : fileDigest(json);
  // Drawn faded from the first refresh on (mitcad#2353).
  m_inPlaceOccurrence = begun.value(QStringLiteral("occurrence")).toString();
  m_measureHistory.clear();
  m_selection.clear();
  refreshScene();
  m_viewer->fitAll();
  updateWindowTitle();
  updateActions();
  qInfo().noquote() << QStringLiteral("Edit in Place %1: %2 %3, %4 bodies of the assembly")
                           .arg(component, fileNameOf(file), tab ? QStringLiteral("from its tab")
                                                                 : QStringLiteral("read"))
                           .arg(begun.value(QStringLiteral("bodies")).toArray().size());
  showActionStatus(tr("Editing %1 in place in this assembly. What you pick on the assembly is fixed where it is "
                      "now.")
                       .arg(name),
                   NoticeLevel::Information, tr("Finish"), [this] { finishEditInPlace(); }, QString(),
                   tr("Finish Edit in Place"));
}

void MainWindow::finishEditInPlace() {
  if (!m_inPlaceHolder) {
    return;
  }
  if (!canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  const QByteArray request = compactJson({{QStringLiteral("component"), m_inPlaceComponent},
                                          {QStringLiteral("base"), QFileInfo(m_filePath).absolutePath()}});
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
    return;
  }
  // The holder's document is the window's again.
  resetCommandState();
  std::swap(m_document, *m_inPlaceHolder);
  rust::Box<Document> linked = std::move(*m_inPlaceHolder);
  m_inPlaceHolder.reset();
  m_inPlaceOccurrence.clear();
  const bool unsaved = documentModified(*linked);
  const QPointer<MainWindow> tab = m_inPlaceTab;
  m_inPlaceTab = nullptr;
  if (tab) {
    tab->returnFromInPlace(std::move(linked));
    m_inPlaceKeptTab = unsaved ? tab : nullptr;
    m_inPlaceKept.reset();
  } else if (unsaved) {
    // Its unsaved edits wait for the holder's Save (or its close question).
    m_inPlaceKept.emplace(std::move(linked));
    m_inPlaceKeptTab = nullptr;
  } else {
    m_inPlaceKept.reset();
    m_inPlaceKeptTab = nullptr;
  }
  if (unsaved) {
    m_inPlaceKeptComponent = m_inPlaceComponent;
    m_inPlaceKeptFile = m_inPlaceFile;
    m_inPlaceKeptDigest = m_inPlaceDigest;
  }
  m_inPlaceDigest.clear();
  // The lock held for the mode goes with it (mitcad#2389); kept unsaved
  // edits take it again when the holder's Save writes them.
  if (m_locks != nullptr) {
    m_locks->releaseHeld(m_inPlaceFile);
  }
  m_measureHistory.clear();
  m_selection.clear();
  refreshScene();
  m_viewer->fitAll();
  updateWindowTitle();
  updateActions();
  const QString label = answer.value(QStringLiteral("label")).toString();
  qInfo().noquote() << QStringLiteral("Finish Edit in Place %1: %2, %3; %4")
                           .arg(m_inPlaceComponent,
                                answer.value(QStringLiteral("changed")).toBool() ? QStringLiteral("changed")
                                                                                  : QStringLiteral("unchanged"),
                                unsaved ? QStringLiteral("unsaved") : QStringLiteral("saved"),
                                label.isEmpty() ? QStringLiteral("no undo step") : label);
  if (!failure.isEmpty()) {
    showError(tr("%1 did not take the changes made in place: %2").arg(m_inPlaceName, failure));
  } else if (answer.value(QStringLiteral("changed")).toBool()) {
    showLinkMessages(answer.value(QStringLiteral("messages")).toArray());
    if (unsaved) {
      showStatus(tr("%1 has changes made in place that are not saved yet; Save writes them to %2.")
                     .arg(m_inPlaceName, fileNameOf(m_inPlaceFile)),
                 NoticeLevel::Information);
    }
  } else {
    showHint(tr("Edit in Place of %1 finished: nothing changed.").arg(m_inPlaceName));
  }
  m_inPlaceComponent.clear();
  m_inPlaceName.clear();
  m_inPlaceFile.clear();
}

bool MainWindow::saveInPlaceDesign(bool withDescription) {
  if (!m_inPlaceHolder) {
    return false;
  }
  if (m_session && (m_nativeUi || modelBusy())) {
    showHint(tr("Finish the current command before saving."));
    return false;
  }
  try {
    static_cast<void>(idleDocument()); // a job in the background gives way first
  } catch (const std::exception& e) {
    showError(tr("Could not save %1:\n%2").arg(QDir::toNativeSeparators(m_inPlaceFile), errorText(e)));
    return false;
  }
  // Without a tab: not over a tab that has the file open now, nor over
  // what changed on disk since it was read, unasked (mitcad#2527).
  if (!m_inPlaceTab && askInPlaceWrite(m_inPlaceFile, m_inPlaceDigest, false) != InPlaceWrite::Write) {
    return false;
  }
  if (!writeInPlaceDesign(*m_document, m_inPlaceFile, m_inPlaceTab, withDescription)) {
    return false;
  }
  if (!m_inPlaceTab) {
    m_inPlaceDigest = digestOfFile(m_inPlaceFile);
  }
  updateWindowTitle();
  qInfo().noquote() << QStringLiteral("Edit in Place: saved %1").arg(m_inPlaceFile);
  return true;
}

bool MainWindow::writeInPlaceDesign(Document& document, const QString& file, const QPointer<MainWindow>& tab,
                                    bool withDescription) {
  const QString name = fileNameOf(file);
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
      qWarning().noquote() << QStringLiteral("Unknown fields not read: %1").arg(errorText(e));
    }
    if (!askDropFieldsNotRead(notRead, file, false)) {
      return false;
    }
  }
  // The project's edit lock (mitcad#2353), as a save from the design's own
  // tab respects it: the tab that lent the design holds it, or says why
  // not; the mode without a tab holds it since it started (mitcad#2389);
  // otherwise the lock is taken for the write and released after it, and a
  // design someone else edits is not written.
  LockController::WriteLock lock;
  const bool held = !tab && m_locks != nullptr && m_locks->heldLock(file);
  if (tab) {
    if (tab->windowReadOnly()) {
      qInfo().noquote() << QStringLiteral("Edit lock for writing: %1 is read-only in its tab: not written").arg(name);
      showError(tr("%1 is not saved: %2").arg(name, tab->readOnlyReason()));
      return false;
    }
  } else if (held) {
    qInfo().noquote() << QStringLiteral("Edit lock for writing: %1 held for Edit in Place").arg(name);
  } else if (m_locks != nullptr) {
    lock = m_locks->takeForWrite(file);
    if (!lock.allowed) {
      if (lock.refusal.isEmpty()) {
        showHint(tr("Save canceled."));
      } else {
        showError(lock.refusal);
      }
      return false;
    }
  }
  const auto release = [this, &lock, &file] {
    if (lock.taken && m_locks != nullptr) {
      m_locks->releaseAfterWrite(file);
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
      const std::optional<QString> description = askVersionDescription(this, name, message);
      if (!description) {
        release();
        return false;
      }
      if (!description->isEmpty()) {
        message = *description;
      }
    }
  }
  // No picture of the view, which shows the assembly around it: the
  // design keeps the preview it has.
  static const std::uint8_t none = 0;
  QString error;
  bool written = false;
  try {
    document.save_design_stamped(rustStr(file.toUtf8()), "auto", rust::Slice<const std::uint8_t>(&none, 0));
    written = true;
  } catch (const std::exception& e) {
    error = errorText(e);
  }
  if (!written) {
    release();
    showError(tr("Could not save %1:\n%2").arg(QDir::toNativeSeparators(file), error));
    return false;
  }
  markSaved(document);
  QString status = tr("Saved %1").arg(QDir::toNativeSeparators(file));
  bool problem = false;
  if (project) {
    const VersionRecord record = recordVersion(**project, file, QStringList{file}, message, author);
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
  release();
  if (tab && tab->m_locks != nullptr) {
    // Its lock's base is the version just recorded.
    tab->m_locks->designSaved(file);
  } else if (held && project) {
    m_locks->heldSaved(file);
  }
  if (problem) {
    showError(status);
  } else {
    showHint(status);
  }
  // The other tabs that link the design offer to take it (mitcad#1416).
  if (m_windowManager != nullptr) {
    m_windowManager->designSaved(this, file);
  }
  return true;
}

bool MainWindow::saveInPlaceEdits() {
  // Its save is this window's own: the file is not offered as changed here
  // (linkedDesignSaved), the link records it below.
  m_inPlaceSaving = m_inPlaceKeptFile;
  if (m_inPlaceKeptTab) {
    // The design's tab has the edits: its own Save writes them.
    const QPointer<MainWindow> tab = m_inPlaceKeptTab;
    if (tab->isModified() && !tab->save()) {
      m_inPlaceSaving.clear();
      return false;
    }
  } else if (m_inPlaceKept) {
    // Not over a tab that has the file open now, nor over what changed on
    // disk since it was read, unasked (mitcad#2527).
    switch (askInPlaceWrite(m_inPlaceKeptFile, m_inPlaceKeptDigest, true)) {
    case InPlaceWrite::Write:
      break;
    case InPlaceWrite::Drop:
      m_inPlaceSaving.clear();
      dropKeptInPlaceEdits();
      return true;
    case InPlaceWrite::Cancel:
      m_inPlaceSaving.clear();
      return false;
    }
    // With its edit lock and its version, as a save in the mode
    // (mitcad#2353).
    if (!writeInPlaceDesign(**m_inPlaceKept, m_inPlaceKeptFile, nullptr)) {
      m_inPlaceSaving.clear();
      return false;
    }
    qInfo().noquote() << QStringLiteral("Edit in Place: saved %1 with the assembly").arg(m_inPlaceKeptFile);
  } else {
    m_inPlaceSaving.clear();
    return true;
  }
  // The link records the file now: it is not offered as changed.
  const QByteArray request = compactJson({{QStringLiteral("component"), m_inPlaceKeptComponent},
                                          {QStringLiteral("base"), QFileInfo(m_filePath).absolutePath()}});
  try {
    linked_saved_in_place(*m_document, rustStr(request));
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Edit in Place: the link did not record %1: %2")
                                .arg(m_inPlaceKeptFile, errorText(e));
  }
  m_inPlaceSaving.clear();
  m_inPlaceKept.reset();
  m_inPlaceKeptTab = nullptr;
  return true;
}

bool MainWindow::settleInPlaceEdits() {
  // In the mode: the design's unsaved edits asked about, then the holder
  // given back. A design from a tab goes back to it with its edits, which
  // that tab asks about when it closes.
  if (m_inPlaceHolder) {
    if (!m_inPlaceTab && documentModified(idleDocument())) {
      qInfo().noquote() << QStringLiteral("Save question: %1 (in place)").arg(fileNameOf(m_inPlaceFile));
      QMessageBox box(QMessageBox::Warning, tr("MitCad"),
                      tr("Save the changes made in place to %1?").arg(fileNameOf(m_inPlaceFile)),
                      QMessageBox::Save | QMessageBox::Discard | QMessageBox::Cancel, this);
      box.setInformativeText(tr("%1 is edited in place in %2. Your changes to it will be lost if you don't save "
                                "them.")
                                 .arg(m_inPlaceName, documentName()));
      box.button(QMessageBox::Save)->setText(tr("&Save"));
      box.button(QMessageBox::Discard)->setText(tr("&Don't Save"));
      box.setDefaultButton(QMessageBox::Save);
      prepareModal(&box);
      switch (execDialog(&box)) {
      case QMessageBox::Save:
        if (!saveInPlaceDesign()) {
          return false;
        }
        break;
      case QMessageBox::Discard:
        break;
      default:
        return false;
      }
    }
    finishEditInPlace();
    if (m_inPlaceHolder) {
      return false; // it could not finish (a command is open)
    }
    // Not saved and not from a tab: dropped, as asked.
    m_inPlaceKept.reset();
    return true;
  }
  if (m_inPlaceKept && documentModified(**m_inPlaceKept)) {
    qInfo().noquote() << QStringLiteral("Save question: %1 (in place)").arg(fileNameOf(m_inPlaceKeptFile));
    QMessageBox box(QMessageBox::Warning, tr("MitCad"),
                    tr("Save the changes made in place to %1?").arg(fileNameOf(m_inPlaceKeptFile)),
                    QMessageBox::Save | QMessageBox::Discard | QMessageBox::Cancel, this);
    box.setInformativeText(tr("They were made in %1. Your changes will be lost if you don't save them.")
                               .arg(documentName()));
    box.button(QMessageBox::Save)->setText(tr("&Save"));
    box.button(QMessageBox::Discard)->setText(tr("&Don't Save"));
    box.setDefaultButton(QMessageBox::Save);
    prepareModal(&box);
    switch (execDialog(&box)) {
    case QMessageBox::Save:
      return saveInPlaceEdits();
    case QMessageBox::Discard:
      m_inPlaceKept.reset();
      return true;
    default:
      return false;
    }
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
          qInfo().noquote() << QStringLiteral("Edit in Place notice: %1").arg(notice.toString());
          self->showStatus(notice.toString(), NoticeLevel::Information);
        }
      },
      Qt::QueuedConnection);
}

void MainWindow::lendForInPlace(MainWindow* borrower) {
  m_inPlaceBorrower = borrower;
  setEnabled(false);
  if (m_locks != nullptr) {
    m_locks->setLent(true); // its lock held for the mode (mitcad#2389)
  }
  qInfo().noquote() << QStringLiteral("Edit in Place: %1 lent to %2").arg(documentName(), borrower->documentName());
  showStatus(tr("%1 is edited in place in %2. Finish there to edit it here again.")
                 .arg(documentName(), borrower->documentName()),
             NoticeLevel::Information);
}

void MainWindow::returnFromInPlace(rust::Box<Document> document) {
  // The stand-in goes with `document` at the end of this scope.
  std::swap(m_document, document);
  m_inPlaceBorrower = nullptr;
  setEnabled(true);
  if (m_locks != nullptr) {
    m_locks->setLent(false);
  }
  refreshScene();
  updateWindowTitle();
  updateActions();
  qInfo().noquote() << QStringLiteral("Edit in Place: %1 back in its tab").arg(documentName());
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
  return editor != nullptr && (editor->modelBusy() || editor->isModified());
}

bool MainWindow::endInPlaceFor(const QString& path, InPlaceEnd how) {
  MainWindow* editor = inPlaceEditorOf(path);
  if (editor == nullptr) {
    return false;
  }
  if (editor != this) {
    return editor->endInPlaceFor(path, how); // the borrower of this tab's design
  }
  // A request for the edit lock the mode holds was answered (mitcad#2397):
  // the mode ends as Finish ends it, saved first, its edits dropped, or kept
  // for the holder's Save (no answer; saved first with autosave on).
  const QString name = fileNameOf(m_inPlaceFile);
  if (!canChangeModel()) {
    showError(tr("%1 is not released: %2").arg(name, changeBlockedReason()));
    return false;
  }
  bool modified = false;
  try {
    modified = documentModified(idleDocument());
  } catch (const std::exception& e) {
    showError(tr("%1 is not released: %2").arg(name, errorText(e)));
    return false;
  }
  qInfo().noquote() << QStringLiteral("Edit in Place: ending for a lock request: %1 (%2, %3)")
                           .arg(name,
                                how == InPlaceEnd::Save      ? QStringLiteral("save")
                                : how == InPlaceEnd::Discard ? QStringLiteral("discard")
                                                             : QStringLiteral("keep"),
                                modified ? QStringLiteral("unsaved changes") : QStringLiteral("saved"));
  if (modified && (how == InPlaceEnd::Save || (how == InPlaceEnd::Keep && GeneralSettings::load().autosave))) {
    if (!saveInPlaceDesign() && how == InPlaceEnd::Save) {
      return false; // why is said; the mode goes on
    }
  }
  const bool fromTab = m_inPlaceTab != nullptr;
  finishEditInPlace();
  if (m_inPlaceHolder) {
    return false; // it could not finish (said)
  }
  if (how == InPlaceEnd::Discard && !fromTab && m_inPlaceKept && sameFile(m_inPlaceKeptFile, path)) {
    // Not saved, as asked: as Don't Save on closing drops them.
    dropKeptInPlaceEdits();
  }
  return true;
}

void MainWindow::dropKeptInPlaceEdits() {
  const QString name = fileNameOf(m_inPlaceKeptFile);
  m_inPlaceKept.reset();
  m_inPlaceKeptDigest.clear();
  qInfo().noquote() << QStringLiteral("Edit in Place: the unsaved changes made in place to %1 dropped").arg(name);
  showStatus(tr("The changes made in place to %1 were not saved. The assembly keeps what it took from them as one "
                "step, which Undo takes back.")
                 .arg(name),
             NoticeLevel::Information);
}

MainWindow::InPlaceWrite MainWindow::askInPlaceWrite(const QString& file, const QString& digest, bool canDrop) {
  const QString name = fileNameOf(file);
  MainWindow* tab = m_windowManager != nullptr ? m_windowManager->findByPath(file) : nullptr;
  const bool tabOpen = tab != nullptr && tab != this;
  // Changed on disk: what it has now is not what was read or last written
  // here (nothing to lose when it is gone).
  const bool changed = !tabOpen && !digest.isEmpty() && QFileInfo::exists(file) && digestOfFile(file) != digest;
  if (!tabOpen && !changed) {
    return InPlaceWrite::Write;
  }
  if (tabOpen && !canDrop) {
    qInfo().noquote() << QStringLiteral("Edit in Place: %1 is open in a tab of its own: not written").arg(name);
    showError(tr("%1 is open in a tab of its own: the changes made in place are not saved over it.").arg(name));
    return InPlaceWrite::Cancel;
  }
  qInfo().noquote() << QStringLiteral("Save question: %1 (in place, %2)")
                           .arg(name, tabOpen ? QStringLiteral("open in a tab") : QStringLiteral("changed on disk"));
  QMessageBox box(QMessageBox::Warning, tr("MitCad"),
                  tabOpen ? tr("%1 is open in a tab of its own.").arg(name)
                          : tr("%1 changed on disk after it was edited in place.").arg(name),
                  QMessageBox::NoButton, this);
  QPushButton* overwriteButton = nullptr;
  if (tabOpen) {
    box.setInformativeText(tr("The changes made to it in place in %1 are not saved over the design of its tab. "
                              "Don't Save drops them; %1 keeps what it took from them.")
                               .arg(documentName()));
  } else {
    box.setInformativeText(tr("Overwrite writes the changes made in place in %1 over what the file has now.")
                               .arg(documentName()));
    overwriteButton = box.addButton(tr("&Overwrite"), QMessageBox::DestructiveRole);
  }
  QPushButton* dropButton = canDrop ? box.addButton(tr("&Don't Save"), QMessageBox::DestructiveRole) : nullptr;
  QPushButton* cancelButton = box.addButton(QMessageBox::Cancel);
  box.setDefaultButton(cancelButton);
  prepareModal(&box);
  execDialog(&box);
  if (overwriteButton != nullptr && box.clickedButton() == overwriteButton) {
    qInfo().noquote() << QStringLiteral("Save question: %1 overwritten").arg(name);
    return InPlaceWrite::Write;
  }
  if (dropButton != nullptr && box.clickedButton() == dropButton) {
    return InPlaceWrite::Drop;
  }
  qInfo().noquote() << QStringLiteral("Save question: %1 canceled").arg(name);
  return InPlaceWrite::Cancel;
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
                               .arg(fileNameOf(path), window->documentName());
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
  if (modelBusy()) {
    qInfo().noquote() << QStringLiteral("Edit in Place: %1 not opened: %2 is busy with changes made in place to it")
                             .arg(name, documentName());
    error = tr("%1 has changes made in place to %2 that are not saved yet: try again when %1 is done computing.")
                .arg(documentName(), name);
    return false;
  }
  qInfo().noquote() << QStringLiteral("Save question: %1 (in place, before it opens in a tab)").arg(name);
  QMessageBox box(QMessageBox::Warning, tr("MitCad"),
                  tr("Save the changes made in place to %1 before it opens?").arg(name),
                  QMessageBox::Save | QMessageBox::Discard | QMessageBox::Cancel, this);
  box.setInformativeText(tr("They were made in %1 and are not saved yet. If you don't save them, %2 opens as it was "
                            "saved, and %1 keeps what it took from them.")
                             .arg(documentName(), name));
  box.button(QMessageBox::Save)->setText(tr("&Save"));
  box.button(QMessageBox::Discard)->setText(tr("&Don't Save"));
  box.setDefaultButton(QMessageBox::Save);
  prepareModal(&box);
  switch (execDialog(&box)) {
  case QMessageBox::Save:
    return saveInPlaceEdits();
  case QMessageBox::Discard:
    dropKeptInPlaceEdits();
    return true;
  default:
    qInfo().noquote() << QStringLiteral("Save question: %1 canceled").arg(name);
    return false;
  }
}

} // namespace mitcad
