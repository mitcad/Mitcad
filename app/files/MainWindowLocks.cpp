// SPDX-License-Identifier: MIT
// Edit locks in the window (mitcad#89): the lock controller of the open
// design (files/LockController.hpp) and the window's read-only mode. A
// read-only window refuses every edit where it passes rather than in each
// widget: the commands' availability (isAvailable: the ribbon, the menus,
// the command search and the shortcuts), the model commands
// (MainWindow::command, which every change of the document goes through:
// the browser, the timeline, the parameters, sketches, drags), the
// design's file (writeFile), sketch mode and command panels.
#include "../MainWindow.hpp"

#include <QApplication>
#include <QDir>
#include <QFileInfo>
#include <QMessageBox>
#include <QPushButton>
#include <QSet>
#include <QtLogging>

#include "../cloud/CloudController.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/SavedState.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "Autosave.hpp"
#include "DesignActivity.hpp"
#include "DiskChange.hpp"
#include "LiveController.hpp"
#include "LockController.hpp"
#include "ManufacturingServices.hpp"
#include "ProjectIndicator.hpp"
#include "RemoteController.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

void MainWindow::createLocks() {
  LockController::Host host;
  host.project = [this] { return m_project; };
  host.session = [this] { return m_autosave != nullptr ? m_autosave->session() : QString(); };
  // While a job computes the document it is not read: taken as changed.
  // Names the opening took from linked designs are no edit to save or keep
  // before the lock goes (mitcad#7823).
  host.modified = [this] { return modelBusy() || hasOwnChanges(); };
  host.autosaveOn = [] { return GeneralSettings::load().autosave; };
  host.canSaveNow = [this] { return m_mode == Mode::Idle && !m_session && !modelBusy(); };
  host.saveVersion = [this](const QString& message) {
    if (m_filePath.isEmpty() || modelBusy()) {
      return false;
    }
    return writeFile(m_filePath, message);
  };
  host.showVersion = [this](const QString& commit, QString& error) { return showLockedVersion(commit, error); };
  host.readOnlyChanged = [this] { readOnlyChanged(); };
  host.status = [this](const QString& message, bool error) {
    if (error) {
      showError(message);
    } else {
      showHint(message);
    }
  };
  host.saveAsCopy = [this] { saveAs(); };
  host.saveAsNewVersion = [this] { saveAsNewVersion(); };
  host.whenIdle = [this](std::function<void()> call) { whenIdle(m_locks, std::move(call)); };
  host.busy = [this] { return modelBusy(); };
  host.liveDetails = [this](const QString& root) { return m_live != nullptr ? m_live->details(root) : QString(); };
  // Requests for a lock that Edit in Place holds (mitcad#2397).
  host.inPlaceModified = [this](const QString& path) { return inPlaceModifiedFor(path); };
  host.endInPlace = [this](const QString& path, InPlaceEnd how) { return endInPlaceFor(path, how); };
  // Designs outside projects (mitcad#5170): a Community publication is
  // read-only already.
  host.locksFiles = [this] { return GeneralSettings::load().lockDesigns && !communityReadOnly(); };
  host.inform = [this](const QString& message, bool warning) {
    showStatus(message, warning ? NoticeLevel::Warning : NoticeLevel::Information);
  };
  host.readAgain = [this](QString& error) {
    if (m_filePath.isEmpty() || modelBusy() || m_mode != Mode::Idle || hasOwnChanges() || titleBlockChanged() ||
        diskStateOf(m_filePath, m_autosave->baseDigest()) != DiskState::Changed) {
      return false;
    }
    m_keepView = true;
    const QString path = m_filePath;
    const bool read = loadDesign(path, error);
    m_keepView = false;
    return read;
  };
  m_locks = new LockController(*this, *m_remote, *m_indicator, std::move(host), this);
  // What the user does in the window but its plain keys and clicks
  // (createActivity, mitcad#6378), and every rest of the 3D view.
  connect(m_activity, &DesignActivity::worked, m_locks, &LockController::activity);
  connect(m_activity, &DesignActivity::viewSettled, m_locks, &LockController::activity);
}

bool MainWindow::windowReadOnly() const {
  // A MitCad Cloud design held by someone else, or with the Reader right
  // only (mitcad#1957), is read-only as a git project's locked one; a
  // Community publication opened from the Start page is (mitcad#2978).
  return (m_locks != nullptr && m_locks->isReadOnly()) || (m_cloud != nullptr && m_cloud->isReadOnly()) ||
         communityReadOnly();
}

