// SPDX-License-Identifier: MIT
// Machines and Tools…' tool table (mitcad#2839, GitHub mitcad/Mitcad#902;
// CamMachinesDialog.hpp): search, filter, sort and columns; several tools
// copied, pasted, duplicated, copied or moved to another machine,
// renumbered, edited together and deleted; tools and machines written to
// files and read back. Where tools go and which numbers they take is the
// model's (`cam_tools_place`), as are the files' texts (`cam_tools_export`,
// `cam_tools_read`) and the operations that use a tool (`cam_tool_uses`).
#include "CamMachinesDialog.hpp"
#include "CamMachinesShared.hpp"
#include "ToolTargets.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <optional>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QDir>
#include <QDragMoveEvent>
#include <QDropEvent>
#include <QFileInfo>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonDocument>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QMenu>
#include <QMessageBox>
#include <QMimeData>
#include <QPushButton>
#include <QSaveFile>
#include <QSettings>
#include <QSignalBlocker>
#include <QSpinBox>
#include <QTimer>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/UserText.hpp"
#include "../framework/InputTurn.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

using namespace cammachines;

namespace {

// The clipboard's tools (Copy, Paste) are a tools file's text
// (`cam_tools_export`'s `tools`: `{format: "mitcad-cam-tools", …}`).
QString toolsMime() { return QStringLiteral("application/x-mitcad-cam-tools"); }

// A file written whole or not at all; the reason when it was not.
QString writeFile(const QString& path, const QByteArray& bytes) {
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.commit()) {
    return file.errorString();
  }
  return {};
}

// A machine's id made from a name: letters, digits, `_` and `-`.
QString idFrom(const QString& name) {
  QString id;
  for (const QChar c : name) {
    id += (c.isLetterOrNumber() && c.unicode() < 128) || c == QLatin1Char('_') || c == QLatin1Char('-') ? c.toLower()
                                                                                                         : QLatin1Char('-');
  }
  id = id.left(64);
  return id.isEmpty() ? QStringLiteral("machine") : id;
}

// The highest tool number of a machine: a lathe's turret stations, else
// 999 (the model's `top_number`).
int topNumber(const QJsonObject& body) {
  if (!isLathe(body)) {
    return 999;
  }
  return std::clamp(body.value(QStringLiteral("lathe")).toObject().value(QStringLiteral("turret_stations")).toInt(12),
                    1, 99);
}

// The machine `id` of `machines`, none when it is not there.
QJsonObject findMachine(const QJsonArray& machines, const QString& id) {
  for (const QJsonValue& value : machines) {
    if (text(value.toObject(), "id") == id) {
      return value.toObject();
    }
  }
  return {};
}

// `machine` with `tools` in place of its own.
QJsonObject withTools(QJsonObject machine, const QJsonArray& tools) {
  QJsonObject toolsJson = machine.value(QStringLiteral("tools")).toObject();
  toolsJson.insert(QStringLiteral("tools"), tools);
  machine.insert(QStringLiteral("tools"), toolsJson);
  return machine;
}

} // namespace

QList<int> CamMachinesDialog::selectedTools(bool all) const {
  if (m_given.has_value() && !(all && m_given->isEmpty())) {
    return *m_given;
  }
  QList<int> numbers;
  QList<int> shown;
  for (int i = 0; i < m_tools->topLevelItemCount(); ++i) {
    const QTreeWidgetItem* row = m_tools->topLevelItem(i);
    if (row->isHidden()) {
      continue;
    }
    shown << row->data(0, Qt::UserRole).toInt();
    if (row->isSelected()) {
      numbers << shown.last();
    }
  }
  return numbers.isEmpty() && all ? shown : numbers;
}

void CamMachinesDialog::setTableKind(const QString& kind, const QStringList& labels) {
  if (kind == m_tableKind) {
    return;
  }
  if (!m_tableKind.isEmpty()) {
    saveTable();
  }
  m_tableKind = kind;
  m_tools->setHeaderLabels(labels);
  const QByteArray state = QSettings().value(QStringLiteral("cam/toolTable/%1").arg(kind)).toByteArray();
  m_tableRestored = !state.isEmpty() && m_tools->header()->restoreState(state);
  if (!m_tableRestored) {
    for (int column = 0; column < m_tools->columnCount(); ++column) {
      m_tools->header()->setSectionHidden(column, false);
    }
    m_tools->sortByColumn(0, Qt::AscendingOrder);
  }
}

void CamMachinesDialog::saveTable() const {
  if (!m_tableKind.isEmpty()) {
    QSettings().setValue(QStringLiteral("cam/toolTable/%1").arg(m_tableKind), m_tools->header()->saveState());
  }
}

void CamMachinesDialog::showHeaderMenu(const QPoint& at) {
  // The columns shown; the number and the name always.
  QMenu menu(this);
  QHeaderView* header = m_tools->header();
  for (int column = 2; column < m_tools->columnCount(); ++column) {
    QAction* action = menu.addAction(m_tools->headerItem()->text(column));
    action->setCheckable(true);
    action->setChecked(!header->isSectionHidden(column));
    connect(action, &QAction::toggled, this, [this, header, column](bool on) {
      header->setSectionHidden(column, !on);
      if (on && header->sectionSize(column) < 40) {
        m_tools->resizeColumnToContents(column);
      }
      m_tableRestored = true;
      saveTable();
    });
  }
  menu.addSeparator();
  connect(menu.addAction(tr("Fit Columns to Tools")), &QAction::triggered, this, [this] {
    for (int column = 0; column < m_tools->columnCount() - 1; ++column) {
      m_tools->resizeColumnToContents(column);
    }
    m_tools->setColumnWidth(1, std::min(m_tools->columnWidth(1), 300));
  });
  execMenu(&menu, header->viewport()->mapToGlobal(at));
}

void CamMachinesDialog::filterTools() {
  // Every word somewhere in the row (the number, the name, the shape, the
  // sizes as shown, the holder), and the shape chosen.
  const QStringList words = m_search->text().simplified().split(QLatin1Char(' '), Qt::SkipEmptyParts);
  const QString shape = m_shapeFilter->currentData().toString();
  int shown = 0;
  for (int i = 0; i < m_tools->topLevelItemCount(); ++i) {
    QTreeWidgetItem* row = m_tools->topLevelItem(i);
    QStringList cells;
    for (int column = 0; column < m_tools->columnCount(); ++column) {
      cells << row->text(column);
    }
    cells << QStringLiteral("T%1").arg(row->data(0, Qt::UserRole).toInt());
    const QString all = cells.join(QLatin1Char('\n'));
    bool match = shape.isEmpty() || row->data(0, kShapeRole).toString() == shape;
    for (const QString& word : words) {
      match = match && all.contains(word, Qt::CaseInsensitive);
    }
    row->setHidden(!match);
    if (!match) {
      row->setSelected(false);
    }
    shown += match ? 1 : 0;
  }
  const int total = m_tools->topLevelItemCount();
  m_count->setText(shown == total ? tr("%n tool(s)", nullptr, total)
                                  : tr("%1 of %n tool(s)", nullptr, total).arg(shown));
  if (!words.isEmpty() || !shape.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM tool filter: '%1' %2: %3 of %4 shown")
                             .arg(words.join(QLatin1Char(' ')), shape.isEmpty() ? QStringLiteral("any") : shape)
                             .arg(shown)
                             .arg(total);
  }
  updateToolButtons();
}

