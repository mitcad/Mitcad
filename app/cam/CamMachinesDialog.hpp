// SPDX-License-Identifier: MIT
#pragma once

// A machine's page of the CNC Libraries window (mitcad#7226: Machines and
// Tools…, Machine Library…): Machines and Tools… of the CNC group (mitcad#1013, app/COMMANDS.md "The
// CNC group"): the design's machines with their tool libraries (owner
// 12.11.2026: a tool library per machine in the user's settings, with a
// copy in the project). A machine is added, edited and deleted; its tools
// are added, edited and deleted (number, name, shape, diameters, shank
// diameter, flute length, stick-out, holder, speeds and feeds); a machine
// is imported from the user's or the project's machine library and saved
// back to either. New Machine… makes a milling machine or a lathe
// (mitcad#2230); a lathe's Edit Machine… shows its turret and chuck and its
// travel and keep-out zones in the lathe's axes. The lathe's tools have
// their own fields and kinds (turning, boring, grooving, parting,
// threading), with the turret station as the number. Every change is
// one model command and undo step (`cam_machine_put`, `cam_tool_put`, …).
// The window reads the design again after each. "Default for new setups"
// (mitcad#2805) saves the selected machine to your library and keeps its
// id there in the settings: New Setup copies it into a design without a
// copy of it and starts with it.
//
// The libraries edited in place (mitcad#2839, GitHub mitcad/Mitcad#902),
// also with no design open: a dialog on your library or the project's
// (`Host::library`), whose machines and tools are written to the library's
// files at once (no undo; deletes ask first), each change naming the
// version it read. Designs that copied a machine keep their own copies. The
// window's list (CamLibraryPanel) chooses the machine and its place.
//
// The tool table (both windows; CamToolTable.cpp): searched and filtered by
// shape, sorted by any column (lengths by value), its columns chosen and
// remembered; several tools selected at once are copied (also as a table a
// spreadsheet takes), pasted, duplicated, copied or moved to another
// machine (of this window, the design or a library, or dragged onto one in
// the list), renumbered with a preview, edited together and deleted. Tools
// keep their numbers where those are free, else take the next free ones;
// a number operations still use is never given away silently, and
// deleting, moving away or renumbering a tool an operation uses shows those
// operations first (a renumbered tool takes them along). A bulk change is
// one undo step in a design (`cam_machines_put`). Tools and whole machines
// are written to files (MitCad's own, CSV) and read back, as are the
// milling tools of a tool library's JSON or .tools file.

#include <functional>
#include <optional>
#include <utility>

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QString>
#include <QStringList>

class QCheckBox;
class QComboBox;
class QEvent;
class QLabel;
class QLineEdit;
class QListWidget;
class QMenu;
class QPoint;
class QPushButton;
class QTreeWidget;
class QWidget;

namespace mitcad {

class CamMachinesDialog : public QDialog {
  Q_OBJECT

public:
  // What the window works through: the model's queries (throwing when
  // refused), its commands (false when refused, `lastError` then says why
  // in words), the project's folder (empty outside a project) and lengths
  // in the design's unit to read, for the tool table (lengthToRead).
  struct Host {
    std::function<QJsonValue(const QJsonObject& query)> query;
    std::function<bool(const QJsonObject& command, QJsonObject* result)> run;
    std::function<QString()> lastError;
    std::function<QString(double millimetres)> lengthText;
    // The unit of lengthText and of a bare number typed into `query`'s
    // expressions: feeds and labels are in it too (mitcad#6456).
    QString lengthUnit = QStringLiteral("mm");
    QString projectFolder;
    // Empty: the design's machines. `user` or `project`: that machine
    // library, edited in place (`cam_library_put`, …; mitcad#2839).
    QString library;
    // Whether a design stands behind `query` and `run`. Without one (Tools
    // › Libraries › Machine Library… with no design open, or over a sketch)
    // the window shows a library and offers nothing of a design's.
    bool design = true;
  };

  CamMachinesDialog(Host host, QWidget* parent = nullptr);
  ~CamMachinesDialog() override;

