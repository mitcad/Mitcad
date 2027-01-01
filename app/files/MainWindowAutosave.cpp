// SPDX-License-Identifier: MIT
// Autosave (P8, Autosave.hpp): what the main window tells its autosave
// manager about the document. The window's own hooks are short: a new
// document (installDocument), one opened or saved (loadDesign,
// afterSaved), an imported design (startF3dImport) and Preferences.
//
// Recovery (P8c, Recovery.hpp): at start-up (main.cpp) and by File >
// Recover Designs, the work that sessions which did not end normally
// left; a document restored from it, and Save over its file.
#include "../MainWindow.hpp"
#include "../WindowManager.hpp"

#include <algorithm>
#include <cstddef>
#include <exception>
#include <functional>
#include <memory>
#include <utility>

#include <QByteArray>
#include <QCloseEvent>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLockFile>
#include <QMessageBox>
#include <QPointer>
#include <QPushButton>
#include <QTimer>
#include <QtLogging>

#include "../cloud/CloudController.hpp"
#include "../drawings/DrawingWorkspace.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/Json.hpp"
#include "../framework/ResultCache.hpp"
#include "../framework/SavedState.hpp"
#include "../view/ViewController.hpp"
#include "Autosave.hpp"
#include "DiskChange.hpp"
#include "F3dImport.hpp"
#include "LiveController.hpp"
#include "LockController.hpp"
#include "NewDesignMaterial.hpp"
#include "Recovery.hpp"
#include "RemoteController.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The state of `document` for a recovery copy written later, on any thread
// (mitcad#5863); `marker` where an open edit puts the timeline marker back.
std::function<QByteArray()> finishedDesign(const Document& document, int marker) {
  auto state = std::make_shared<rust::Box<RecoveryState>>(document.recovery_state(marker));
  return [state] {
    const rust::String json = (*state)->design_json();
    return QByteArray(json.data(), static_cast<qsizetype>(json.size()));
  };
}

} // namespace