void CamMachinesDialog::updateToolButtons() {
  const QList<int> numbers = selectedTools();
  const int chosen = static_cast<int>(numbers.size());
  if (!qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT") && chosen > 0) {
    QStringList named;
    for (const int number : numbers) {
      named << QStringLiteral("T%1").arg(number);
    }
    qInfo().noquote() << QStringLiteral("CAM tools selected: %1").arg(named.join(QLatin1Char(' ')));
  }
  const bool any = !machineJson(currentMachine()).isEmpty();
  m_editTool->setEnabled(any && chosen > 0 && !readOnly());
  m_editTool->setText(chosen > 1 ? tr("Edit Tools…") : tr("Edit Tool…"));
  m_deleteTool->setEnabled(any && chosen > 0 && !readOnly());
  m_deleteTool->setText(chosen > 1 ? tr("Delete Tools") : tr("Delete Tool"));
}

void CamMachinesDialog::fillToolMenu(QMenu* menu, bool context) {
  menu->clear();
  // The submenus of the last time (clear() leaves them).
  for (QMenu* sub : menu->findChildren<QMenu*>(Qt::FindDirectChildrenOnly)) {
    sub->deleteLater();
  }
  const QList<int> chosen = selectedTools();
  const bool some = !chosen.isEmpty();
  const auto add = [this, menu](const QString& label, const char* objectName, const QKeySequence& keys, bool enabled,
                                auto slot) {
    QAction* action = menu->addAction(label);
    action->setObjectName(QString::fromLatin1(objectName));
    action->setShortcut(keys);
    action->setShortcutVisibleInContextMenu(true);
    action->setEnabled(enabled);
    connect(action, &QAction::triggered, this, slot);
    // Qt takes a closed menu's keys through the button that has it, beside
    // the table's own actions for the same keys, and runs neither of two
    // (mitcad#6772): a button's menu has its keys only while it is open.
    // The next opening fills it anew.
    if (qobject_cast<QPushButton*>(menu->parentWidget()) != nullptr) {
      connect(menu, &QMenu::aboutToHide, action, [action] { action->setShortcut(QKeySequence()); });
    }
    return action;
  };
  if (context) {
    add(chosen.size() > 1 ? tr("Edit Tools…") : tr("Edit Tool…"), "camToolMenuEdit", QKeySequence(Qt::Key_F2), some,
        [this] { editTool(); });
    add(chosen.size() > 1 ? tr("Delete Tools") : tr("Delete Tool"), "camToolMenuDelete", QKeySequence::Delete, some,
        [this] { deleteTool(); });
    menu->addSeparator();
  }
  add(tr("Duplicate"), "camToolDuplicate", QKeySequence(Qt::CTRL | Qt::Key_D), some, [this] { duplicateTools(); });
  add(tr("Copy"), "camToolCopy", QKeySequence::Copy, some, [this] { copyTools(); });
  const QMimeData* clip = QApplication::clipboard()->mimeData();
  add(tr("Paste"), "camToolPaste", QKeySequence::Paste, clip != nullptr && clip->hasFormat(toolsMime()),
      [this] { pasteTools(); });
  menu->addSeparator();
  // Copy to and Move to: this window's other machines first, then the
  // design's or the libraries' (ToolTargets.hpp: one machine in all of them
  // is an entry of the menu itself).
  const QList<Place> where = places();
  QList<ToolPlace> targets;
  for (const Place& place : where) {
    ToolPlace target;
    target.label = place.label;
    if (!place.same) {
      target.kind = place.host.library.isEmpty()                      ? ToolPlaceKind::Design
                    : place.host.library == QStringLiteral("project") ? ToolPlaceKind::ProjectLibrary
                                                                      : ToolPlaceKind::MyLibrary;
    }
    const QJsonArray machines = place.same ? m_machines : machinesOf(place.host);
    for (const QJsonValue& value : machines) {
      const QString id = text(value.toObject(), "id");
      if (place.same && id == currentMachine()) {
        continue;
      }
      const QJsonObject body = value.toObject().value(QStringLiteral("machine")).toObject();
      target.machines << ToolTarget{id, QStringLiteral("%1 (%2)").arg(text(body, "name"), text(body, "controller"))};
    }
    targets << target;
  }
  for (const bool move : {false, true}) {
    QAction* entry = addToolTransfer(
        *menu, targets, move, some,
        [this, where, move](int place, const QString& id) { transferTools(where.at(place), id, move); });
    entry->setObjectName(move ? QStringLiteral("camToolMoveTo") : QStringLiteral("camToolCopyTo"));
  }
  menu->addSeparator();
  add(tr("Renumber…"), "camToolRenumber", QKeySequence(), m_tools->topLevelItemCount() > 0, [this] { renumberTools(); });
  add(tr("Select All"), "camToolSelectAll", QKeySequence::SelectAll, m_tools->topLevelItemCount() > 0,
      [this] { m_tools->selectAll(); });
}

QList<CamMachinesDialog::Place> CamMachinesDialog::places() const {
  QList<Place> out;
  out << Place{inLibrary() ? libraryLabel(m_host.library) : tr("This design"), m_host, true};
  if (inLibrary() && m_design.design) {
    out << Place{tr("This design"), m_design, false};
  }
  for (const QString& library : {QStringLiteral("user"), QStringLiteral("project")}) {
    if (library == m_host.library || (library == QStringLiteral("project") && m_design.projectFolder.isEmpty())) {
      continue;
    }
    Host host = m_design;
    host.library = library;
    out << Place{libraryLabel(library), libraryHost(host), false};
  }
  return out;
}

QStringList CamMachinesDialog::operationsUsing(const QList<int>& numbers) const {
  // A library's machine has no operations (its host answers none).
  QStringList users;
  try {
    const QJsonObject uses = m_host
                                 .query({{QStringLiteral("query"), QStringLiteral("cam_tool_uses")},
                                         {QStringLiteral("machine"), currentMachine()}})
                                 .toObject();
    for (const QJsonValue& value : uses.value(QStringLiteral("uses")).toArray()) {
      const QJsonObject use = value.toObject();
      const int tool = use.value(QStringLiteral("tool")).toInt();
      if (!numbers.contains(tool)) {
        continue;
      }
      users << (text(use, "role") == QStringLiteral("rest_from")
                    ? tr("• %1 › %2 (leftovers of T%3)").arg(text(use, "setup_name"), text(use, "name")).arg(tool)
                    : tr("• %1 › %2 (T%3)").arg(text(use, "setup_name"), text(use, "name")).arg(tool));
    }
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("CAM tool uses not read: %1").arg(logname::text(QString::fromUtf8(e.what())));
  }
  return users;
}

QList<int> CamMachinesDialog::waitingNumbers(const Host& host, const QString& machine) {
  QList<int> waiting;
  try {
    const QJsonArray missing = host.query({{QStringLiteral("query"), QStringLiteral("cam_tool_uses")},
                                           {QStringLiteral("machine"), machine}})
                                   .toObject()
                                   .value(QStringLiteral("missing"))
                                   .toArray();
    for (const QJsonValue& value : missing) {
      waiting << value.toInt();
    }
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("CAM tool uses not read: %1").arg(logname::text(QString::fromUtf8(e.what())));
  }
  return waiting;
}

bool CamMachinesDialog::operationsAllow(const QList<int>& numbers, const QString& intro, const QString& question) {
  const QStringList users = operationsUsing(numbers);
  if (users.isEmpty()) {
    return true;
  }
  qInfo().noquote() << QStringLiteral("CAM tools used by %1 operation(s): asked").arg(users.size());
  const bool yes = sheetQuestion(this, windowTitle(),
                                 intro + QStringLiteral("\n") + listed(users) + QStringLiteral("\n\n") + question,
                                 QMessageBox::Yes | QMessageBox::No, QMessageBox::No) == QMessageBox::Yes;
  qInfo().noquote() << QStringLiteral("CAM tools used by operations: %1").arg(yes ? QStringLiteral("applied")
                                                                                 : QStringLiteral("cancelled"));
  return yes;
}

