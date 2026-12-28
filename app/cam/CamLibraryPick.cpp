// SPDX-License-Identifier: MIT
#include "CamLibraryPick.hpp"
#include "CamLibraryItems.hpp"
#include "CamMachinesShared.hpp"

#include <QCheckBox>
#include <QDebug>
#include <QDialog>
#include <QDialogButtonBox>
#include <QHBoxLayout>
#include <QHash>
#include <QHeaderView>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPushButton>
#include <QSet>
#include <QSpinBox>
#include <QTreeWidget>
#include <QVBoxLayout>

#include <algorithm>
#include <exception>
#include <functional>

#include "../framework/ModelMessages.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/UserText.hpp"
#include "../print/LibraryPlaces.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad::campick {

using cammachines::libraryLabel;
using cammachines::numberOf;
using cammachines::shapeName;
using cammachines::text;
using cammachines::toolsOf;

namespace {

constexpr int kEntryRole = Qt::UserRole + 10;

QJsonObject ask(const Host& host, QJsonObject query) {
  if (!host.projectFolder.isEmpty()) {
    query.insert(QStringLiteral("project"), host.projectFolder);
  }
  try {
    return host.query(query).toObject();
  } catch (const std::exception& e) {
    qInfo().noquote() << QStringLiteral("CAM library pick: %1 not read: %2")
                             .arg(query.value(QStringLiteral("query")).toString(), logname::text(QString::fromUtf8(e.what())));
    return {};
  }
}

bool run(QWidget* parent, const Host& host, QJsonObject command, const QString& title, const QString& failed,
         QJsonObject* result = nullptr) {
  if (!host.projectFolder.isEmpty()) {
    command.insert(QStringLiteral("project"), host.projectFolder);
  }
  if (host.run(command, result)) {
    return true;
  }
  const QString error = host.lastError ? host.lastError() : QString();
  qInfo().noquote() << QStringLiteral("CAM library pick: %1 refused: %2")
                           .arg(command.value(QStringLiteral("cmd")).toString(), logname::text(error));
  QMessageBox::warning(parent, title, QStringLiteral("%1:\n%2").arg(failed, modelMessage(userText(error))));
  return false;
}

QString lengthOf(const Host& host, double mm) {
  return host.lengthText ? host.lengthText(mm) : cammachines::plain(mm);
}

// The rows that are a choice, in the tree's order.
void collectRows(QTreeWidgetItem* under, QList<QTreeWidgetItem*>& rows) {
  for (int i = 0; i < under->childCount(); ++i) {
    QTreeWidgetItem* row = under->child(i);
    if (row->data(0, kEntryRole).isValid()) {
      rows << row;
    } else {
      collectRows(row, rows);
    }
  }
}

QList<QTreeWidgetItem*> choices(QTreeWidget* tree) {
  QList<QTreeWidgetItem*> rows;
  collectRows(tree->invisibleRootItem(), rows);
  return rows;
}

// Typed text narrows the tree's rows (any column); a heading stays while a
// row under it is shown.
void filterTree(QTreeWidget* tree, const QString& typed) {
  const QStringList words = typed.simplified().split(QLatin1Char(' '), Qt::SkipEmptyParts);
  const std::function<int(QTreeWidgetItem*)> filter = [&](QTreeWidgetItem* under) {
    int shown = 0;
    for (int i = 0; i < under->childCount(); ++i) {
      QTreeWidgetItem* row = under->child(i);
      int here = 0;
      if (row->data(0, kEntryRole).isValid()) {
        QString all;
        for (int c = 0; c < tree->columnCount(); ++c) {
          all += row->text(c) + QLatin1Char(' ');
        }
        here = std::all_of(words.begin(), words.end(),
                           [&all](const QString& w) { return all.contains(w, Qt::CaseInsensitive); })
                   ? 1
                   : 0;
      } else {
        here = filter(row);
      }
      row->setHidden(here == 0);
      shown += here;
    }
    return shown;
  };
  filter(tree->invisibleRootItem());
}

// The place's heading, bold, not a choice: the groups and the order of the
// CNC Libraries window (mitcad#7226).
QTreeWidgetItem* placeRow(QTreeWidget* tree, const QString& place) {
  auto* heading = new QTreeWidgetItem(tree, {placeName(place)});
  heading->setFlags(Qt::ItemIsEnabled);
  QFont bold = heading->font(0);
  bold.setBold(true);
  heading->setFont(0, bold);
  return heading;
}

// The window's host as the item lists take it.
CamMachinesDialog::Host listHost(const Host& host) {
  CamMachinesDialog::Host made;
  made.query = host.query;
  made.run = host.run;
  made.lastError = host.lastError;
  made.lengthText = host.lengthText;
  made.projectFolder = host.projectFolder;
  made.design = false; // the libraries' items alone
  return made;
}

} // namespace