void MainWindow::createAutosave() {
  m_autosave = new AutosaveManager(this);
  // The document is the worker's during a job; a sketch command's preview
  // is in the model until its panel closes, and is not the user's yet.
  m_autosave->blocked = [this] {
    if (modelBusy()) {
      return QStringLiteral("busy");
    }
    // Edit in Place (mitcad#2321): the window's document is the linked
    // design's, or a lent design's stand-in; not this design's recovery.
    if (m_inPlaceHolder || m_inPlaceBorrower) {
      return QStringLiteral("edit in place");
    }
    if (m_nativeUi && m_session) {
      return QStringLiteral("command");
    }
    if (m_session && m_session->previewApplied()) {
      return QStringLiteral("previewing");
    }
    return QString();
  };
  // The selection card's reads give way to any use of the document, and
  // modelBusy does not count them: the timer's look at the document stopped
  // them each time, and the window waited for that (mitcad#6488). They end
  // by themselves; the timer looks again then.
  m_autosave->waits = [this] { return m_documentSession->readsGiveWay(); };
  m_autosave->state = [this] {
    const QJsonObject document = queryObject({{QStringLiteral("query"), QStringLiteral("document")}});
    // Nothing to recover of what opening the file does again (mitcad#7823).
    return AutosaveManager::State{editedByUser(document),
                                  static_cast<quint64>(document.value(QStringLiteral("revision")).toInteger())};
  };
  m_autosave->snapshot = [this] {
    // An open edit is written as it will be when it ends: the marker back
    // where the edit restores it.
    const int marker = autosaveMarker();
    const Document& document = idleDocument();
    const rust::String json = marker >= 0 ? document.to_json_with_marker(static_cast<std::size_t>(marker))
                                          : document.to_json();
    return AutosaveManager::Snapshot{QByteArray(json.data(), static_cast<qsizetype>(json.size())),
                                     documentName(), m_filePath};
  };
  m_autosave->finished = [this] {
    return AutosaveManager::Finished{finishedDesign(idleDocument(), autosaveMarker()), documentName(), m_filePath};
  };
  // The results computed since the last save go to the result store with
  // each autosave (mitcad#1796): taken here with the snapshot, written on
  // the autosave's thread.
  m_autosave->results = [this]() -> std::function<QByteArray()> {
    if (resultStoreDirectory().isEmpty()) {
      return {};
    }
    auto taken =
        std::make_shared<rust::Box<ResultWrites>>(idleDocument().take_results_to_write(resultStoreMinMs()));
    if ((*taken)->count() == 0) {
      return {};
    }
    return [taken] {
      const rust::String json = (*taken)->write_taken();
      return QByteArray(json.data(), static_cast<qsizetype>(json.size()));
    };
  };
  // The design's own file, watched for other programs' changes.
  createFileWatch();
  m_autosave->resultsStored = [this](const QByteArray& json) {
    reportStored({}, QJsonDocument::fromJson(json).object());
  };
  m_sourceAutosave = new AutosaveManager(this);
  m_sourceAutosave->blocked = [this] {
    if (modelBusy() || m_session || (!m_inPlaceHolder && !m_inPlaceKept)) {
      return QStringLiteral("source unavailable");
    }
    return QString();
  };
  m_sourceAutosave->waits = m_autosave->waits;
  m_sourceAutosave->state = [this] {
    const Document& source = m_inPlaceHolder ? *m_document : **m_inPlaceKept;
    const QByteArray request = compactJson({{QStringLiteral("query"), QStringLiteral("document")}});
    const QJsonObject info = parseObject(source.query(rustStr(request)));
    return AutosaveManager::State{editedByUser(info),
                                  static_cast<quint64>(info.value(QStringLiteral("revision")).toInteger())};
  };
  m_sourceAutosave->snapshot = [this] {
    const Document& source = m_inPlaceHolder ? *m_document : **m_inPlaceKept;
    const QString path = m_inPlaceHolder ? m_inPlaceFile : m_inPlaceKeptFile;
    const int marker = m_inPlaceHolder ? autosaveMarker() : -1;
    const rust::String data = marker >= 0 ? source.to_json_with_marker(static_cast<std::size_t>(marker))
                                         : source.to_json();
    return AutosaveManager::Snapshot{QByteArray(data.data(), static_cast<qsizetype>(data.size())),
                                     QFileInfo(path).fileName(), path};
  };
  m_sourceAutosave->finished = [this] {
    const Document& source = m_inPlaceHolder ? *m_document : **m_inPlaceKept;
    const QString path = m_inPlaceHolder ? m_inPlaceFile : m_inPlaceKeptFile;
    return AutosaveManager::Finished{finishedDesign(source, m_inPlaceHolder ? autosaveMarker() : -1),
                                     QFileInfo(path).fileName(), path};
  };
  // The state after each finished change is kept in memory (mitcad#5863).
  connect(m_documentSession, &DocumentSession::changed, this, &MainWindow::holdRecoveryState);
  // Save new designs at once in (mitcad#8218): the untitled design's file.
  connect(m_documentSession, &DocumentSession::changed, this, &MainWindow::saveNewDesignAtFirstChange);
  m_autosave->apply(GeneralSettings::load());
  m_sourceAutosave->apply(GeneralSettings::load());
  m_viewController->generalChanged = [this] {
    const GeneralSettings settings = GeneralSettings::load();
    m_autosave->apply(settings);
    m_sourceAutosave->apply(settings);
    applyCacheSettings(); // the result store (P7d)
    m_remote->settingsChanged(); // the git program, remote checks (P12 remote)
    // Lock designs outside projects (mitcad#5170) and Idle after
    // (mitcad#6378): every window's design.
    const QList<MainWindow*> windows = m_windowManager != nullptr ? m_windowManager->windows() : QList<MainWindow*>{this};
    for (MainWindow* window : windows) {
      window->m_workTime.setIdleAfter(settings.idleMilliseconds());
      window->newDesignNameChanged(settings.newDesignName);
      if (window->m_locks != nullptr) {
        window->m_locks->fileLocksChanged();
      }
    }
  };
  // After the dialog's OK or Apply has run: the untitled design may start
  // again.
  m_viewController->newDesignUnitsChanged = [this] {
    QTimer::singleShot(0, this, [this] { newDesignUnitsChanged(); });
  };
  // Default material (mitcad#6570): Preferences, Restore Defaults, an
  // import, and the Materials manager's Use for New Designs.
  connect(&NewDesignMaterialNotifier::instance(), &NewDesignMaterialNotifier::changed, this,
          [this] { QTimer::singleShot(0, this, [this] { newDesignUnitsChanged(); }); });
  // Lost as this window's own design was made: said once it shows.
  QTimer::singleShot(0, this, &MainWindow::showNewDesignMaterialNotice);
}