  // Reads the design's machines again, keeping the one selected.
  void refresh();
  // Selects a machine by its id (none when it is not there).
  void selectMachine(const QString& id);

  // The machine tool table behind the Tools tab (ML2), itself never shown
  // (actFor, fillToolsMenu).
  void embedInLibraries();
  // A library window shown on `library` ("user", "project", or "examples",
  // MitCad's own, to read only).
  void showLibrary(const QString& library) { switchLibrary(library); }

  // As the page of the CNC Libraries window's Machines tab (mitcad#7226):
  // the tab's list chooses the machine and its place (showListed) and its
  // buttons make, name, copy and delete it, with the functions below; the
  // machine's settings, its tools and its files stay here. machinesRead
  // after every reading: a command here may have made or taken one.
  void embedAsPage();
  // Shows the machine `id` of `library` (empty: the design); false when it
  // is not there.
  bool showListed(const QString& library, const QString& id);
  QString shownMachine() const { return currentMachine(); }
  QString shownLibrary() const { return m_host.library; }
  void createMachine() { newMachine(); }
  void duplicateShown() { duplicateMachine(); }
  void deleteShown() { deleteMachine(); }
  void addShownToDesign() { addToDesign(); }
  void saveShown(const QString& library) { saveMachine(library); }
  void importFile() { importMachineFile(); }
  // Gives the machine shown another name; false when refused (said).
  bool renameShown(const QString& name);
  // The tool table: its rows are dragged onto the tab's list, and
  // transferTo copies or moves the tools selected in it.
  QTreeWidget* toolTable() const { return m_tools; }

  // The tool table's jobs for the Tool Library's crib and design views
  // (ML2), this window kept hidden: the machine `machine` shown (read
  // again) and `numbers` taken as the tools selected until the next call.
  void actFor(const QString& machine, const QList<int>& numbers);
  // Duplicate, Copy, Paste, Copy to / Move to Machine and Renumber… of
  // the tools given to actFor, then the files: Import Tools from File…,
  // Export to a file and to a spreadsheet. toolsChanged after each.
  void fillToolsMenu(QMenu* menu);
  void copyGiven() { copyTools(); }
  void pasteGiven() {
    pasteTools();
    emit toolsChanged();
  }
  // Copies (`move`: moves) the tools given to actFor to the machine `to`
  // of the library `library` (empty: the design); false when there is no
  // such place.
  bool transferTo(const QString& library, const QString& to, bool move);

signals:
  // The tools of the machine `machine` asked for: of the library
  // `library`, or (empty) of the design.
  void toolsWanted(const QString& library, const QString& machine);
  // A job of fillToolsMenu or transferTo has run: the tools may differ.
  void toolsChanged();
  // The machines were read again.
  void machinesRead();

public:

  // The default machine for new setups (mitcad#2805): its id in your
  // library, kept in the settings (`cam/defaultMachine`); empty: none.
  static QString defaultMachine();
  static void setDefaultMachine(const QString& id);

public:
  // Inside the Libraries window, Escape and Close close that window, not
  // this tab.
  void reject() override;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  bool m_embedded = false; // a tab of the Libraries window (embedInLibraries)
  // Where tools can go (Copy to Machine, Move to Machine): this window's
  // machines, the design's, or a library's, each through its own host.
  struct Place {
    QString label;
    Host host;
    bool same = false; // this window's own
  };