QString MainWindow::readOnlyReason() const {
  // A Community publication (mitcad#2978): what makes it editable.
  if (communityReadOnly()) {
    return tr("%1 is a Community publication, open read-only: Copy to My Projects makes a copy you can change.")
        .arg(m_communityOpen.title);
  }
  if (m_locks != nullptr && m_locks->isReadOnly()) {
    return m_locks->readOnlyReason();
  }
  return m_cloud != nullptr ? m_cloud->readOnlyReason() : QString();
}

bool MainWindow::readOnlyCommand(const CommandDef& def) {
  // The view's commands (also during commands) and inspections change no
  // design.
  if (def.duringCommands || def.inspect) {
    return true;
  }
  static const QSet<QString> allowed{
      QStringLiteral("file.new_project"),     QStringLiteral("file.open_project"),
      QStringLiteral("file.open_read_only"),  QStringLiteral("file.open_remote"),
      QStringLiteral("file.project_settings"), QStringLiteral("file.export"),
      QStringLiteral("file.version_history"), QStringLiteral("file.sync"),
      QStringLiteral("file.check_remote"),    QStringLiteral("file.remote_browser"),
      QStringLiteral("file.render_image"),    QStringLiteral("file.recover"),
      QStringLiteral("make.print3d"),         QStringLiteral("assemble.animate_joint"),
      QStringLiteral("tools.search"),         QStringLiteral("tools.shortcuts"),
      QStringLiteral("tools.libraries"),      QStringLiteral("tools.community_library"),
      QStringLiteral("tools.library_parts"),  QStringLiteral("tools.publish_library"),
      // Another design of the project (mitcad#145).
      QStringLiteral("file.new_design"),      QStringLiteral("file.new_with_preset"),
      // A copy in a project, as Save As writes one (mitcad#503).
      QStringLiteral("file.save_to_project"),
      // Drawings (mitcad#707): back from one, and a drawing written
      // without keeping it.
      QStringLiteral("drawing.close"), QStringLiteral("file.export_drawing"),
      // Another design of a project, as Open (mitcad#530).
      QStringLiteral("file.open_from_project"),
      // Printing changes no design (mitcad#1089).
      QStringLiteral("file.print"),
      // A script of the timeline, and the macro recorder, which records
      // what this window sends (mitcad#2245); Run Script changes the design.
      QStringLiteral("file.export_script"), QStringLiteral("tools.macro_record"),
      // Recent Commands opens the command search's dialog (mitcad#3492).
      QStringLiteral("tools.recent"),
      QStringLiteral("tools.macro_save"),
      // Close Project closes designs, as Close (mitcad#2628).
      QStringLiteral("file.close_project"),
      // The Library Manager and Submit to Community Library change the
      // user's libraries, never the design (mitcad#2776).
      QStringLiteral("tools.library_manager"), QStringLiteral("tools.submit_community_library"),
      // Export Drawing Pack reads the project's saved designs, never this
      // window's (mitcad#3493).
      QStringLiteral("file.export_drawing_pack"),
      // Wing Parts lists and writes files; its Nest… is off (mitcad#7785).
      QStringLiteral("solid.wing_parts"),
      // A pose keeps nothing (mitcad#5279): Pose Component…, and the Mode,
      // the window's own state, whose Joints and Full say how to start
      // editing.
      QStringLiteral("assemble.pose"), QStringLiteral("assemble.mode"), QStringLiteral("assemble.mode_play"),
      QStringLiteral("assemble.mode_joints"), QStringLiteral("assemble.mode_full"),
      QStringLiteral("assemble.mode_cycle"),
      // Opens the linked design in a tab of its own (mitcad#6574), as the
      // context menus do in a read-only window.
      QStringLiteral("assemble.open_linked_design"),
  };
  // Send to a manufacturing service writes a Zip, never the design
  // (mitcad#2043).
  if (manufacturingServiceOf(def.id) != nullptr) {
    return true;
  }
  return allowed.contains(def.id) || def.id.startsWith(QLatin1String("view.")) ||
         def.id.startsWith(QLatin1String("cloud.")) ||
         def.id.startsWith(QLatin1String("inspect.")) || def.id.startsWith(QLatin1String("help."));
}