int MainWindow::autosaveMarker() const {
  if (m_sketchRestoreMarker >= 0) {
    return m_sketchRestoreMarker; // editing a sketch, also in a command of it
  }
  return m_session ? m_session->restoresMarker() : -1;
}

// ---------------------------------------------------------------------------
// Recovery

void MainWindow::writeRecoveryCopy(bool ending) {
  if (m_autosave != nullptr) {
    m_autosave->writeNow(ending);
  }
  // A design edited in place here has a recovery of its own.
  if (m_sourceAutosave != nullptr && (m_inPlaceHolder || m_inPlaceKept)) {
    m_sourceAutosave->writeNow(ending);
  }
}

void MainWindow::holdRecoveryState() {
  // An open command's panel may have a preview in the model, and says so
  // only once it is applied: the state before the command stays until the
  // command ends (its refresh comes here again).
  if (m_autosave == nullptr || m_session || modelBusy()) {
    return;
  }
  const QJsonObject& document = m_documentSession->documentInfo();
  m_autosave->holdState({editedByUser(document),
                         static_cast<quint64>(document.value(QStringLiteral("revision")).toInteger()),
                         autosaveMarker()});
  // A design edited in place here has a recovery of its own.
  if (m_sourceAutosave != nullptr && (m_inPlaceHolder || m_inPlaceKept)) {
    try {
      AutosaveManager::State source = m_sourceAutosave->state();
      source.marker = m_inPlaceHolder ? autosaveMarker() : -1;
      m_sourceAutosave->holdState(source);
    } catch (const std::exception& e) {
      // Nothing may leave a slot; the next change tries again.
      qWarning().noquote() << QStringLiteral("Recovery state not kept: %1").arg(logname::text(errorText(e)));
    }
  }
}

void MainWindow::writeRecoveryCopiesAfterGraphicsReset() {
  const QList<MainWindow*> windows =
      m_windowManager != nullptr ? m_windowManager->windows() : QList<MainWindow*>{this};
  // Every window's 3D view finds the same reset, and a view that is lost
  // comes here again: the copies once for it, unless a design changed since
  // or its copy failed (mitcad#5863).
  static QElapsedTimer last;
  const bool written = std::all_of(windows.begin(), windows.end(), [](const MainWindow* window) {
    return (window->m_autosave == nullptr || window->m_autosave->copyCurrent()) &&
           (window->m_sourceAutosave == nullptr || window->m_sourceAutosave->copyCurrent());
  });
  if (written && last.isValid() && last.elapsed() < 10000) {
    return;
  }
  last.start();
  qInfo().noquote() << QStringLiteral("Graphics reset: writing the recovery copy of %1 open design(s)")
                           .arg(windows.size());
  for (MainWindow* window : windows) {
    window->writeRecoveryCopy(false);
  }
}

