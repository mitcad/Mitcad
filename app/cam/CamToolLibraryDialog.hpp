// SPDX-License-Identifier: MIT
#pragma once

#include <utility>

// The Tools tab of the CNC Libraries window (docs/cam.md "Standard tool
// libraries and tool cribs"): the three layers of tools, listed by place as
// the window's other tabs (CamLibraryPanel, mitcad#7226).
//
// - **Standard libraries** (your library folder's and the project's
//   `cam/tools`): tools without numbers. A library is made, renamed and
//   deleted; its tools are added, edited, duplicated and deleted, and added
//   to a crib (Add to Crib, or dragged onto one in the list) with a number.
// - **Tool cribs**: a library machine's numbered tools, each marked crib
//   only, up to date, library changed or library tool gone. The values it
//   keeps as its own are marked as a print item's changes (mitcad#7111):
//   the name in bold, ↺ back to the library's value, Changed only, Reset
//   All. Update from Library… shows each field's value now and after the
//   update before anything is written; a tool is edited (its changed fields
//   become its own) or removed from the crib.
// - **This design**: its machines' tools against the crib each came from,
//   with the operations that cut with them and the same marks; Update from
//   Crib… shows the
//   changes and the operations that regenerate, then updates in one undo
//   step.
//
// Every library or crib file written names the version the window read,
// so a save made elsewhere in a shared folder is refused, said in words.
// The picture is the tool's revolved outline (`cam_tool_shape`'s
// `profile`), the flutes shaded.

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

#include "../print/LibraryChanges.hpp"
#include "CamMachinesDialog.hpp"

class QCheckBox;
class QComboBox;
class QEvent;
class QGridLayout;
class QLabel;
class QLineEdit;
class QMenu;
class QPushButton;
class QStackedWidget;
class QTreeWidget;

namespace mitcad {

class CamInsertPicture;
class CamLibraryPanel;
class CamToolPicture;
class LibraryChangesBar;

class CamToolLibraryDialog : public QDialog {
  Q_OBJECT

public:
  // The host as Machines and Tools… takes it: the design's model (or one
  // holding no design, `design` false), the project folder, lengths in the
  // design's unit. `library` is not used.
  explicit CamToolLibraryDialog(CamMachinesDialog::Host host, QWidget* parent = nullptr);

  // Reads the libraries, the cribs and the design's machines again,
  // keeping the node shown.
  void refresh();
  // Shows the tool crib of the library machine `machine` (`library` "user"
  // or "project"): the CNC Libraries window's Open in Tools Tab.
  void showCrib(const QString& library, const QString& machine);
  // As the Libraries window's Tools tab: no Close button of its own.
  void embedInLibraries();

public:
  // Inside the Libraries window, Escape and Close close that window, not
  // this tab.
  void reject() override;

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  bool m_embedded = false; // a tab of the Libraries window (embedInLibraries)
  // An item of the list: `kind` "library" (a standard library), "crib" (a
  // library machine) or "design" (a machine of the design); empty when none
  // is chosen. `library` "user", "project" or "examples" (none for the
  // design's).
  struct Node {
    QString kind;
    QString library;
    QString id;
  };
  // A change to show before an update: a tool's title, its fields' values
  // now and after (`cam_crib_changes`' or `cam_design_tool_changes`'
  // `changes`) and the operations that cut with it.
  struct UpdateEntry {
    int number = 0;
    QString title;
    QString kind; // the tool's, for its fields' names
    QJsonArray changes;
    QStringList usedBy;
    bool ticked = true; // at first
  };

  Node currentNode() const;
  // MitCad's own machine's tools: shown and copied from, never changed.
  bool readOnly() const { return m_shown.library == QStringLiteral("examples"); }
  void showNode();
  void fillTable();
  void filterTools();
  void nameColumns(const QString& kind);
  void showDetails();
  void updateButtons();
  // The rows selected (their indexes in m_rows), in the table's order;
  // the current row when none is.
  QList<int> selectedRows() const;
  int currentRow() const;