  QString currentMachine() const;
  QJsonObject machineJson(const QString& id) const;
  int currentTool() const;
  void showMachine();
  void newMachine();
  void editMachine();
  // A machine's keep-out zones, or (`sub`, mitcad#2392) the zones moving
  // with a lathe's sub-spindle, their Z from its jaws' face. On a lathe
  // with a Y axis (`latheY`, asked as each zone is shown or edited,
  // mitcad#2412) their Y too, both ends empty: not limited in Y.
  QWidget* machineZonesPage(QDialog* dialog, QJsonArray& zones, bool lathe, bool sub = false,
                            std::function<bool()> latheY = {});
  std::optional<QJsonObject> askZone(QDialog* parent, QJsonObject zone, bool lathe, bool sub = false,
                                     bool latheY = false);
  void deleteMachine();
  void importMachine();
  void saveMachine(const QString& library);
  // Default for new setups ticked (the selected machine saved to your
  // library as it is now and made the default) or cleared (no default);
  // in your library's window the entry itself is made the default.
  void setDefault(bool on);
  void addTool();
  QString designCuttingGroup(const QString& machineId) const;
  QList<std::pair<QString, QString>> designMaterials() const;
  void editTool();
  void deleteTool();

  // The libraries (mitcad#2839).
  bool inLibrary() const { return !m_host.library.isEmpty(); }
  // MitCad's own machines: shown, copied from, never changed.
  bool readOnly() const { return m_host.library == QStringLiteral("examples"); }
  // A library window shown on the other library.
  void switchLibrary(const QString& library);
  // In a library window: a copy of the machine under a new id, and the
  // machine copied into the design (`cam_machine_from_library`).
  void duplicateMachine();
  void addToDesign();

  // The tool table (CamToolTable.cpp).
  // The selected tools' numbers in the table's order (rows the search
  // hides left out); `all`: every tool shown when none is selected.
  QList<int> selectedTools(bool all = false) const;
  void filterTools();
  void updateToolButtons();
  void fillToolMenu(QMenu* menu, bool context);
  void showHeaderMenu(const QPoint& at);
  void saveTable() const;
  // Sets the table's headings for `kind`, its columns restored once.
  void setTableKind(const QString& kind, const QStringList& labels);
  void copyTools();
  void pasteTools();
  void duplicateTools();
  void renumberTools();
  void editTools(); // several tools' common values at once
  // Copies (`move`: moves) the selected tools to the machine `machine` of
  // `place`: the destination written first, so that a refusal leaves the
  // source as it was; in a design both machines in one undo step.
  void transferTools(const Place& place, const QString& machine, bool move);
  // Adds `tools` to the machine `id` of `place` (`cam_tools_place`): each
  // keeps its number when free there, else takes the next free one, never
  // a number operations there wait for; tools the machine cannot take are
  // left out. Says what changed when something was renumbered or left out
  // (`what`: "Pasted"…; `skipped`: lines already left out, a file's). The
  // numbers the tools had and have there; none when nothing was added.
  std::optional<QList<std::pair<int, int>>> addTools(const Place& place, const QString& id, const QJsonArray& tools,
                                                     const QString& what, bool tellRenumbered = true,
                                                     const QStringList& skipped = {});
  // The operations of the design's setups on the machine shown that use
  // any of `numbers` (`cam_tool_uses`), one line each; none in a library.
  QStringList operationsUsing(const QList<int>& numbers) const;
  // The numbers operations on a machine of `host` use that no tool has.
  static QList<int> waitingNumbers(const Host& host, const QString& machine);
  // Shows the operations that use any of `numbers` and asks `question`
  // (after `intro`); true when none use them or the user agrees.
  bool operationsAllow(const QList<int>& numbers, const QString& intro, const QString& question);
  // The machine shown with `tools` in place of its own, as one command
  // (`cam_machine_put`: one undo step, one library version).
  bool putTools(const QString& id, const QJsonArray& tools, const QString& what, const QString& action);
  // Machines put together: in a design one `cam_machines_put` (one undo
  // step, the operations following `renumbered` tools, those waiting for
  // a number of `taken` taking the tool given it); in a library one file
  // after another. `done`: how many were written.
  bool putMachines(const QJsonArray& machines, const QJsonArray& renumbered, const QString& what,
                   const QString& action, int* done = nullptr, const QList<int>& taken = {});
  QList<Place> places() const;
  void exportTools(bool csv);
  void exportMachine();
  void importTools();
  void importMachineFile();
  // The text of a file of the machine's tools (`cam_tools_export`); empty
  // when refused (said).
  QString exportText(const QJsonObject& machine, const QList<int>& numbers, const QString& format);

