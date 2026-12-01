// SPDX-License-Identifier: MIT
#pragma once

// Machines and Tools… of the CNC group (mitcad#1013, app/COMMANDS.md "The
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

#include <functional>
#include <optional>

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

class QCheckBox;
class QLabel;
class QListWidget;
class QPushButton;
class QTreeWidget;

namespace mitcad {

class CamMachinesDialog : public QDialog {
  Q_OBJECT

public:
  // What the window works through: the model's queries (throwing when
  // refused), its commands (false when refused, `lastError` then says why
  // in words), the project's folder (empty outside a project) and lengths
  // in the design's unit for the tool table.
  struct Host {
    std::function<QJsonValue(const QJsonObject& query)> query;
    std::function<bool(const QJsonObject& command, QJsonObject* result)> run;
    std::function<QString()> lastError;
    std::function<QString(double millimetres)> lengthText;
    QString projectFolder;
  };

  CamMachinesDialog(Host host, QWidget* parent = nullptr);

  // Reads the design's machines again, keeping the one selected.
  void refresh();
  // Selects a machine by its id (none when it is not there).
  void selectMachine(const QString& id);

  // The default machine for new setups (mitcad#2805): its id in your
  // library, kept in the settings (`cam/defaultMachine`); empty: none.
  static QString defaultMachine();
  static void setDefaultMachine(const QString& id);

private:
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
  // library as it is now and made the default) or cleared (no default).
  void setDefault(bool on);
  void addTool();
  void editTool();
  void deleteTool();
  // A model command; on refusal a warning with `what` ("Could not …") and
  // the model's reason, logged "CAM machines: <log> refused: <reason>".
  bool run(const QJsonObject& command, const QString& what, const QString& action, QJsonObject* result = nullptr);
  // An expression of a length (or, with `angle`, an angle) in millimetres
  // (degrees), evaluated by the design; none when it is not one.
  bool evaluate(const QString& text, const QString& kind, double* value) const;

  Host m_host;
  QJsonArray m_machines; // the `cam_machines` query's
  QJsonArray m_dialects; // the `cam_dialects` query's
  QListWidget* m_list = nullptr;
  QLabel* m_summary = nullptr;
  QTreeWidget* m_tools = nullptr;
  QPushButton* m_editMachine = nullptr;
  QPushButton* m_deleteMachine = nullptr;
  QPushButton* m_saveMachine = nullptr;
  QCheckBox* m_default = nullptr;
  QPushButton* m_addTool = nullptr;
  QPushButton* m_editTool = nullptr;
  QPushButton* m_deleteTool = nullptr;
  QString m_logged; // the last "CAM machines dialog: …" line
};

} // namespace mitcad