QString machineFromLibrary(QWidget* parent, const Host& host, const QJsonArray& designMachines) {
  const QString title = QObject::tr("From Machine Library");
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("camPickMachine"));
  dialog.setWindowTitle(title);
  dialog.resize(620, 420);
  auto* layout = new QVBoxLayout(&dialog);
  auto* said = new QLabel(QObject::tr("Choose a machine: it is copied with its tool crib into this design."));
  said->setWordWrap(true);
  layout->addWidget(said);
  auto* search = new QLineEdit;
  search->setObjectName(QStringLiteral("camPickMachineSearch"));
  search->setPlaceholderText(QObject::tr("Search: name, controller…"));
  search->setClearButtonEnabled(true);
  layout->addWidget(search);
  auto* tree = new QTreeWidget;
  tree->setObjectName(QStringLiteral("camPickMachineTree"));
  panel::setCompactIndentation(tree, panel::Indent::GroupedList);
  tree->setHeaderLabels({QObject::tr("Machine"), QObject::tr("Controller"), QObject::tr("Tools")});
  tree->setRootIsDecorated(false);
  tree->setColumnWidth(0, 300);
  layout->addWidget(tree, 1);
  QHash<QString, QTreeWidgetItem*> groups;
  QStringList listedIds;
  int count = 0;
  for (const LibraryItem& item : camlibrary::machines(listHost(host))) {
    if (item.hidden) {
      continue; // out of the pickers too, as the print library's
    }
    QTreeWidgetItem*& group = groups[item.place];
    if (group == nullptr) {
      group = placeRow(tree, item.place);
    }
    auto* row = new QTreeWidgetItem(group, {item.name, text(item.row, "controller"),
                                            QString::number(item.row.value(QStringLiteral("tools")).toInt())});
    row->setData(0, kEntryRole, item.row);
    listedIds << QStringLiteral("%1/%2").arg(item.library, item.id);
    ++count;
  }
  tree->expandAll();
  if (count == 0) {
    said->setText(QObject::tr("Your machine library has no machines yet: make one in CNC Libraries › Machines (New "
                              "Machine…, or Save to My Library from a design)."));
  }
  QObject::connect(search, &QLineEdit::textChanged, tree, [tree](const QString& typed) {
    filterTree(tree, typed);
    // One machine left: chosen.
    QList<QTreeWidgetItem*> left = choices(tree);
    left.removeIf([](const QTreeWidgetItem* row) { return row->isHidden(); });
    if (left.size() == 1) {
      tree->setCurrentItem(left.first());
    }
  });
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setText(QObject::tr("Add to Design"));
  ok->setEnabled(false);
  layout->addWidget(buttons);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  QObject::connect(tree, &QTreeWidget::itemSelectionChanged, &dialog, [tree, ok] {
    ok->setEnabled(tree->currentItem() != nullptr && tree->currentItem()->data(0, kEntryRole).isValid());
  });
  QObject::connect(tree, &QTreeWidget::itemDoubleClicked, &dialog, [&dialog](QTreeWidgetItem* item) {
    if (item->data(0, kEntryRole).isValid()) {
      dialog.accept();
    }
  });
  qInfo().noquote() << QStringLiteral("CAM pick machine: %1 library machine(s): %2")
                           .arg(count)
                           .arg(listedIds.join(QStringLiteral(", ")));
  if (dialog.exec() != QDialog::Accepted || tree->currentItem() == nullptr) {
    qInfo().noquote() << QStringLiteral("CAM pick machine: cancelled");
    return {};
  }
  const QJsonObject entry = tree->currentItem()->data(0, kEntryRole).toJsonObject();
  const QString wanted = text(entry, "id");
  // Never over a machine of the design by that id: the copy takes a free
  // one, router-2, router-3, …
  const auto taken = [&designMachines](const QString& id) {
    return std::any_of(designMachines.begin(), designMachines.end(),
                       [&id](const QJsonValue& value) { return text(value.toObject(), "id") == id; });
  };
  QString id = wanted;
  for (int n = 2; taken(id); ++n) {
    id = QStringLiteral("%1-%2").arg(wanted.left(56)).arg(n);
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_machine_from_library")},
                      {QStringLiteral("library"), text(entry, "library")},
                      {QStringLiteral("id"), wanted}};
  if (id != wanted) {
    command.insert(QStringLiteral("as_id"), id);
  }
  QJsonObject result;
  if (!run(parent, host, command, title, QObject::tr("Could not add the machine to the design"), &result)) {
    return {};
  }
  const QString added = result.value(QStringLiteral("machine")).toString(id);
  qInfo().noquote() << QStringLiteral("CAM pick machine: %1 from %2 library as %3")
                           .arg(wanted, text(entry, "library"), added);
  return added;
}