  // A model command; on refusal a warning with `what` ("Could not …") and
  // the model's reason, logged "CAM machines: <log> refused: <reason>".
  bool run(const QJsonObject& command, const QString& what, const QString& action, QJsonObject* result = nullptr);
  // An expression of a length (or, with `angle`, an angle) in millimetres
  // (degrees), evaluated by the design; none when it is not one.
  bool evaluate(const QString& text, const QString& kind, double* value) const;
  // A field's length in millimetres: the stored one when the field is left
  // as showLength (CamMachinesShared.hpp) showed it, else as evaluated.
  bool readLength(const QLineEdit* edit, double* value) const;
  // Shows a line under the table: what the last tool command did.
  void tell(const QString& said);

  // The window's host: in a library window, the library's (libraryHost in
  // CamMachinesShared.hpp); `m_design` the one given.
  Host m_host;
  Host m_design;
  QJsonArray m_machines; // the `cam_machines` query's
  QJsonArray m_dialects; // the `cam_dialects` query's
  QListWidget* m_list = nullptr;
  QLabel* m_listLabel = nullptr;
  QLabel* m_summary = nullptr;
  QTreeWidget* m_tools = nullptr;
  QPushButton* m_importLibrary = nullptr;
  QPushButton* m_editMachine = nullptr;
  QPushButton* m_deleteMachine = nullptr;
  QPushButton* m_saveMachine = nullptr;
  QPushButton* m_duplicateMachine = nullptr;
  QPushButton* m_addToDesign = nullptr;
  QCheckBox* m_default = nullptr;
  QPushButton* m_addTool = nullptr;
  QPushButton* m_editTool = nullptr;
  QPushButton* m_deleteTool = nullptr;
  QPushButton* m_moreTools = nullptr;
  QPushButton* m_import = nullptr;
  QPushButton* m_export = nullptr;
  QLineEdit* m_search = nullptr;
  QComboBox* m_shapeFilter = nullptr;
  QLabel* m_count = nullptr;
  QLabel* m_status = nullptr;   // what the last tool command did
  QString m_shown;              // the machine the table shows
  QList<int> m_select;          // the tools to select when the table is next filled
  QString m_tableKind;          // "mill" or "lathe": the columns shown
  bool m_tableRestored = false; // the columns as the user left them
  QString m_logged;             // the last "CAM machines dialog: …" line
  // The tools given by actFor (the Tool Library's selection), in place of
  // the table's.
  std::optional<QList<int>> m_given;
};

// Save as My Post (mitcad#2838, docs/cam.md "Posts of your own"), from
// Post Process and from Edit Machine's Controller (mitcad#2880): the post
// of `from` (`fromLabel` in words) copied (`cam_my_post_template`; a post
// of your own is edited as itself), edited in the dialog *Save as My Post*
// and kept by `host`'s model (`cam_my_post_put`), then written to
// `host.library` (`cam_my_post_to_library`), else to your library when
// there is one. Returns the controller that names it (`my:<id>`); empty
// when nothing was kept (a refusal to copy is shown in words; Cancel).
// MainWindowCam.cpp.
QString saveAsMyPost(QWidget* parent, const CamMachinesDialog::Host& host, const QString& from,
                     const QString& fromLabel);

// Import Post… beside it: a post file asked for, read (`cam_my_post_read`)
// and kept as Save as My Post keeps one. Returns the controller that names
// it; empty when nothing was kept (Cancel, or a refusal shown in words: no
// post, a newer MitCad's, a setting this MitCad does not know, or the other
// kind's than the machine, `lathe`). MainWindowCam.cpp.
QString importPost(QWidget* parent, const CamMachinesDialog::Host& host, bool lathe);

// Export Post…: the design's post `controller` (`my:<id>`) written to a
// file asked for, as the libraries keep it; a built-in one is refused in
// words. MainWindowCam.cpp.
void exportPost(QWidget* parent, const CamMachinesDialog::Host& host, const QString& controller);

} // namespace mitcad