bool CamMachinesDialog::putTools(const QString& id, const QJsonArray& tools, const QString& what, const QString& action) {
  const QJsonObject machine = machineJson(id);
  if (machine.isEmpty()) {
    return false;
  }
  return run({{QStringLiteral("cmd"), QStringLiteral("cam_machine_put")},
              {QStringLiteral("machine"), withTools(putForm(machine), tools)}},
             what, action);
}

bool CamMachinesDialog::putMachines(const QJsonArray& machines, const QJsonArray& renumbered, const QString& what,
                                    const QString& action, int* done, const QList<int>& taken) {
  if (done != nullptr) {
    *done = 0;
  }
  if (!inLibrary()) {
    // One step: every machine or none.
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_machines_put")},
                        {QStringLiteral("machines"), machines}};
    if (!renumbered.isEmpty()) {
      command.insert(QStringLiteral("renumbered"), renumbered);
    }
    if (!taken.isEmpty()) {
      QJsonArray numbers;
      for (const int number : taken) {
        numbers.append(number);
      }
      command.insert(QStringLiteral("take_waiting"), numbers);
    }
    const bool ok = run(command, what, action);
    if (ok && done != nullptr) {
      *done = static_cast<int>(machines.size());
    }
    return ok;
  }
  // A library's files one after another (its machines have no operations).
  for (const QJsonValue& value : machines) {
    if (!run({{QStringLiteral("cmd"), QStringLiteral("cam_machine_put")}, {QStringLiteral("machine"), value}}, what,
             action)) {
      return false;
    }
    if (done != nullptr) {
      ++*done;
    }
  }
  return true;
}

std::optional<QList<std::pair<int, int>>> CamMachinesDialog::addTools(const Place& place, const QString& id,
                                                                      const QJsonArray& tools, const QString& what,
                                                                      bool tellRenumbered,
                                                                      const QStringList& skipped) {
  // The machine as it is now where the tools go, and the numbers its
  // operations wait for.
  const QJsonObject machine = findMachine(place.same ? m_machines : machinesOf(place.host), id);
  if (machine.isEmpty()) {
    sheetWarning(this, windowTitle(), tr("Could not read the machine the tools go to."));
    return std::nullopt;
  }
  const QString name = text(machine.value(QStringLiteral("machine")).toObject(), "name");
  QJsonArray reserved;
  for (const int number : waitingNumbers(place.host, id)) {
    reserved.append(number);
  }
  QJsonObject planned;
  try {
    planned = m_host
                  .query({{QStringLiteral("query"), QStringLiteral("cam_tools_place")},
                          {QStringLiteral("machine"), putForm(machine)},
                          {QStringLiteral("tools"), tools},
                          {QStringLiteral("reserved"), reserved}})
                  .toObject();
  } catch (const std::exception& e) {
    const QString reason = QString::fromUtf8(e.what());
    qInfo().noquote() << QStringLiteral("CAM machines: add tools refused: %1").arg(logname::text(reason));
    sheetWarning(this, windowTitle(),
                 QStringLiteral("%1:\n%2").arg(tr("Could not add the tools to %1").arg(name), modelMessage(userText(reason))));
    return std::nullopt;
  }
  QList<std::pair<int, int>> numbers;
  QStringList renumbered;
  for (const QJsonValue& value : planned.value(QStringLiteral("placed")).toArray()) {
    const QJsonObject placed = value.toObject();
    const int from = placed.value(QStringLiteral("from")).toInt();
    const int to = placed.value(QStringLiteral("to")).toInt();
    numbers.append({from, to});
    if (from != to) {
      renumbered << (from > 0 ? tr("• %1 → T%2").arg(toolLabel(from, text(placed, "name"))).arg(to)
                              : tr("• %1 → T%2").arg(text(placed, "name")).arg(to));
    }
  }
  QStringList leftOut = skipped;
  for (const QJsonValue& value : planned.value(QStringLiteral("left_out")).toArray()) {
    const QJsonObject left = value.toObject();
    const int number = left.value(QStringLiteral("number")).toInt();
    leftOut << QStringLiteral("• %1: %2")
                   .arg(number > 0 ? toolLabel(number, text(left, "name")) : text(left, "name"),
                        modelMessage(userText(text(left, "reason"))));
  }
  qInfo().noquote() << QStringLiteral("CAM tools to %1 (%2): %3 tool(s), %4 renumbered, %5 left out")
                           .arg(id, place.label)
                           .arg(numbers.size())
                           .arg(renumbered.size())
                           .arg(leftOut.size());
  if (numbers.isEmpty()) {
    sheetInformation(this, windowTitle(),
                     tr("No tool was added to %1.").arg(name) + QStringLiteral("\n\n") + listed(leftOut));
    return std::nullopt;
  }
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_machine_put")},
                            {QStringLiteral("machine"), planned.value(QStringLiteral("machine"))}};
  if (place.same) {
    if (id == currentMachine()) {
      m_select.clear();
      for (const std::pair<int, int>& number : std::as_const(numbers)) {
        m_select << number.second;
      }
    }
    if (!run(command, tr("Could not add the tools to %1").arg(name), QStringLiteral("add tools"))) {
      return std::nullopt;
    }
  } else if (!place.host.run(command, nullptr)) {
    qInfo().noquote() << QStringLiteral("CAM machines: add tools refused: %1")
                             .arg(logname::text(place.host.lastError()));
    sheetWarning(this, windowTitle(), QStringLiteral("%1:\n%2").arg(tr("Could not add the tools to %1").arg(name),
                                                                     modelMessage(userText(place.host.lastError()))));
    return std::nullopt;
  }
  QString said = place.same ? tr("%1 %n tool(s) to %2.", nullptr, static_cast<int>(numbers.size())).arg(what, name)
                            : tr("%1 %n tool(s) to %2 (%3).", nullptr, static_cast<int>(numbers.size()))
                                  .arg(what, name, place.label);
  tell(said);
  if ((tellRenumbered && !renumbered.isEmpty()) || !leftOut.isEmpty()) {
    QString told = said;
    if (tellRenumbered && !renumbered.isEmpty()) {
      told += QStringLiteral("\n\n") + tr("Given another number (theirs was taken, or operations still use it):") +
              QStringLiteral("\n") + listed(renumbered);
    }
    if (!leftOut.isEmpty()) {
      told += QStringLiteral("\n\n") + tr("Not added:") + QStringLiteral("\n") + listed(leftOut);
    }
    sheetInformation(this, windowTitle(), told);
  }
  return numbers;
}

QString CamMachinesDialog::exportText(const QJsonObject& machine, const QList<int>& numbers, const QString& format) {
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_tools_export")},
                    {QStringLiteral("machine"), putForm(machine)},
                    {QStringLiteral("format"), format}};
  if (!numbers.isEmpty()) {
    QJsonArray chosen;
    for (const int number : numbers) {
      chosen.append(number);
    }
    asked.insert(QStringLiteral("numbers"), chosen);
  }
  if (machine.contains(QStringLiteral("version"))) {
    asked.insert(QStringLiteral("version"), machine.value(QStringLiteral("version")));
  }
  try {
    return m_host.query(asked).toObject().value(QStringLiteral("text")).toString();
  } catch (const std::exception& e) {
    const QString reason = QString::fromUtf8(e.what());
    qInfo().noquote() << QStringLiteral("CAM tools export refused: %1").arg(logname::text(reason));
    sheetWarning(this, windowTitle(), modelMessage(userText(reason)));
    return {};
  }
}