void MainWindow::closeForSessionEnd(QCloseEvent* event) {
  // A command's preview is not the user's yet (autosave writes none): it
  // goes first, as at every close; an open edit is written as it ends.
  cancelCommands();
  // A title block being edited goes into the design, as with Done, and so
  // into its recovery copy: nothing can be asked now (mitcad#6418).
  if (!modelBusy() && drawingOpen() && !m_drawingWorkspace->keepTitleBlock()) {
    qInfo().noquote() << QStringLiteral("Session end: the title block being edited was not kept");
  }
  writeRecoveryCopy(true);
  if (modelBusy()) {
    // The job's design cannot be written: the last autosave stays its
    // recovery copy; the window closes when the job is back (runJob).
    event->ignore();
    m_closePending = true;
    m_documentSession->cancelJob();
    qInfo().noquote() << QStringLiteral("Session ends while computing: cancelling");
    return;
  }
  qInfo().noquote() << QStringLiteral("Session end closes %1 without asking").arg(logname::design(documentName()));
  // What a normal close releases, without waiting for answers.
  m_locks->sessionEnding();
  m_cloud->windowClosing();
  m_remote->shutDown(false);
  m_live->shutDown();
  letExportOnSaveGo(); // a save's exports are not waited for (mitcad#7241)
  event->accept();
  if (m_windowManager != nullptr) {
    m_windowManager->windowClosed(this);
  }
}

void MainWindow::recoverAtStart() {
  if (m_import) {
    // An .f3d design given at start-up comes in first; then the question.
    connect(
        m_import.data(), &F3dImport::finished, this,
        [this] { QTimer::singleShot(0, this, [this] { recoverDocuments(true); }); }, Qt::SingleShotConnection);
    return;
  }
  recoverDocuments(true);
}

void MainWindow::recoverDocuments(bool atStart) {
  const QPointer<MainWindow> owner(this);
  const QPointer<WindowManager> manager(windowManager());
  const bool managed = !manager.isNull();
  if (modelBusy() || m_import) {
    showError(tr("Recover Designs waits until the design is computed or imported."));
    return;
  }
  std::vector<RecoverableSession> sessions = findRecoverable(m_autosave->directory(), m_autosave->session());
  if (sessions.empty()) {
    qInfo().noquote() << QStringLiteral("Recovery: none");
    if (!atStart) {
      sheetInformation(this, tr("Recover Designs"), tr("There are no unsaved changes to recover."));
    }
    return;
  }
  qInfo().noquote() << QStringLiteral("Recovery: %1 document(s) found").arg(sessions.size());
  if (atStart) {
    // The Start action does not run after it (mitcad#3546).
    m_recoveryOfferedAtStart = true;
  }
  for (const RecoverableSession& session : sessions) {
    qInfo().noquote() << QStringLiteral("Recoverable %1").arg(session.describe());
  }
  const std::vector<std::size_t> chosen = askRecovery(this, sessions, atStart);
  if (!owner || (managed && !manager)) return;
  if (chosen.empty()) {
    if (!sessions.empty()) {
      qInfo().noquote() << QStringLiteral("Recovery: later, %1 document(s) kept").arg(sessions.size());
    }
    return;
  }
  bool reused = false;
  for (std::size_t index : chosen) {
    if (!owner || (managed && !manager)) break;
    if (index >= sessions.size() || sessions[index].damaged()) continue;
    RecoverableSession& session = sessions[index];
    QString inPlaceError;
    if (!session.path.isEmpty() && !settleInPlaceForOpen(session.path, inPlaceError)) {
      if (!inPlaceError.isEmpty()) {
        showError(inPlaceError);
      }
      continue;
    }
    QPointer<MainWindow> target;
    if (manager && !session.path.isEmpty()) target = manager->findByPath(session.path);
    if (!target && !reused && !owner->designOpen()) {
      target = owner;
      reused = true;
    }
    const bool created = !target && manager;
    if (created) target = manager->createWindow(false, owner);
    if (!owner || (managed && !manager)) break;
    if (!target) {
      if (managed) continue;
      // A standalone host without a process window manager can restore
      // one design; never replace a design just restored with another.
      if (reused) break;
      target = owner;
      reused = true;
    }
    const bool restored = target->restoreRecovered(session);
    if (!owner || (managed && !manager)) break;
    if (!target) continue;
    if (restored) {
      if (manager) manager->present(target);
    } else if (created && manager && !target->designOpen()) {
      manager->closeWindow(target);
    }
  }
  // Unselected or failed sessions keep their files; only the locks go.
}