  // Standard libraries.
  void newLibrary(QPushButton* anchor);
  bool renameLibrary(const QString& library, const QString& id, const QString& name);
  // Getting started: a library from the cribs' tools (`cam_crib_groups`,
  // `cam_tool_library_from_cribs`), a file's tools into the library shown
  // (`cam_tools_read`).
  void buildFromCribs();
  // MitCad's default tools the library shown, a copy of one of its default
  // libraries, has not (`cam_default_tools`); chosen ones added.
  QJsonArray defaultTools();
  void addDefaultTools();
public:
  // Shows the design's machine `machine` (a setup's Update Tools from
  // Crib…), its Update from Crib… asked at once with `update`.
  void showDesignMachine(const QString& machine, bool update);
private:
  void importTools();
  void newTool();
  void editTool();
  void duplicateTools();
  void deleteTools();
  void fillAddMenu();
  // Adds the library tools of `rows` to the crib `machine` of `library`:
  // one asks its number (the next free one offered), several take the
  // next free numbers.
  void addToCrib(const QString& library, const QString& machine, const QList<int>& rows);
  // This Design: the tools of `rows` as a design machine would take them
  // (a crib's or a design's with their numbers, a library's without), and
  // adding such tools to the design machine `machine` (drag onto it,
  // Copy and Paste): one undo step; a number the machine has asks Replace
  // or the next free one.
  QJsonArray toolsForDesign(const QList<int>& rows) const;
  void addToDesign(const QString& machine, const QJsonArray& items);
  void copyTools();
  void pasteTools();
  // The machine shown (a crib or the design's) as Machines and Tools'
  // table works on it, the selected tools given; none in a library view.
  CamMachinesDialog* machineTable();
  // The selected rows' tool numbers (crib, design).
  QList<int> selectedNumbers() const;
  void fillMachineToolsMenu(QMenu* menu);
  void tableMenu(const QPoint& at);
  // Tool cribs.
  void editCribTool();
  void editDesignTool();
  // The machines the speeds and feeds calculator may work for in the view
  // shown: the crib's, the design machine's, or a library tool's every
  // milling crib and design machine.
  QList<std::pair<QString, QJsonObject>> calculatorMachines() const;
  void updateFromLibrary();
  // What the tool of a row changes from the one it follows: a crib's own
  // values from its library tool's, a design's values from its crib's.
  LibraryChanges changesOf(const QJsonObject& row) const;
  // The tool's values, a row each named as a tool of `kind` has them,
  // the changed ones marked with ↺.
  void showValues(const QJsonObject& tool, const QString& kind, const LibraryChanges& changes);
  // Gives `field` of the shown tool back to what it follows; every changed
  // one when empty (Reset All).
  void resetValue(const QString& field);
  void removeFromCrib();
  // The design.
  void updateDesign();

  // Shows `entries`' changes (`nowLabel`, `thenLabel` the columns' heads)
  // with a tick for each tool; the numbers ticked when `accept` is chosen,
  // none when cancelled.
  QList<int> askUpdate(const QString& title, const QString& intro, const QString& nowLabel,
                       const QString& thenLabel, const QList<UpdateEntry>& entries, const QString& accept);
  // A field's value in words (lengths in the design's unit).
  QString valueText(const QString& field, const QJsonValue& value) const;
  // A model query; nothing (logged) when refused.
  QJsonObject ask(QJsonObject query, bool withProject) const;
  // A model command; on refusal a warning with `what` ("Could not …") and
  // the model's reason, logged "CAM tool library: <cmd> refused: <reason>".
  bool run(const QJsonObject& command, const QString& what, QJsonObject* result = nullptr);
  // `object` with `library` and the project's folder.
  QJsonObject inPlace(QJsonObject object, const QString& library) const;
  // A standard library's entry of m_libraries.
  QJsonObject libraryJson(const QString& library, const QString& id) const;
  QString libraryName(const QString& library, const QString& id) const;
  QString cribName(const QString& library, const QString& id) const;
  void tell(const QString& said);

  CamMachinesDialog::Host m_host;
  QJsonArray m_libraries;      // `cam_tool_libraries`' libraries
  QJsonArray m_cribs;          // `cam_library`'s machines of your library and the project's
  QJsonArray m_designMachines; // `cam_machines`' machines
  // The node's tools: {tool, id, version} of a library; {tool, change} of a
  // crib (`change`: its `cam_crib_changes` entry) or of the design.
  QJsonArray m_rows;
  QJsonArray m_copied; // Copy's tools, as `toolsForDesign` gives them
  Node m_shown;
  int m_cribVersion = 0; // the crib file's version as read
  bool m_cribLathe = false;
  QJsonObject m_cribMachine; // the crib's machine as read (whole)
  // The crib the design's machine shown came from: its library and id.
  QJsonObject m_designCrib;
  QList<int> m_select;       // tool numbers (crib, design) or rows to select next
  QStringList m_selectIds;   // library tool ids to select next

  CamLibraryPanel* m_items = nullptr;
  QPushButton* m_fromCribs = nullptr;
  QPushButton* m_defaultTools = nullptr;
  QPushButton* m_importTools = nullptr;
  QLabel* m_heading = nullptr;
  QComboBox* m_kindFilter = nullptr;
  QLineEdit* m_search = nullptr;
  QCheckBox* m_changedOnly = nullptr;
  QLabel* m_count = nullptr;
  QTreeWidget* m_table = nullptr;
  LibraryChangesBar* m_changesBar = nullptr;
  QWidget* m_values = nullptr; // showValues' rows
  QGridLayout* m_valueGrid = nullptr;
  QStackedWidget* m_pictures = nullptr; // m_picture, or m_insertPicture for an insert on its holder
  CamToolPicture* m_picture = nullptr;
  CamInsertPicture* m_insertPicture = nullptr;
  QLabel* m_details = nullptr;
  QPushButton* m_newTool = nullptr;
  QPushButton* m_editTool = nullptr;
  QPushButton* m_duplicateTool = nullptr;
  QPushButton* m_deleteTool = nullptr;
  QPushButton* m_addToCrib = nullptr;
  QMenu* m_addMenu = nullptr;
  QPushButton* m_update = nullptr;
  QPushButton* m_remove = nullptr;
  QPushButton* m_updateDesign = nullptr;
  // Crib and design views (ML2): the machine tool table's jobs (Machines
  // and Tools' table, kept hidden: `machineTable`) in a Tools menu.
  QPushButton* m_machineTools = nullptr;
  QMenu* m_machineToolsMenu = nullptr;
  CamMachinesDialog* m_designTable = nullptr;
  CamMachinesDialog* m_cribTable = nullptr;
  QLabel* m_status = nullptr;
};

} // namespace mitcad