void CamMachinesDialog::copyTools() {
  const QJsonObject machine = machineJson(currentMachine());
  const QList<int> numbers = selectedTools();
  if (machine.isEmpty() || numbers.isEmpty()) {
    return;
  }
  const QString tools = exportText(machine, numbers, QStringLiteral("tools"));
  const QString table = exportText(machine, numbers, QStringLiteral("tsv"));
  if (tools.isEmpty()) {
    return;
  }
  auto* mime = new QMimeData;
  mime->setData(toolsMime(), tools.toUtf8());
  // A spreadsheet takes the rows as a table.
  mime->setText(table);
  QApplication::clipboard()->setMimeData(mime);
  //: %1 a shortcut: "Paste (Ctrl+V)".
  tell(tr("Copied %n tool(s): Paste (%1) in another machine, here or in a library.", nullptr,
          static_cast<int>(numbers.size()))
           .arg(QKeySequence(QKeySequence::Paste).toString(QKeySequence::NativeText)));
  qInfo().noquote() << QStringLiteral("CAM tools copied: %1 tool(s) from %2").arg(numbers.size()).arg(currentMachine());
}

void CamMachinesDialog::pasteTools() {
  if (readOnly()) {
    return;
  }
  const QString id = currentMachine();
  const QMimeData* mime = QApplication::clipboard()->mimeData();
  if (id.isEmpty()) {
    return;
  }
  if (mime == nullptr || !mime->hasFormat(toolsMime())) {
    //: %1 a shortcut: "Copy (Ctrl+C)".
    sheetInformation(this, windowTitle(),
                     tr("The clipboard holds no tools: select tools and Copy (%1) first.")
                         .arg(QKeySequence(QKeySequence::Copy).toString(QKeySequence::NativeText)));
    return;
  }
  const QJsonArray tools =
      QJsonDocument::fromJson(mime->data(toolsMime())).object().value(QStringLiteral("tools")).toArray();
  addTools(places().first(), id, tools, tr("Pasted"));
}

void CamMachinesDialog::duplicateTools() {
  if (readOnly()) {
    return;
  }
  const QString id = currentMachine();
  QJsonArray tools = toolsOf(machineJson(id), selectedTools());
  if (tools.isEmpty()) {
    return;
  }
  for (QJsonValueRef value : tools) {
    QJsonObject tool = value.toObject();
    tool.insert(QStringLiteral("name"), tr("%1 (copy)").arg(text(tool, "name")).left(120));
    value = tool;
  }
  // The copies' numbers are the next free ones: no need to say so.
  addTools(places().first(), id, tools, tr("Duplicated"), false);
}

void CamMachinesDialog::transferTools(const Place& place, const QString& machine, bool move) {
  const QString id = currentMachine();
  const QList<int> numbers = selectedTools();
  if (id.isEmpty() || numbers.isEmpty() || (place.same && machine == id)) {
    return;
  }
  const QJsonObject source = machineJson(id);
  const QJsonArray tools = toolsOf(source, numbers);
  const QJsonObject target = findMachine(place.same ? m_machines : machinesOf(place.host), machine);
  if (target.isEmpty()) {
    sheetWarning(this, windowTitle(), tr("Could not read the machine the tools go to."));
    return;
  }
  const QString targetName = text(target.value(QStringLiteral("machine")).toObject(), "name");
  const QString sourceName = text(source.value(QStringLiteral("machine")).toObject(), "name");
  // Shown before anything changes: what moves away from the operations.
  if (move && !operationsAllow(numbers, tr("These operations cut with the tools to move:"),
                               tr("Move them anyway? The operations then have no tool until you give them one."))) {
    return;
  }
  // In one design: both machines in one step, nothing or everything.
  if (move && place.same && !inLibrary()) {
    QJsonArray reserved;
    for (const int number : waitingNumbers(m_host, machine)) {
      reserved.append(number);
    }
    QJsonObject planned;
    try {
      planned = m_host
                    .query({{QStringLiteral("query"), QStringLiteral("cam_tools_place")},
                            {QStringLiteral("machine"), putForm(target)},
                            {QStringLiteral("tools"), tools},
                            {QStringLiteral("reserved"), reserved}})
                    .toObject();
    } catch (const std::exception& e) {
      sheetWarning(this, windowTitle(), modelMessage(userText(QString::fromUtf8(e.what()))));
      return;
    }
    QList<int> moved;
    QStringList renumbered;
    QStringList leftOut;
    for (const QJsonValue& value : planned.value(QStringLiteral("placed")).toArray()) {
      const QJsonObject placed = value.toObject();
      moved << placed.value(QStringLiteral("from")).toInt();
      if (placed.value(QStringLiteral("from")).toInt() != placed.value(QStringLiteral("to")).toInt()) {
        renumbered << tr("• %1 → T%2")
                          .arg(toolLabel(placed.value(QStringLiteral("from")).toInt(), text(placed, "name")))
                          .arg(placed.value(QStringLiteral("to")).toInt());
      }
    }
    for (const QJsonValue& value : planned.value(QStringLiteral("left_out")).toArray()) {
      const QJsonObject left = value.toObject();
      leftOut << QStringLiteral("• %1: %2")
                     .arg(toolLabel(left.value(QStringLiteral("number")).toInt(), text(left, "name")),
                          modelMessage(userText(text(left, "reason"))));
    }
    if (moved.isEmpty()) {
      sheetInformation(this, windowTitle(),
                       tr("No tool was moved to %1.").arg(targetName) + QStringLiteral("\n\n") + listed(leftOut));
      return;
    }
    QJsonArray kept;
    for (const QJsonValue& value : toolsOf(source)) {
      if (!moved.contains(value.toObject().value(QStringLiteral("number")).toInt())) {
        kept.append(value);
      }
    }
    if (!putMachines(QJsonArray{planned.value(QStringLiteral("machine")), withTools(putForm(source), kept)}, {},
                     tr("Could not move the tools"), QStringLiteral("move tools"))) {
      return;
    }
    qInfo().noquote() << QStringLiteral("CAM tools moved: %1 tool(s) from %2 to %3 (%4)")
                             .arg(moved.size())
                             .arg(id, machine, place.label);
    const QString said = tr("Moved %n tool(s) to %1.", nullptr, static_cast<int>(moved.size())).arg(targetName);
    tell(said);
    if (!renumbered.isEmpty() || !leftOut.isEmpty()) {
      QString told = said;
      if (!renumbered.isEmpty()) {
        told += QStringLiteral("\n\n") + tr("Given another number (theirs was taken, or operations still use it):") +
                QStringLiteral("\n") + listed(renumbered);
      }
      if (!leftOut.isEmpty()) {
        told += QStringLiteral("\n\n") + tr("Not moved, still here:") + QStringLiteral("\n") + listed(leftOut);
      }
      sheetInformation(this, windowTitle(), told);
    }
    return;
  }
  // Elsewhere: the destination first, so that a refusal there leaves this
  // machine as it was; then the moved tools taken out here.
  const std::optional<QList<std::pair<int, int>>> added =
      addTools(place, machine, tools, move ? tr("Moved") : tr("Copied"));
  if (!added) {
    return;
  }
  qInfo().noquote() << QStringLiteral("CAM tools %1: %2 tool(s) from %3 to %4 (%5)")
                           .arg(move ? QStringLiteral("copied for a move") : QStringLiteral("copied"))
                           .arg(added->size())
                           .arg(id, machine, place.label);
  if (!move) {
    return;
  }
  QList<int> from;
  for (const std::pair<int, int>& number : *added) {
    from << number.first;
  }
  const QString said = m_status->text();
  QJsonArray kept;
  for (const QJsonValue& value : toolsOf(machineJson(id))) {
    if (!from.contains(value.toObject().value(QStringLiteral("number")).toInt())) {
      kept.append(value);
    }
  }
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_machine_put")},
                            {QStringLiteral("machine"), withTools(putForm(machineJson(id)), kept)}};
  if (!m_host.run(command, nullptr)) {
    // Say exactly what took effect: the copies are there, the tools here.
    const QString reason = modelMessage(userText(m_host.lastError()));
    qInfo().noquote() << QStringLiteral("CAM machines: move tools refused: %1: copied to %2, still on %3")
                             .arg(logname::text(m_host.lastError()), machine, id);
    refresh();
    tell(tr("Copied %n tool(s) to %1; they are still on %2.", nullptr, static_cast<int>(from.size()))
             .arg(targetName, sourceName));
    sheetWarning(this, windowTitle(),
                 tr("The tools were copied to %1, but could not be taken off %2, which still has them:\n%3")
                     .arg(targetName, sourceName, reason));
    return;
  }
  refresh();
  qInfo().noquote() << QStringLiteral("CAM tools moved: %1 tool(s) from %2 to %3 (%4)")
                           .arg(from.size())
                           .arg(id, machine, place.label);
  tell(said);
}