bool MainWindow::restoreRecovered(RecoverableSession& session) {
  const QPointer<MainWindow> owner(this);
  const QString name = session.document;
  const bool saved = maybeSave();
  if (!owner) return false;
  if (!saved) {
    qInfo().noquote() << QStringLiteral("Recovery of %1 cancelled").arg(logname::design(name));
    return false;
  }
  QFile file(session.designFile());
  QByteArray json;
  if (file.open(QIODevice::ReadOnly)) {
    json = file.readAll();
  }
  QString error;
  if (json.size() != session.size || fileDigest(json) != session.digest) {
    error = tr("The autosaved file %1 is not as it was written.").arg(QDir::toNativeSeparators(file.fileName()));
  }
  const QString path = session.path;
  QJsonArray messages;
  QJsonArray unread; // the linked files not read (mitcad#7827)
  // On the worker, as a design file is opened: read, its links followed
  // when it has a file (relative to it), computed by installDocument. Not
  // marked saved: its changes are in no file yet.
  const DocumentMaker read = [&](ModelJob& job) {
    job.setStage(tr("Reading the recovered %1").arg(name));
    rust::Box<Document> document = load_document(rustStr(json));
    if (!path.isEmpty()) {
      // What its file has that this MitCad did not read (fields a newer
      // MitCad wrote, mitcad#1132; a CAM section it could not read,
      // mitcad#2581) is not in the autosaved text: kept from the file, so
      // that Save over it asks first and an agent's save is refused, as
      // for the design opened from it (mitcad#2587). A file that cannot be
      // read for it does not keep the work from being recovered.
      try {
        document->command(rustStr(compactJson(
            {{QStringLiteral("cmd"), QStringLiteral("keep_fields_not_read")}, {QStringLiteral("path"), path}})));
      } catch (const std::exception& e) {
        qWarning().noquote() << QStringLiteral("Unknown fields not read: %1").arg(logname::text(errorText(e)));
      }
      const QByteArray links = compactJson({{QStringLiteral("cmd"), QStringLiteral("update_links")},
                                            {QStringLiteral("base"), QFileInfo(path).absolutePath()}});
      useResultStore(*document, QFileInfo(path).fileName());
      const AttachedJob attached(*document, job);
      const QJsonObject followed = parseObject(document->command(rustStr(links)));
      messages = followed.value(QStringLiteral("messages")).toArray();
      unread = followed.value(QStringLiteral("unread_files")).toArray();
      reportLinkedDesigns(followed, name);
    }
    return document;
  };
  if (error.isEmpty()) {
    const bool installed = installDocument(name, path, read, error);
    if (!owner) return false;
    if (!installed && error.isEmpty()) {
      // Cancelled: the window's document stays, the session for later.
      qInfo().noquote() << QStringLiteral("Recovering %1 cancelled").arg(logname::design(name));
      showHint(tr("Recovering %1 canceled; it can be recovered later.").arg(name));
      return false;
    }
  }
  if (!error.isEmpty()) {
    const QString message = tr("Could not recover %1:\n%2").arg(name, error);
    qWarning().noquote() << QStringLiteral("Recovery of %1 failed: %2")
                                .arg(logname::design(name), logname::text(error));
    sheetWarning(this, tr("Recover Designs"), message);
    return false;
  }
  // The document is the one it was; its file, if any, is still to be
  // written. The earlier session's files stay until this one has written it.
  if (path.isEmpty()) {
    m_documentName = name;
  } else {
    m_recoveredDigest = session.baseDigest;
  }
  m_autosave->recovered({session.baseDigest, session.baseSha256}, session.session, std::move(session.lock));
  m_autosave->saveSoon();
  updateWindowTitle();
  for (const QJsonValue& message : std::as_const(messages)) {
    qInfo().noquote() << logname::text(agentText(message.toString())); // the agents' detail (mitcad#3920)
  }
  qInfo().noquote() << QStringLiteral("Recovered %1 from autosave of %2")
                           .arg(logname::design(name), session.savedAt.toString(Qt::ISODate));
  showHint(tr("Recovered %1. Its changes are not saved yet.").arg(name));
  // The linked files read again (mitcad#1416), after the hint.
  showLinkMessages(messages, unread);
  // What its file has that this MitCad did not read, as on opening it
  // (mitcad#2587).
  if (!path.isEmpty()) {
    warnUnknownFields();
  }
  return true;
}