bool MainWindow::readOnlyModelCommand(const QString& name) {
  // What changes no design: reading and computing it, its file's state,
  // the display state of this computer (isolation, the origin), the
  // section analyses shown (never saved over the file), exports. Command
  // checkpoints preserve or restore in-flight state, so an inspection's
  // async work and cancellation remain available after turning read-only.
  static const QSet<QString> allowed{
      QStringLiteral("recompute"),        QStringLiteral("update_links"),     QStringLiteral("mark_saved"),
      QStringLiteral("clear_cache"),      QStringLiteral("export"),           QStringLiteral("export_sketch"),
      QStringLiteral("set_isolation"),    QStringLiteral("set_origin_visible"), QStringLiteral("add_analysis"),
      QStringLiteral("edit_analysis"),    QStringLiteral("delete_analysis"),  QStringLiteral("rename_analysis"),
      QStringLiteral("set_analysis_visible"), QStringLiteral("merge_undo"),
      QStringLiteral("duplicate_analysis"), // mitcad#7237
      // The release the saved state is (mitcad#3548): the file's own state.
      QStringLiteral("set_version_release"),
      QStringLiteral("begin_command"),    QStringLiteral("restore_command"), QStringLiteral("discard_command"),
      // A Flat Pattern's drawing (mitcad#210), a drawing's file
      // (mitcad#707; one kept is only read).
      QStringLiteral("export_flat_pattern_dxf"), QStringLiteral("export_drawing"),
      QStringLiteral("export_bend_table"),
      // A cut sheet's file, as File › Print writes it (mitcad#1089), and
      // its cutting program (mitcad#2553).
      QStringLiteral("export_cut_sheet"), QStringLiteral("post_cut_sheet"),
      // The Center of Mass marker (mitcad#1094): display state, as the
      // origin's.
      QStringLiteral("add_center_of_mass"), QStringLiteral("set_center_of_mass_visible"),
      QStringLiteral("delete_center_of_mass"),
      // View › Show of the whole design (mitcad#1287): display state.
      QStringLiteral("set_view_show"),
      // The eyes of a component's folders (mitcad#1771): display state.
      QStringLiteral("set_folder_visible"),
      // Show Dimensions of a sketch's row (mitcad#1772): display state.
      QStringLiteral("set_sketch_dimensions_shown"),
      // A joint's eye (mitcad#4351): display state.
      QStringLiteral("set_joint_shown"),
      // An occurrence's Origin folder's eye (mitcad#6001): display state.
      QStringLiteral("set_occurrence_origin_visible"),
      // The timeline written as a script (mitcad#2245): read only.
      QStringLiteral("export_script"),
      // The Notebook written as a folder of Markdown files (mitcad#8137).
      QStringLiteral("export_notebook"),
      // Poses (mitcad#5279): for the session, never saved, no undo step;
      // and the window's movement level given to the model.
      QStringLiteral("pose_occurrence"), QStringLiteral("set_assembly_pose"),
      QStringLiteral("reset_assembly_pose"), QStringLiteral("pose_by_move"),
      QStringLiteral("pose_occurrences"), QStringLiteral("undo_pose"), QStringLiteral("redo_pose"),
      QStringLiteral("set_movement_level"),
      // The design's file name, the computed File name (mitcad#6006): the
      // window's own context, never saved.
      QStringLiteral("set_file_name"),
      // Whether the window asks before keeping a move off assembly
      // constraints (mitcad#5818): the window's own state.
      QStringLiteral("set_constraint_questions"),
      // A drawing's 2D drafting written as DXF (mitcad#4748): read only.
      QStringLiteral("drafting_export_dxf"),
      QStringLiteral("drafting_export_dwg"), // and as DWG (mitcad#8119)
      // Bodies packed for a manufacturing service (mitcad#2043).
      QStringLiteral("export_quote_package"),
      // A wing's parts written into a folder (mitcad#7785).
      QStringLiteral("export_wing_production"),
  };
  return allowed.contains(name);
}

bool MainWindow::refuseReadOnly(const QString& what) {
  // Read-only, or the Mode Play, which keeps no change (mitcad#5279).
  if (!keepsNoChange()) {
    return false;
  }
  qInfo().noquote() << QStringLiteral("%1: refused %2")
                           .arg(windowReadOnly() ? QStringLiteral("Read-only") : QStringLiteral("Mode Play"), what);
  showError(keepsNoChangeReason());
  return true;
}