void CamMachinesDialog::renumberTools() {
  // The selected tools (all shown when none is), in the table's order,
  // from a first number by a step; a preview with the clashes.
  const QString id = currentMachine();
  const QJsonObject machine = machineJson(id);
  const QList<int> numbers = selectedTools(true);
  if (machine.isEmpty() || numbers.isEmpty()) {
    return;
  }
  const QJsonObject body = machine.value(QStringLiteral("machine")).toObject();
  const bool lathe = isLathe(body);
  const int top = topNumber(body);
  QList<int> others;
  for (const QJsonValue& value : toolsOf(machine)) {
    const int number = value.toObject().value(QStringLiteral("number")).toInt();
    if (!numbers.contains(number)) {
      others << number;
    }
  }
  // Numbers operations wait for: a renumbered tool there would become theirs.
  const QList<int> waiting = waitingNumbers(m_host, id);
  const QJsonArray tools = toolsOf(machine, numbers);
  QDialog dialog(this);
  dialog.setObjectName(QStringLiteral("camRenumberDialog"));
  dialog.setWindowTitle(tr("Renumber Tools"));
  auto* layout = new QVBoxLayout(&dialog);
  layout->addWidget(new QLabel(tr("%n tool(s), in the table's order:", nullptr, static_cast<int>(numbers.size()))));
  auto* form = new QFormLayout;
  auto* start = new QSpinBox;
  start->setObjectName(QStringLiteral("camRenumberStart"));
  start->setRange(1, top);
  start->setValue(std::min(*std::min_element(numbers.begin(), numbers.end()), top));
  form->addRow(lathe ? tr("First station") : tr("First number"), start);
  auto* step = new QSpinBox;
  step->setObjectName(QStringLiteral("camRenumberStep"));
  step->setRange(1, 100);
  step->setValue(1);
  form->addRow(tr("Step"), step);
  layout->addLayout(form);
  auto* preview = new QTreeWidget;
  preview->setObjectName(QStringLiteral("camRenumberPreview"));
  preview->setRootIsDecorated(false);
  // A table of the tools: rows without children.
  panel::setCompactIndentation(preview, panel::Indent::Flat);
  preview->setHeaderLabels({tr("Now"), tr("New"), tr("Name")});
  layout->addWidget(preview, 1);
  auto* message = new QLabel;
  message->setObjectName(QStringLiteral("camRenumberMessage"));
  message->setWordWrap(true);
  layout->addWidget(message);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  buttons->button(QDialogButtonBox::Ok)->setText(tr("Renumber"));
  layout->addWidget(buttons);
  QList<int> renumbered;
  const auto update = [&] {
    renumbered.clear();
    preview->clear();
    QStringList clashes;
    QStringList waited;
    for (int i = 0; i < tools.size(); ++i) {
      const QJsonObject tool = tools.at(i).toObject();
      const int number = start->value() + i * step->value();
      renumbered << number;
      new QTreeWidgetItem(preview, {QString::number(tool.value(QStringLiteral("number")).toInt()),
                                    QString::number(number), text(tool, "name")});
      if (others.contains(number)) {
        clashes << QStringLiteral("T%1").arg(number);
      }
      if (waiting.contains(number)) {
        waited << QStringLiteral("T%1").arg(number);
      }
    }
    preview->resizeColumnToContents(0);
    preview->resizeColumnToContents(1);
    QString problem;
    if (renumbered.last() > top) {
      problem = lathe ? tr("The last tool would be at station %1: the turret has %2.").arg(renumbered.last()).arg(top)
                      : tr("The last tool would be T%1: numbers go to %2.").arg(renumbered.last()).arg(top);
    } else if (!clashes.isEmpty()) {
      problem = tr("Other tools have %1 already.").arg(clashes.mid(0, 8).join(QStringLiteral(", ")));
    } else if (!waited.isEmpty()) {
      problem = tr("Operations whose tool was taken away still use %1: a tool given that number would become theirs.")
                    .arg(waited.mid(0, 8).join(QStringLiteral(", ")));
    }
    message->setText(problem);
    buttons->button(QDialogButtonBox::Ok)->setEnabled(problem.isEmpty());
    if (!qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT")) {
      QStringList shown;
      for (int i = 0; i < numbers.size(); ++i) {
        shown << QStringLiteral("T%1→T%2").arg(numbers.at(i)).arg(renumbered.at(i));
      }
      qInfo().noquote() << QStringLiteral("CAM renumber preview: %1%2")
                               .arg(shown.join(QLatin1Char(' ')),
                                    problem.isEmpty() ? QString() : QStringLiteral(" (refused: %1)").arg(logname::text(problem)));
    }
  };
  connect(start, &QSpinBox::valueChanged, &dialog, update);
  connect(step, &QSpinBox::valueChanged, &dialog, update);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  update();
  dialog.resize(420, 420);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted || renumbered == numbers) {
    qInfo().noquote() << QStringLiteral("CAM tools renumber: cancelled");
    return;
  }
  QList<int> changed;
  QJsonArray map;
  for (int i = 0; i < numbers.size(); ++i) {
    if (numbers.at(i) != renumbered.at(i)) {
      changed << numbers.at(i);
      map.append(QJsonObject{{QStringLiteral("machine"), id},
                             {QStringLiteral("from"), numbers.at(i)},
                             {QStringLiteral("to"), renumbered.at(i)}});
    }
  }
  // The operations follow their tools: shown before it is applied.
  if (!operationsAllow(changed, tr("These operations cut with tools to renumber and will use them by their new numbers:"),
                       tr("Renumber the tools?"))) {
    qInfo().noquote() << QStringLiteral("CAM tools renumber: cancelled");
    return;
  }
  QJsonArray all;
  for (const QJsonValue& value : toolsOf(machine)) {
    QJsonObject tool = value.toObject();
    const qsizetype at = numbers.indexOf(tool.value(QStringLiteral("number")).toInt());
    if (at >= 0) {
      tool.insert(QStringLiteral("number"), renumbered.at(at));
    }
    all.append(tool);
  }
  m_select = renumbered;
  if (putMachines(QJsonArray{withTools(putForm(machine), all)}, map, tr("Could not renumber the tools"),
                  QStringLiteral("renumber tools"))) {
    qInfo().noquote() << QStringLiteral("CAM tools renumbered: %1 %2 tool(s) from T%3 by %4")
                             .arg(id)
                             .arg(numbers.size())
                             .arg(start->value())
                             .arg(step->value());
    tell(tr("Renumbered %n tool(s).", nullptr, static_cast<int>(numbers.size())));
  }
}