std::optional<bool> MainWindow::settleOwnFile(OverwriteConsent& consent, bool compares, VersionRecord* required) {
  for (;;) {
    // Save as New Version writes a read-only window's file all the same.
    if (!m_writeAnyway) {
      const bool wasReadOnly = windowReadOnly();
      // Another MitCad may have taken a design outside projects over a
      // moment ago; this window turns read-only then, and says why.
      const bool ours = m_locks == nullptr || m_locks->confirmFileLock();
      if (!ours || windowReadOnly()) {
        if (wasReadOnly) {
          refuseReadOnly(QStringLiteral("writing %1").arg(m_filePath));
        }
        if (required != nullptr) {
          required->failure = readOnlyReason();
        }
        return std::nullopt;
      }
    }
    if (!compares) {
      return true;
    }
    const bool recovered = m_recoveredDigest.has_value();
    const DiskLook look = lookAtDisk(m_filePath, recovered ? *m_recoveredDigest : m_autosave->baseDigest(),
                                     m_cloud->holds(m_filePath));
    if (consent.covers(look)) {
      consent.goesOver(look, m_autosave->baseSha256());
      return true;
    }
    const std::optional<bool> overwrite = askOverwrite(recovered, look.state == DiskState::Changed);
    if (!overwrite || !*overwrite) {
      return overwrite;
    }
    consent.give(look);
  }
}

std::optional<bool> MainWindow::askOverwrite(bool recovered, bool compared) {
  const QString name = documentName();
  if (compared) {
    qInfo().noquote() << QStringLiteral("Save conflict: %1 changed since it was opened").arg(m_filePath);
  } else {
    qInfo().noquote() << QStringLiteral("Save conflict: %1 could not be compared").arg(m_filePath);
  }
  QString text;
  QString details;
  if (recovered) {
    text = compared ? tr("%1 has changed since the recovered design was opened from it.").arg(name)
                    : tr("Could not compare %1 with the file the recovered design was opened from.").arg(name);
    details = tr("Overwrite the file with the recovered design, or save the recovered design "
                 "as another file?");
  } else {
    text = compared ? tr("%1 has changed since you opened it.").arg(name)
                    : tr("Could not compare %1 with the file you opened.").arg(name);
    details = compared ? tr("Another program or another MitCad changed the file. Overwrite replaces those changes "
                            "with your design; Save As keeps both.")
                       : tr("Another program or another MitCad may have changed the file. Overwrite replaces it "
                            "with your design; Save As keeps both.");
  }
  QMessageBox box(QMessageBox::Warning, tr("MitCad"), text, QMessageBox::NoButton, this);
  box.setInformativeText(details);
  QPushButton* overwrite = box.addButton(tr("&Overwrite"), QMessageBox::DestructiveRole);
  QPushButton* another = box.addButton(tr("Save &As…"), QMessageBox::AcceptRole);
  box.addButton(QMessageBox::Cancel);
  box.setDefaultButton(another);
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() == overwrite) {
    qInfo().noquote() << QStringLiteral("Save conflict: overwrite");
    return true;
  }
  if (box.clickedButton() == another) {
    qInfo().noquote() << QStringLiteral("Save conflict: save as");
    return false;
  }
  qInfo().noquote() << QStringLiteral("Save conflict: cancelled");
  return std::nullopt;
}

} // namespace mitcad