void MainWindow::readOnlyChanged() {
  // The lock's timers report while a job computes the model too: the
  // panel cancelled and the actions' state, which read the document, wait
  // for the job's end (mitcad#888), once for any number of changes.
  if (modelBusy()) {
    if (!m_readOnlyChangePending) {
      m_readOnlyChangePending = true;
      whenIdle(this, [this] {
        m_readOnlyChangePending = false;
        readOnlyChanged();
      });
    }
    return;
  }
  const bool on = windowReadOnly();
  qInfo().noquote() << QStringLiteral("Read-only: %1%2")
                           .arg(on ? QStringLiteral("on") : QStringLiteral("off"),
                                on ? QStringLiteral(" (%1)").arg(logname::text(readOnlyReason())) : QString());
  if (on) {
    // Editing ends: a command panel open now is cancelled, a sketch
    // finished (its own model commands still pass: they put back what the
    // edit had rolled back).
    m_writeAnyway = true;
    cancelCommands(); // Measure's and the command set aside under it (mitcad#2769)
    if (m_mode == Mode::Sketch) {
      finishSketch();
    }
    if (m_mode == Mode::PickPlane) {
      cancel();
    }
    m_writeAnyway = false;
  }
  // The Mode drops to Play and comes back with editing (mitcad#5279).
  followMovementCeiling();
  updateActions();
  updateWindowTitle();
}

bool MainWindow::showLockedVersion(const QString& commit, QString& error) {
  if (m_filePath.isEmpty() || modelBusy() || m_mode != Mode::Idle) {
    error = tr("the window is busy");
    return false;
  }
  if (titleBlockChanged()) { // mitcad#6418
    error = tr("a title block is being edited");
    return false;
  }
  const QString file = m_filePath;
  const QString name = QFileInfo(file).fileName();
  const QByteArray path = file.toUtf8();
  const QByteArray id = commit.toUtf8();
  const DocumentMaker read = [&](ModelJob& job) {
    job.setStage(tr("Reading %1").arg(name));
    // From the fetched commit; the file in the folder stays as it is.
    const rust::Box<Project> project = open_project(rustStr(path));
    rust::Box<Document> document = load_version(*project, rustStr(id), rustStr(path));
    markSavedState(*document, name); // never throws (mitcad#4281)
    return document;
  };
  m_keepView = true;
  const bool shown = installDocument(name, file, read, error);
  m_keepView = false;
  if (shown) {
    // What Save compares with stays the file's.
    m_versionBase.reset();
  }
  return shown;
}

bool MainWindow::saveAsNewVersion() {
  if (m_filePath.isEmpty()) {
    return saveAs();
  }
  qInfo().noquote() << QStringLiteral("Save as New Version: %1 (read-only)").arg(m_filePath);
  m_writeAnyway = true;
  const bool saved = writeFile(m_filePath);
  m_writeAnyway = false;
  if (saved) {
    m_locks->changesSaved();
    showHint(tr("Saved %1 as a new version; someone else holds its edit lock, so Sync asks which version to keep.")
                 .arg(QFileInfo(m_filePath).fileName()));
  }
  return saved;
}

std::optional<bool> MainWindow::readOnlySave(bool closing) {
  if (!windowReadOnly()) {
    return std::nullopt;
  }
  if (!m_locks->keptChanges()) {
    // Nothing of the editing: what changed in the window (isolation,
    // section analyses) is not saved over the file.
    if (!closing) {
      refuseReadOnly(QStringLiteral("save"));
      return false;
    }
    return true;
  }
  const QString name = documentName();
  QMessageBox box(QMessageBox::Warning, tr("MitCad"),
                  closing ? tr("Keep your changes to %1?").arg(name)
                          : tr("%1 is read-only: someone else holds its edit lock.").arg(name),
                  QMessageBox::Cancel, this);
  // Outside projects there is no version to keep them as (mitcad#5170).
  const bool versions = !m_filePath.isEmpty() && m_locks->keepsAsVersion();
  box.setInformativeText(versions
                             ? tr("Save as Copy keeps them in a file of their own; Save as New Version records them as a "
                                  "version of %1 all the same, and Sync then asks which version to keep.")
                                   .arg(name)
                             : tr("Save as Copy keeps them in a file of their own."));
  QPushButton* copy = box.addButton(tr("Save as &Copy…"), QMessageBox::AcceptRole);
  QPushButton* version = !versions ? nullptr : box.addButton(tr("Save as New &Version"), QMessageBox::ApplyRole);
  QPushButton* discard = closing ? box.addButton(tr("&Don't Save"), QMessageBox::DestructiveRole) : nullptr;
  box.setDefaultButton(copy);
  prepareModal(&box);
  qInfo().noquote() << QStringLiteral("Read-only: unsaved changes of %1 asked about").arg(logname::design(name));
  execDialog(&box);
  if (box.clickedButton() == copy) {
    return saveAs();
  }
  if (version != nullptr && box.clickedButton() == version) {
    return saveAsNewVersion();
  }
  if (discard != nullptr && box.clickedButton() == discard) {
    return true;
  }
  return false;
}

} // namespace mitcad