void CamMachinesDialog::editTools() {
  // What several tools share, changed together: a ticked value goes to
  // every one of them; a value they differ in shows empty.
  const QString id = currentMachine();
  const QJsonObject machine = machineJson(id);
  const QList<int> numbers = selectedTools();
  const QJsonArray tools = toolsOf(machine, numbers);
  if (tools.size() < 2) {
    return;
  }
  const bool lathe = isLathe(machine.value(QStringLiteral("machine")).toObject());
  // A value the tools share, as typed back; empty when they differ. A
  // length or a feed is shown in the design's unit (mitcad#6456) with the
  // stored one beside it, which the field gives back while it is left as
  // shown.
  struct Shared {
    QString text;
    std::optional<double> millimetres;
  };
  const auto shared = [&tools](const std::function<Shared(const QJsonObject&)>& of) {
    const Shared first = of(tools.first().toObject());
    for (const QJsonValue& value : tools) {
      const Shared other = of(value.toObject());
      // The stored lengths too: two sizes may round to one text in inches.
      if (other.text != first.text ||
          (first.millimetres && other.millimetres && plain(*other.millimetres) != plain(*first.millimetres))) {
        return Shared{};
      }
    }
    return first;
  };
  const QString unit = m_host.lengthUnit;
  const auto lengthOf = [&unit](const QJsonObject& from, const char* key) {
    const double value = numberOf(from, key);
    return Shared{fieldLengthInUnit(value, unit), value};
  };
  const auto sizeOf = [&lengthOf](const char* key) {
    return [&lengthOf, key](const QJsonObject& tool) {
      return tool.contains(QLatin1String(key)) ? lengthOf(tool, key) : Shared{};
    };
  };
  const auto feedOf = [&lengthOf](const char* key) {
    return [&lengthOf, key](const QJsonObject& tool) {
      const QJsonObject cutting = tool.value(QStringLiteral("cutting")).toObject();
      return cutting.isEmpty() ? Shared{} : lengthOf(cutting, key);
    };
  };
  const auto speedOf = [](const QJsonObject& tool) {
    const QJsonObject cutting = tool.value(QStringLiteral("cutting")).toObject();
    return cutting.isEmpty() ? Shared{} : Shared{plain(numberOf(cutting, "spindle_rpm")), std::nullopt};
  };
  QDialog dialog(this);
  dialog.setObjectName(QStringLiteral("camEditToolsDialog"));
  dialog.setWindowTitle(tr("Edit %n Tools", nullptr, static_cast<int>(tools.size())));
  auto* layout = new QVBoxLayout(&dialog);
  auto* intro = new QLabel(tr("Tick what to change in all %n tools; the rest stays as each tool has it.", nullptr,
                              static_cast<int>(tools.size())));
  intro->setWordWrap(true);
  layout->addWidget(intro);
  auto* form = new QFormLayout;
  layout->addLayout(form);
  struct Row {
    QCheckBox* tick;
    QList<QLineEdit*> edits;
  };
  QList<Row> rows;
  const auto row = [&](const QString& label, const char* objectName, const QList<std::pair<QString, Shared>>& fields) {
    auto* tick = new QCheckBox(label);
    tick->setObjectName(QStringLiteral("%1Tick").arg(QLatin1String(objectName)));
    auto* line = new QHBoxLayout;
    QList<QLineEdit*> edits;
    for (int i = 0; i < fields.size(); ++i) {
      const Shared& value = fields.at(i).second;
      auto* edit = new QLineEdit(value.text);
      if (value.millimetres) {
        showLength(edit, value.text, *value.millimetres);
      }
      edit->setObjectName(QStringLiteral("%1%2").arg(QLatin1String(objectName)).arg(i == 0 ? QString() : QString::number(i)));
      edit->setPlaceholderText(value.text.isEmpty() ? tr("(differs)") : QString());
      if (!fields.at(i).first.isEmpty()) {
        line->addWidget(new QLabel(fields.at(i).first));
      }
      line->addWidget(edit);
      // Typing ticks the row.
      connect(edit, &QLineEdit::textEdited, tick, [tick] { tick->setChecked(true); });
      edits << edit;
    }
    form->addRow(tick, line);
    rows << Row{tick, edits};
  };
  row(lathe ? tr("Overhang") : tr("Stick-Out"), "camToolsLength", {{QString(), shared(sizeOf("length"))}});
  row(lathe ? tr("Depth of Cut") : tr("Flute Length"), "camToolsFluteLength", {{QString(), shared(sizeOf("flute_length"))}});
  if (!lathe) {
    row(tr("Flutes"), "camToolsFlutes",
        {{QString(), shared([](const QJsonObject& tool) {
            return Shared{QString::number(tool.value(QStringLiteral("flutes")).toInt(2)), std::nullopt};
          })}});
    row(tr("Holder"), "camToolsHolder",
        {{QString(), shared([](const QJsonObject& tool) { return Shared{text(tool, "holder"), std::nullopt}; })}});
    row(tr("Speeds and Feeds"), "camToolsCutting",
        {{tr("rpm"), shared(speedOf)},
         {tr("feed/min"), shared(feedOf("feed"))},
         {tr("plunge/min"), shared(feedOf("plunge_feed"))}});
  } else {
    row(tr("Holder Size"), "camToolsDiameter", {{QString(), shared(sizeOf("diameter"))}});
  }
  auto* message = new QLabel;
  message->setObjectName(QStringLiteral("camEditToolsMessage"));
  message->setWordWrap(true);
  layout->addWidget(message);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  layout->addWidget(buttons);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  QJsonArray changed;
  connect(buttons, &QDialogButtonBox::accepted, &dialog, [&] {
    // Each ticked value read once, then given to every tool.
    QJsonObject values;  // key → number (millimetres, a count)
    QJsonObject cleared; // keys taken out (an empty holder or speeds)
    QString problem;
    const auto length = [&](QLineEdit* edit, const QString& what, double* out) {
      if (!readLength(edit, out) || !std::isfinite(*out) || *out < 0.0) {
        problem = lengthRefusal(what, unit);
        return false;
      }
      return true;
    };
    for (const Row& r : std::as_const(rows)) {
      if (!r.tick->isChecked()) {
        continue;
      }
      const QString key = r.edits.first()->objectName();
      double value = 0.0;
      if (key == QStringLiteral("camToolsLength") && length(r.edits.first(), r.tick->text(), &value)) {
        values.insert(QStringLiteral("length"), value);
      } else if (key == QStringLiteral("camToolsFluteLength") && length(r.edits.first(), r.tick->text(), &value)) {
        values.insert(QStringLiteral("flute_length"), value);
      } else if (key == QStringLiteral("camToolsDiameter") && length(r.edits.first(), r.tick->text(), &value)) {
        values.insert(QStringLiteral("diameter"), value);
      } else if (key == QStringLiteral("camToolsFlutes")) {
        bool ok = false;
        const int flutes = r.edits.first()->text().trimmed().toInt(&ok);
        if (!ok || flutes < 1 || flutes > 16) {
          problem = tr("Flutes needs a whole number from 1 to 16.");
        } else {
          values.insert(QStringLiteral("flutes"), flutes);
        }
      } else if (key == QStringLiteral("camToolsHolder")) {
        const QString holder = r.edits.first()->text().trimmed();
        if (holder.isEmpty()) {
          cleared.insert(QStringLiteral("holder"), true);
        } else {
          values.insert(QStringLiteral("holder"), holder);
        }
      } else if (key == QStringLiteral("camToolsCutting")) {
        const bool none =
            std::all_of(r.edits.begin(), r.edits.end(), [](QLineEdit* e) { return e->text().trimmed().isEmpty(); });
        double rpm = 0.0;
        double feed = 0.0;
        double plunge = 0.0;
        if (none) {
          cleared.insert(QStringLiteral("cutting"), true);
        } else if (!evaluate(r.edits.at(0)->text(), QStringLiteral("unitless"), &rpm) || rpm <= 0.0) {
          problem = tr("The spindle speed needs a number of revolutions per minute.");
        } else if (length(r.edits.at(1), tr("The feed"), &feed) && length(r.edits.at(2), tr("The plunge feed"), &plunge)) {
          values.insert(QStringLiteral("cutting"), QJsonObject{{QStringLiteral("spindle_rpm"), rpm},
                                                               {QStringLiteral("feed"), feed},
                                                               {QStringLiteral("plunge_feed"), plunge}});
        }
      }
      if (!problem.isEmpty()) {
        break;
      }
    }
    if (problem.isEmpty() && values.isEmpty() && cleared.isEmpty()) {
      problem = tr("Tick what to change.");
    }
    if (!problem.isEmpty()) {
      message->setText(problem);
      return;
    }
    for (const QJsonValue& value : toolsOf(machine)) {
      QJsonObject tool = value.toObject();
      if (numbers.contains(tool.value(QStringLiteral("number")).toInt())) {
        for (auto it = values.begin(); it != values.end(); ++it) {
          tool.insert(it.key(), it.value());
        }
        for (auto it = cleared.begin(); it != cleared.end(); ++it) {
          tool.remove(it.key());
        }
      }
      changed.append(tool);
    }
    qInfo().noquote() << QStringLiteral("CAM tools edited: %1 %2 tool(s): %3")
                             .arg(id)
                             .arg(numbers.size())
                             .arg((values.keys() + cleared.keys()).join(QLatin1Char(' ')));
    dialog.accept();
  });
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  m_select = numbers;
  if (putTools(id, changed, tr("Could not change the tools"), QStringLiteral("edit tools"))) {
    tell(tr("Changed %n tool(s).", nullptr, static_cast<int>(numbers.size())));
  }
}