int toolFromLibrary(QWidget* parent, const Host& host, const QJsonObject& machine,
                    const std::function<bool(const QJsonObject&)>& fits) {
  const QString title = QObject::tr("From Tool Library");
  const QString machineId = text(machine, "id");
  const QJsonObject body = machine.value(QStringLiteral("machine")).toObject();
  const QString machineName = text(body, "name").isEmpty() ? machineId : text(body, "name");
  // The design's numbers, and the crib's when the machine came from one.
  QSet<int> designTaken;
  for (const QJsonValue& value : toolsOf(machine)) {
    designTaken.insert(value.toObject().value(QStringLiteral("number")).toInt());
  }
  const QJsonObject origin = machine.value(QStringLiteral("origin")).toObject();
  const QString cribLibrary = text(origin, "library");
  const QString cribId = text(origin, "id");
  QSet<int> cribTaken;
  bool crib = false;
  if (!cribId.isEmpty() && (cribLibrary == QStringLiteral("user") || cribLibrary == QStringLiteral("project"))) {
    const QJsonObject read = ask(host, {{QStringLiteral("query"), QStringLiteral("cam_library_machine")},
                                        {QStringLiteral("library"), cribLibrary},
                                        {QStringLiteral("id"), cribId}});
    const QJsonObject cribMachine = read.value(QStringLiteral("machine")).toObject();
    crib = !cribMachine.isEmpty();
    for (const QJsonValue& value : toolsOf(cribMachine)) {
      cribTaken.insert(value.toObject().value(QStringLiteral("number")).toInt());
    }
  }
  const auto nextFree = [&designTaken, &cribTaken](bool both) {
    int n = 1;
    while (designTaken.contains(n) || (both && cribTaken.contains(n))) {
      ++n;
    }
    return n;
  };

  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("camPickTool"));
  dialog.setWindowTitle(title);
  dialog.resize(760, 520);
  auto* layout = new QVBoxLayout(&dialog);
  auto* said = new QLabel(QObject::tr("Choose a tool of your standard libraries for %1 (only those this operation "
                                      "cuts with are listed).")
                              .arg(machineName));
  said->setWordWrap(true);
  layout->addWidget(said);
  auto* search = new QLineEdit;
  search->setObjectName(QStringLiteral("camPickToolSearch"));
  search->setPlaceholderText(QObject::tr("Search: name, kind, diameter…"));
  search->setClearButtonEnabled(true);
  layout->addWidget(search);
  auto* tree = new QTreeWidget;
  tree->setObjectName(QStringLiteral("camPickToolTree"));
  panel::setCompactIndentation(tree, panel::Indent::GroupedList);
  tree->setColumnCount(5);
  tree->setColumnWidth(0, 300);
  tree->setColumnWidth(1, 140);
  layout->addWidget(tree, 1);
  int count = 0;
  QStringList kinds;
  QHash<QString, QTreeWidgetItem*> places;
  for (const LibraryItem& item : camlibrary::tools(listHost(host))) {
    if (item.kind != QStringLiteral("tool_library")) {
      continue;
    }
    const QJsonObject library = item.row;
    QTreeWidgetItem* group = nullptr;
    for (const QJsonValue& entryValue : library.value(QStringLiteral("tools")).toArray()) {
      const QJsonObject entry = entryValue.toObject();
      const QJsonObject tool = entry.value(QStringLiteral("tool")).toObject();
      if (tool.isEmpty() || !fits(tool)) {
        continue;
      }
      if (group == nullptr) {
        QTreeWidgetItem*& place = places[item.place];
        if (place == nullptr) {
          place = placeRow(tree, item.place);
        }
        group = new QTreeWidgetItem(place, {item.name});
        group->setFlags(Qt::ItemIsEnabled);
      }
      const QString kind = text(tool.value(QStringLiteral("shape")).toObject(), "kind");
      if (!kinds.contains(kind)) {
        kinds << kind;
      }
      auto* row = new QTreeWidgetItem(group);
      row->setText(0, text(tool, "name"));
      row->setText(1, shapeName(kind));
      if (tool.contains(QStringLiteral("diameter"))) {
        row->setText(2, lengthOf(host, numberOf(tool, "diameter")));
      }
      if (!cammachines::latheKinds().contains(kind) && tool.contains(QStringLiteral("flutes"))) {
        row->setText(3, QString::number(tool.value(QStringLiteral("flutes")).toInt()));
      }
      if (tool.contains(QStringLiteral("flute_length"))) {
        row->setText(4, lengthOf(host, numberOf(tool, "flute_length")));
      }
      QJsonObject picked = entry;
      picked.insert(QStringLiteral("library"), text(library, "library"));
      picked.insert(QStringLiteral("file"), text(library, "id"));
      row->setData(0, kEntryRole, picked);
      ++count;
    }
  }
  // The sizes named for the tools listed: a lathe tool's are its holder
  // size and depth of cut, and it has no flutes.
  const cammachines::SizeNames sizes = cammachines::sizeNames(kinds);
  tree->setHeaderLabels({QObject::tr("Name"), QObject::tr("Kind"), sizes.diameter, QObject::tr("Flutes"), sizes.fluteLength});
  tree->setColumnHidden(3, !kinds.isEmpty() && std::all_of(kinds.begin(), kinds.end(), [](const QString& k) {
    return cammachines::latheKinds().contains(k);
  }));
  tree->expandAll();
  if (count == 0) {
    said->setText(QObject::tr("Your standard libraries have no tool this operation cuts with: add one in CNC "
                              "Libraries › Tools."));
  }
  QObject::connect(search, &QLineEdit::textChanged, tree, [tree](const QString& typed) { filterTree(tree, typed); });

  auto* numberLine = new QHBoxLayout;
  numberLine->addWidget(new QLabel(QObject::tr("Tool number:")));
  auto* number = new QSpinBox;
  number->setObjectName(QStringLiteral("camPickToolNumber"));
  number->setRange(1, 999);
  number->setPrefix(QStringLiteral("T"));
  numberLine->addWidget(number);
  auto* numberNote = new QLabel;
  numberNote->setObjectName(QStringLiteral("camPickToolNumberNote"));
  numberLine->addWidget(numberNote, 1);
  layout->addLayout(numberLine);
  auto* alsoCrib = new QCheckBox(QObject::tr("Also add to %1's tool crib in %2")
                                     .arg(machineName, libraryLabel(cribLibrary)));
  alsoCrib->setObjectName(QStringLiteral("camPickToolAlsoCrib"));
  alsoCrib->setToolTip(QObject::tr("The tool goes into the machine's tool crib under this number, for its next designs"));
  alsoCrib->setVisible(crib);
  alsoCrib->setChecked(crib);
  layout->addWidget(alsoCrib);
  number->setValue(nextFree(crib));

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setText(QObject::tr("Add to Design"));
  layout->addWidget(buttons);
  const auto check = [&] {
    const int n = number->value();
    QString why;
    if (designTaken.contains(n)) {
      why = QObject::tr("T%1 is taken in this design's %2.").arg(n).arg(machineName);
    } else if (alsoCrib->isChecked() && cribTaken.contains(n)) {
      why = QObject::tr("T%1 is taken in the tool crib: choose another number or untick the crib.").arg(n);
    }
    numberNote->setText(why);
    const QTreeWidgetItem* item = tree->currentItem();
    ok->setEnabled(why.isEmpty() && item != nullptr && item->data(0, kEntryRole).isValid());
  };
  QObject::connect(number, &QSpinBox::valueChanged, &dialog, check);
  QObject::connect(alsoCrib, &QCheckBox::toggled, &dialog, [&](bool on) {
    // A number free in the design and (ticked) in the crib too.
    if (designTaken.contains(number->value()) || (on && cribTaken.contains(number->value()))) {
      number->setValue(nextFree(on));
    }
    check();
  });
  QObject::connect(tree, &QTreeWidget::itemSelectionChanged, &dialog, check);
  QObject::connect(tree, &QTreeWidget::itemDoubleClicked, &dialog, [&](QTreeWidgetItem*) {
    if (ok->isEnabled()) {
      dialog.accept();
    }
  });
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  check();
  qInfo().noquote() << QStringLiteral("CAM pick tool: %1 tool(s) for %2, T%3 offered%4")
                           .arg(count)
                           .arg(machineId)
                           .arg(number->value())
                           .arg(crib ? QStringLiteral(", crib %1 %2").arg(cribLibrary, cribId) : QString());
  if (dialog.exec() != QDialog::Accepted || tree->currentItem() == nullptr ||
      !tree->currentItem()->data(0, kEntryRole).isValid()) {
    qInfo().noquote() << QStringLiteral("CAM pick tool: cancelled");
    return 0;
  }
  const QJsonObject picked = tree->currentItem()->data(0, kEntryRole).toJsonObject();
  const int chosen = number->value();
  const QJsonObject from{{QStringLiteral("library"), text(picked, "library")},
                         {QStringLiteral("file"), text(picked, "file")},
                         {QStringLiteral("tool"), text(picked, "id")}};
  // The library tool as the design takes it (Add to Design's way); with
  // the crib, the crib's entry as written, so that the design's copy
  // matches its crib.
  QJsonObject tool = picked.value(QStringLiteral("tool")).toObject();
  QJsonObject source = from;
  source.insert(QStringLiteral("version"), picked.value(QStringLiteral("version")));
  tool.insert(QStringLiteral("source"), source);
  const bool toCrib = crib && alsoCrib->isChecked();
  if (toCrib) {
    if (!run(parent, host,
             {{QStringLiteral("cmd"), QStringLiteral("cam_crib_add")},
              {QStringLiteral("library"), cribLibrary},
              {QStringLiteral("machine"), cribId},
              {QStringLiteral("from"), from},
              {QStringLiteral("number"), chosen}},
             title, QObject::tr("Could not add the tool to the tool crib"))) {
      return 0;
    }
    const QJsonObject read = ask(host, {{QStringLiteral("query"), QStringLiteral("cam_library_machine")},
                                        {QStringLiteral("library"), cribLibrary},
                                        {QStringLiteral("id"), cribId}});
    for (const QJsonValue& value : toolsOf(read.value(QStringLiteral("machine")).toObject())) {
      if (value.toObject().value(QStringLiteral("number")).toInt() == chosen) {
        tool = value.toObject();
      }
    }
  }
  tool.insert(QStringLiteral("number"), chosen);
  QJsonArray tools = toolsOf(machine);
  tools.append(tool);
  QJsonObject put = cammachines::putForm(machine);
  QJsonObject toolList = put.value(QStringLiteral("tools")).toObject();
  toolList.insert(QStringLiteral("tools"), tools);
  put.insert(QStringLiteral("tools"), toolList);
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_machine_put")}, {QStringLiteral("machine"), put}};
  if (!host.run(command, nullptr)) {
    const QString error = host.lastError ? host.lastError() : QString();
    qInfo().noquote() << QStringLiteral("CAM library pick: cam_machine_put refused: %1").arg(logname::text(error));
    QMessageBox::warning(parent, title,
                         QStringLiteral("%1:\n%2").arg(toCrib ? QObject::tr("The tool crib has the tool now, but it "
                                                                            "could not be added to the design")
                                                              : QObject::tr("Could not add the tool to the design"),
                                                       modelMessage(userText(error))));
    return 0;
  }
  qInfo().noquote() << QStringLiteral("CAM pick tool: %1 as T%2 in %3%4")
                           .arg(text(tool, "name"))
                           .arg(chosen)
                           .arg(machineId, toCrib ? QStringLiteral(" and its crib") : QString());
  return chosen;
}

} // namespace mitcad::campick