void CamMachinesDialog::exportTools(bool csv) {
  const QJsonObject machine = machineJson(currentMachine());
  const QList<int> numbers = selectedTools(true);
  if (machine.isEmpty() || numbers.isEmpty()) {
    return;
  }
  const QJsonObject body = machine.value(QStringLiteral("machine")).toObject();
  const QString suggested = idFrom(text(body, "name")) + (csv ? QStringLiteral("-tools.csv") : QStringLiteral("-tools.json"));
  QString path = dialogSaveFileName(this, csv ? tr("Export Tools to Spreadsheet") : tr("Export Tools"), suggested,
                                    csv ? tr("CSV spreadsheet (*.csv)") : tr("MitCad tools (*.json)"));
  if (path.isEmpty()) {
    return;
  }
  const QString suffix = csv ? QStringLiteral(".csv") : QStringLiteral(".json");
  if (!path.endsWith(suffix, Qt::CaseInsensitive)) {
    path += suffix;
  }
  const QString written = exportText(machine, numbers, csv ? QStringLiteral("csv") : QStringLiteral("tools"));
  if (written.isEmpty()) {
    return;
  }
  const QString error = writeFile(path, written.toUtf8());
  if (!error.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM tools not exported: %1: %2").arg(path, logname::text(error));
    sheetCritical(this, windowTitle(), tr("Could not write %1:\n%2").arg(QDir::toNativeSeparators(path), error));
    return;
  }
  qInfo().noquote() << QStringLiteral("CAM tools exported: %1 tool(s) to %2").arg(numbers.size()).arg(path);
  tell(tr("Wrote %n tool(s) to %1.", nullptr, static_cast<int>(numbers.size())).arg(QDir::toNativeSeparators(path)));
}

void CamMachinesDialog::exportMachine() {
  const QString id = currentMachine();
  const QJsonObject machine = machineJson(id);
  if (machine.isEmpty()) {
    return;
  }
  QString path = dialogSaveFileName(this, tr("Export Machine"), id + QStringLiteral(".json"),
                                    tr("MitCad machine (*.json)"));
  if (path.isEmpty()) {
    return;
  }
  if (!path.endsWith(QStringLiteral(".json"), Qt::CaseInsensitive)) {
    path += QStringLiteral(".json");
  }
  // As a library keeps it, with its id.
  const QString written = exportText(machine, {}, QStringLiteral("machine"));
  if (written.isEmpty()) {
    return;
  }
  const QString error = writeFile(path, written.toUtf8());
  if (!error.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM machine not exported: %1: %2").arg(path, logname::text(error));
    sheetCritical(this, windowTitle(), tr("Could not write %1:\n%2").arg(QDir::toNativeSeparators(path), error));
    return;
  }
  qInfo().noquote() << QStringLiteral("CAM machine exported: %1 to %2").arg(id, path);
  tell(tr("Wrote %1 with its %n tool(s) to %2.", nullptr, static_cast<int>(toolsOf(machine).size()))
           .arg(text(machine.value(QStringLiteral("machine")).toObject(), "name"), QDir::toNativeSeparators(path)));
}

void CamMachinesDialog::importTools() {
  const QString id = currentMachine();
  const QJsonObject machine = machineJson(id);
  if (machine.isEmpty()) {
    return;
  }
  const QString path = dialogOpenFileName(this, tr("Import Tools"), QString(),
                                          tr("Tool files (*.json *.tools);;All files (*)"));
  if (path.isEmpty()) {
    return;
  }
  QJsonObject read;
  try {
    read = m_host.query({{QStringLiteral("query"), QStringLiteral("cam_tools_read")}, {QStringLiteral("path"), path}})
               .toObject();
  } catch (const std::exception& e) {
    const QString reason = QString::fromUtf8(e.what());
    qInfo().noquote() << QStringLiteral("CAM tools not imported: %1: %2").arg(path, logname::text(reason));
    sheetWarning(this, windowTitle(),
                 tr("Could not read %1:\n%2").arg(QDir::toNativeSeparators(path), modelMessage(userText(reason))));
    return;
  }
  const QString kind = text(read, "kind");
  const QJsonArray tools = read.value(QStringLiteral("tools")).toArray();
  const auto reasons = [&read](const QString& key) {
    QStringList lines;
    for (const QJsonValue& value : read.value(key).toArray()) {
      const QJsonObject left = value.toObject();
      const int number = left.value(QStringLiteral("number")).toInt();
      const QString name = text(left, "name").isEmpty() ? tr("A tool without a name") : text(left, "name");
      lines << QStringLiteral("• %1: %2")
                   .arg(number > 0 ? toolLabel(number, name) : name, modelMessage(userText(text(left, "reason"))));
    }
    return lines;
  };
  const QStringList skipped = reasons(QStringLiteral("skipped"));
  const QStringList toCheck = reasons(QStringLiteral("to_check"));
  qInfo().noquote() << QStringLiteral("CAM tools read: %1 (%2): %3 tool(s), %4 skipped")
                           .arg(logname::file(QFileInfo(path).fileName()), kind)
                           .arg(tools.size())
                           .arg(skipped.size());
  if (tools.isEmpty()) {
    sheetInformation(this, windowTitle(),
                     tr("The file has no tool this machine could take.") +
                         (skipped.isEmpty() ? QString()
                                            : QStringLiteral("\n\n") + tr("Not read:") + QStringLiteral("\n") +
                                                  listed(skipped)));
    return;
  }
  // A tool library's records: asked first, with what is not read.
  if (kind == QStringLiteral("library") &&
      sheetQuestion(this, windowTitle(),
                    tr("Add %n milling tool(s) of the tool library to %1?", nullptr, static_cast<int>(tools.size()))
                            .arg(text(machine.value(QStringLiteral("machine")).toObject(), "name")) +
                        (toCheck.isEmpty() ? QString()
                                           : QStringLiteral("\n\n") +
                                                 tr("To check (%n):", nullptr, static_cast<int>(toCheck.size())) +
                                                 QStringLiteral("\n") + listed(toCheck)) +
                        (skipped.isEmpty() ? QString()
                                           : QStringLiteral("\n\n") +
                                                 tr("Not read (%n):", nullptr, static_cast<int>(skipped.size())) +
                                                 QStringLiteral("\n") + listed(skipped)),
                    QMessageBox::Yes | QMessageBox::No, QMessageBox::Yes) != QMessageBox::Yes) {
    return;
  }
  addTools(places().first(), id, tools, tr("Imported"), true, kind == QStringLiteral("library") ? QStringList() : skipped);
}

void CamMachinesDialog::importMachineFile() {
  const QString path = dialogOpenFileName(this, tr("Import Machine"), QString(),
                                          tr("MitCad machine (*.json);;All files (*)"));
  if (path.isEmpty()) {
    return;
  }
  QJsonObject read;
  QString error;
  try {
    read = m_host.query({{QStringLiteral("query"), QStringLiteral("cam_tools_read")}, {QStringLiteral("path"), path}})
               .toObject();
    if (text(read, "kind") != QStringLiteral("machine")) {
      error = tr("It is not a machine file: Export › Machine to File… writes one.");
    }
  } catch (const std::exception& e) {
    error = modelMessage(userText(QString::fromUtf8(e.what())));
  }
  if (!error.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM machine not imported: %1: %2").arg(path, logname::text(error));
    sheetWarning(this, windowTitle(), tr("Could not read %1:\n%2").arg(QDir::toNativeSeparators(path), error));
    return;
  }
  QJsonObject machine = read.value(QStringLiteral("machine")).toObject();
  QString id = text(machine, "id");
  if (id.isEmpty()) {
    id = idFrom(QFileInfo(path).completeBaseName());
  }
  QJsonObject body = machine.value(QStringLiteral("machine")).toObject();
  // A machine of the same id here: replaced only when asked, else added as
  // a copy beside it.
  bool replacing = false;
  const QJsonObject existing = machineJson(id);
  if (!existing.isEmpty()) {
    const int setups = static_cast<int>(existing.value(QStringLiteral("used_by")).toArray().size());
    QString question = tr("%1 has a machine %2 of that id already (%3).")
                           .arg(inLibrary() ? tr("The library") : tr("The design"), id,
                                text(existing.value(QStringLiteral("machine")).toObject(), "name"));
    if (setups > 0) {
      question += QStringLiteral(" ") + tr("%n setup(s) use it: replaced, their operations cut with the file's tools of "
                                           "the same numbers.",
                                           nullptr, setups);
    }
    QMessageBox box(QMessageBox::Question, windowTitle(), question, QMessageBox::NoButton, this);
    QPushButton* replace = box.addButton(tr("Replace It"), QMessageBox::DestructiveRole);
    replace->setObjectName(QStringLiteral("camReplaceMachine"));
    QPushButton* copy = box.addButton(tr("Add as a Copy"), QMessageBox::AcceptRole);
    copy->setObjectName(QStringLiteral("camAddMachineCopy"));
    box.addButton(QMessageBox::Cancel);
    box.setDefaultButton(copy);
    qInfo().noquote() << QStringLiteral("CAM machine import asked: %1 is here already").arg(id);
    prepareModal(&box);
    execDialog(&box);
    if (box.clickedButton() == copy) {
      QString copyId = id + QStringLiteral("-2");
      for (int n = 3; !machineJson(copyId).isEmpty(); ++n) {
        copyId = QStringLiteral("%1-%2").arg(id).arg(n);
      }
      id = copyId;
      body.insert(QStringLiteral("name"), tr("%1 (copy)").arg(text(body, "name")).left(120));
    } else if (box.clickedButton() == replace) {
      replacing = true;
    } else {
      qInfo().noquote() << QStringLiteral("CAM machine import cancelled: %1").arg(id);
      return;
    }
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_machine_put")},
                      {QStringLiteral("machine"), QJsonObject{{QStringLiteral("id"), id},
                                                              {QStringLiteral("machine"), body},
                                                              {QStringLiteral("tools"), machine.value(QStringLiteral("tools"))}}}};
  // A library never replaces an entry unasked.
  if (inLibrary() && !replacing) {
    command.insert(QStringLiteral("new"), true);
  }
  if (run(command, tr("Could not add the machine"), QStringLiteral("import machine file"))) {
    qInfo().noquote() << QStringLiteral("CAM machine imported: %1 from file %2%3")
                             .arg(id, logname::file(QFileInfo(path).fileName()),
                                  replacing ? QStringLiteral(", replaced") : QString());
    selectMachine(id);
  }
}

bool CamMachinesDialog::eventFilter(QObject* watched, QEvent* event) {
  // Tools dragged from the table onto another machine in the list: copied
  // there, moved with Shift.
  if (m_list != nullptr && watched == m_list->viewport()) {
    const auto target = [this](QDropEvent* drop) {
      const QListWidgetItem* item = m_list->itemAt(drop->position().toPoint());
      const QString id = item != nullptr ? item->data(Qt::UserRole).toString() : QString();
      return drop->source() == m_tools && id != currentMachine() ? id : QString();
    };
    switch (event->type()) {
    case QEvent::DragEnter:
    case QEvent::DragMove: {
      auto* drag = static_cast<QDragMoveEvent*>(event);
      if (drag->source() != m_tools) {
        return false;
      }
      // Copied in the drag itself: the table keeps its rows.
      drag->setDropAction(Qt::CopyAction);
      if (event->type() == QEvent::DragEnter || !target(drag).isEmpty()) {
        drag->accept();
      } else {
        drag->ignore();
      }
      return true;
    }
    case QEvent::Drop: {
      auto* drop = static_cast<QDropEvent*>(event);
      const QString id = target(drop);
      if (id.isEmpty()) {
        drop->ignore();
        return true;
      }
      const bool move = drop->modifiers().testFlag(Qt::ShiftModifier);
      drop->setDropAction(Qt::CopyAction);
      drop->accept();
      // After the drag has ended: asking and refreshing inside it is not safe.
      afterEventWhenReadable(this, [this, id, move] { transferTools(places().first(), id, move); });
      return true;
    }
    default:
      break;
    }
  }
  return QDialog::eventFilter(watched, event);
}

// The Tool Library's crib and design views (ML2)

void CamMachinesDialog::actFor(const QString& machine, const QList<int>& numbers) {
  refresh();
  selectMachine(machine);
  m_given = numbers;
}

void CamMachinesDialog::fillToolsMenu(QMenu* menu) {
  fillToolMenu(menu, false);
  // The Tool Library selects in its own table.
  if (QAction* all = menu->findChild<QAction*>(QStringLiteral("camToolSelectAll"))) {
    menu->removeAction(all);
  }
  menu->addSeparator();
  QAction* in = menu->addAction(tr("Import Tools from File…"));
  in->setObjectName(QStringLiteral("camToolsImportFile"));
  in->setToolTip(tr("Adds a file's tools to the machine: MitCad tools or machine files, tool libraries"));
  connect(in, &QAction::triggered, this, [this] { importTools(); });
  const bool chosen = m_given.has_value() && !m_given->isEmpty();
  const bool any = !selectedTools(true).isEmpty();
  QAction* out = menu->addAction(chosen ? tr("Export Selected Tools to File…") : tr("Export All Tools to File…"));
  out->setObjectName(QStringLiteral("camToolsExportFile"));
  out->setEnabled(any);
  connect(out, &QAction::triggered, this, [this] { exportTools(false); });
  QAction* csv = menu->addAction(chosen ? tr("Export Selected Tools to Spreadsheet (CSV)…")
                                        : tr("Export All Tools to Spreadsheet (CSV)…"));
  csv->setObjectName(QStringLiteral("camToolsExportCsv"));
  csv->setEnabled(any);
  connect(csv, &QAction::triggered, this, [this] { exportTools(true); });
  // Every job, in the submenus too: the Tool Library reads the tools again.
  for (QAction* action : menu->findChildren<QAction*>()) {
    connect(action, &QAction::triggered, this,
            [this] { QTimer::singleShot(0, this, [this] { emit toolsChanged(); }); });
  }
}

bool CamMachinesDialog::transferTo(const QString& library, const QString& to, bool move) {
  for (const Place& place : places()) {
    const bool here = library.isEmpty() ? place.host.library.isEmpty() && place.host.design
                                        : place.host.library == library;
    if (here) {
      transferTools(place, to, move);
      emit toolsChanged();
      return true;
    }
  }
  return false;
}

} // namespace mitcad

