// SPDX-License-Identifier: MIT
// The Sheet Rules Library window (mitcad#6984; SheetRulesLibraryDialog.hpp).
#include "SheetRulesLibraryDialog.hpp"

#include <algorithm>
#include <exception>
#include <initializer_list>
#include <utility>

#include <QAbstractItemView>
#include <QCoreApplication>
#include <QDebug>
#include <QDesktopServices>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QFont>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPushButton>
#include <QRegularExpression>
#include <QShortcut>
#include <QTimer>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QUrl>
#include <QVBoxLayout>

#include "../browser/DocumentHost.hpp"
#include "../commands/SheetRulesChoices.hpp"
#include "../framework/Command.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Icons.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "../print/PrintLibrary.hpp"
#include "SheetRulesForm.hpp"

namespace mitcad {

namespace {

constexpr int kKeyRole = Qt::UserRole + 1;

const QString kDesign = QStringLiteral("design");
const QString kProject = QStringLiteral("project");
const QString kUser = QStringLiteral("user");
const QString kBuiltIn = QStringLiteral("built_in");

QString text(const QJsonObject& object, const char* field) { return object.value(QLatin1String(field)).toString(); }

QString categoryTitle(const QString& place, const QString& category) {
  return place == kBuiltIn ? QCoreApplication::translate("Choice", category.toUtf8().constData()) : category;
}

QString placeKey(const QString& place) { return place; }
QString categoryKey(const QString& place, const QString& category) { return place + QStringLiteral("//") + category; }
QString rulesKey(const QString& place, const QString& id) { return place + QLatin1Char('/') + id; }

// The place's name in the logs, in English whatever the language.
QString placeLog(const QString& place) {
  return place == kDesign    ? QStringLiteral("This design")
         : place == kProject ? QStringLiteral("This project")
         : place == kUser    ? QStringLiteral("My library")
                             : QStringLiteral("Built-in");
}

} // namespace

SheetRulesLibraryDialog::SheetRulesLibraryDialog(DocumentHost& host, QWidget* parent)
    : QDialog(parent), m_hosts(host), m_document(host) {
  setObjectName(QStringLiteral("sheetRulesLibrary"));
  setWindowTitle(tr("Sheet Rules Library"));
  setWindowIcon(themeIcon(QStringLiteral("sheet-rules")));
  m_search = new QLineEdit(this);
  m_search->setObjectName(QStringLiteral("sheetRulesSearch"));
  m_search->setPlaceholderText(tr("Search"));
  m_search->setAccessibleName(tr("Search sheet rules"));
  m_search->setClearButtonEnabled(true);
  m_tree = new QTreeWidget(this);
  m_tree->setObjectName(QStringLiteral("sheetRulesTree"));
  m_tree->setAccessibleName(tr("Sheet rules by place and category"));
  m_tree->setHeaderLabels({tr("Name"), tr("Thickness"), tr("Bend Radius"), tr("Allowance"), tr("Material"),
                           tr("Version"), tr("Status")});
  m_tree->header()->setSectionResizeMode(QHeaderView::ResizeToContents);
  m_tree->setRootIsDecorated(false);
  styleItemList(m_tree);
  panel::setCompactIndentation(m_tree, panel::Indent::Tree);
  m_message = new QLabel(this);
  m_message->setObjectName(QStringLiteral("sheetRulesMessage"));
  m_message->setWordWrap(true);
  m_message->hide();
  m_problems = new QLabel(this);
  m_problems->setObjectName(QStringLiteral("sheetRulesProblems"));
  m_problems->setWordWrap(true);

  const auto button = [this](const char* name, const QString& label, const QString& tip, auto&& call) {
    auto* made = new QPushButton(label, this);
    made->setObjectName(QLatin1String(name));
    made->setToolTip(tip);
    made->setAutoDefault(false);
    connect(made, &QPushButton::clicked, this, std::forward<decltype(call)>(call));
    return made;
  };
  m_new = button("sheetRulesNew", tr("New…"), tr("New sheet rules in My library or This project"), [this] { newRules(); });
  m_edit = button("sheetRulesEdit", tr("Edit…"),
                  tr("Changes the selected rules; designs keep their copies until they take the change"),
                  [this] { editRules(); });
  m_rename = button("sheetRulesRename", tr("Rename…"), tr("Gives the selected library rules another name"),
                    [this] { renameRules(); });
  m_duplicate = button("sheetRulesDuplicate", tr("Duplicate"),
                       tr("A copy of the selected rules to edit, also of built-in ones"), [this] { duplicateRules(); });
  m_delete = button("sheetRulesDelete", tr("Delete"), tr("Deletes the selected library rules; designs keep their copies"),
                    [this] { deleteRules(); });
  m_copy = button("sheetRulesCopyTo", tr("Copy to ▾"),
                  tr("Copies the selected rules to a library, a design's with the values they have now"),
                  [this] { copyRules(); });
  m_detach = button("sheetRulesDetach", tr("Detach from Library"),
                    tr("The design's rules keep their values and are never offered the library's changes"),
                    [this] { detachRules(); });
  m_import = button("sheetRulesImport", tr("Import…"), tr("Reads a file of sheet rules into My library or This project"),
                    [this] { importRules(); });
  m_export = button("sheetRulesExport", tr("Export…"),
                    tr("Writes the selected rules, or all of the selected place or category, to a file"),
                    [this] { exportRules(); });
  m_folder = button("sheetRulesFolder", tr("Show Folder"), tr("Opens the folder of the selected place's rules"),
                    [this] { showFolder(); });
  auto* reread = button("sheetRulesRefresh", tr("Refresh"),
                        tr("Reads the rules again, also those put in the folder by hand"), [this] { refresh(); });

  m_updatesPart = new QWidget(this);
  m_updates = new QTreeWidget(m_updatesPart);
  m_updates->setObjectName(QStringLiteral("sheetRulesUpdates"));
  m_updates->setHeaderLabels({tr("Sheet Rules"), tr("Library Rules"), tr("Version")});
  m_updates->setSelectionMode(QAbstractItemView::ExtendedSelection);
  m_updates->setRootIsDecorated(false);
  m_updates->setMaximumHeight(110);
  panel::setCompactIndentation(m_updates, panel::Indent::Flat);
  m_update = button("sheetRulesUpdate", tr("Update"), tr("The selected rules take the library's newer values"),
                    [this] { takeUpdates(false); });
  m_updateAll = button("sheetRulesUpdateAll", tr("Update All"), tr("Every listed rule takes the library's newer values"),
                       [this] { takeUpdates(true); });
  m_keep = button("sheetRulesKeep", tr("Keep These"),
                  tr("The selected rules keep their own values; this version is not offered again"),
                  [this] { keepUpdates(); });

  const auto line = [](std::initializer_list<QPushButton*> buttons) {
    auto* row = new QHBoxLayout;
    for (QPushButton* each : buttons) {
      row->addWidget(each);
    }
    row->addStretch(1);
    return row;
  };
  auto* updates = new QVBoxLayout(m_updatesPart);
  updates->setContentsMargins(0, 0, 0, 0);
  updates->addWidget(new QLabel(tr("Newer library rules for this design"), m_updatesPart));
  updates->addWidget(m_updates);
  updates->addLayout(line({m_update, m_updateAll, m_keep}));
  auto* close = new QDialogButtonBox(QDialogButtonBox::Close, this);
  close->button(QDialogButtonBox::Close)->setAutoDefault(false);
  connect(close, &QDialogButtonBox::rejected, this, &QDialog::reject);

  auto* layout = new QVBoxLayout(this);
  layout->addWidget(m_search);
  layout->addWidget(m_tree, 1);
  layout->addWidget(m_message);
  layout->addWidget(m_problems);
  layout->addLayout(line({m_new, m_edit, m_rename, m_duplicate, m_delete, m_copy, m_detach}));
  layout->addLayout(line({m_import, m_export, m_folder, reread}));
  layout->addWidget(m_updatesPart);
  layout->addWidget(close);

  connect(m_search, &QLineEdit::textChanged, this, [this] {
    showList();
    updateButtons();
    logList();
  });
  connect(m_tree, &QTreeWidget::currentItemChanged, this, [this](QTreeWidgetItem* item) {
    if (m_building) {
      return;
    }
    m_current = item != nullptr ? item->data(0, kKeyRole).toString() : QString();
    setMessage(QString());
    updateButtons();
    logSelection();
    // Once the click is over: the question has a loop of its own.
    QTimer::singleShot(0, this, [this] { askChanged(); });
  });
  connect(m_tree, &QTreeWidget::itemDoubleClicked, this, [this] {
    if (m_edit->isEnabled()) {
      editRules();
    }
  });
  auto* rename = new QShortcut(QKeySequence(Qt::Key_F2), m_tree);
  rename->setContext(Qt::WidgetShortcut);
  connect(rename, &QShortcut::activated, this, [this] {
    if (m_rename->isEnabled()) {
      renameRules();
    }
  });
  connect(m_updates, &QTreeWidget::itemSelectionChanged, this, &SheetRulesLibraryDialog::updateButtons);
  resize(860, 640);
  refresh();
}

QJsonObject SheetRulesLibraryDialog::withProject(QJsonObject command) const {
  if (inProject()) {
    command.insert(QStringLiteral("project"), m_project);
  }
  return command;
}

void SheetRulesLibraryDialog::setMessage(const QString& message) {
  m_message->setText(message);
  m_message->setVisible(!message.isEmpty());
}

bool SheetRulesLibraryDialog::run(const QJsonObject& command, QJsonObject* result) {
  PrintItemsHost& host = m_hosts.current();
  bool done = false;
  m_refusal.clear();
  if (!host.canChangePrintSettings()) {
    m_refusal = host.changeBlockedReason();
  } else {
    done = host.runModelCommand(withProject(command), result);
    if (!done && !host.lastCancelled()) {
      m_refusal = modelMessage(host.lastError());
    }
  }
  qDebug().noquote() << QStringLiteral("Sheet rules library %1: %2")
                            .arg(text(command, "cmd"), done ? QStringLiteral("done") : QStringLiteral("refused"));
  const QString refusal = m_refusal;
  refresh();
  setMessage(refusal);
  return done;
}

void SheetRulesLibraryDialog::refresh() {
  // A design opened or closed meanwhile: on its model now.
  m_hosts.choose();
  PrintItemsHost& host = m_hosts.current();
  m_project = host.projectFolder();
  m_library = {};
  setMessage(QString());
  try {
    m_library =
        host.model().queryObject(withProject({{QStringLiteral("query"), QStringLiteral("sheet_rules_library")}}));
  } catch (const std::exception& error) {
    setMessage(modelMessage(QString::fromUtf8(error.what())));
  }
  showList();
  showUpdates();
  QStringList problems;
  for (const QJsonValue& value : m_library.value(QStringLiteral("problems")).toArray()) {
    const QJsonObject problem = value.toObject();
    problems << tr("%1: %2 was not loaded: %3")
                    .arg(sheetRulesPlaceName(text(problem, "library")),
                         QFileInfo(text(problem, "file")).fileName(), modelMessage(text(problem, "message")));
  }
  m_problems->setText(problems.join(QLatin1Char('\n')));
  m_problems->setVisible(!problems.isEmpty());
  updateButtons();
  logList();
  logSelection();
}

QString SheetRulesLibraryDialog::shownName(const Row& row) const {
  return cmd::sheetRulesShownName(row.place, row.category, text(row.item, "name"));
}

bool SheetRulesLibraryDialog::listed(const Row& row) const {
  const QString wanted = m_search->text().trimmed();
  if (wanted.isEmpty()) {
    return true;
  }
  const QString material = text(row.item.value(QStringLiteral("material")).toObject(), "name");
  for (const QString& each :
       {text(row.item, "name"), shownName(row), row.category, categoryTitle(row.place, row.category), material}) {
    if (each.contains(wanted, Qt::CaseInsensitive)) {
      return true;
    }
  }
  return false;
}

QTreeWidgetItem* SheetRulesLibraryDialog::addRules(QTreeWidgetItem* under, const Row& row) {
  const QString unit = m_hosts.current().model().lengthUnit();
  const QJsonObject rules = row.item.value(QStringLiteral("rules")).toObject();
  const QJsonObject origin = row.item.value(QStringLiteral("origin")).toObject();
  const auto length = [&rules, &unit](const char* field) {
    const QJsonValue value = rules.value(QLatin1String(field));
    return value.isDouble() ? lengthInUnit(value.toDouble(), unit) : QString();
  };
  const int version = (row.ofDesign() ? origin : row.item).value(QStringLiteral("version")).toInt();
  QString status;
  if (row.ofDesign() && !origin.isEmpty()) {
    status = row.item.contains(QStringLiteral("update"))
                 ? tr("Newer version in %1").arg(sheetRulesPlaceName(text(origin, "library")))
                 : tr("From %1 of %2").arg(text(origin, "name"), sheetRulesPlaceName(text(origin, "library")));
  } else if (row.place == kBuiltIn) {
    status = tr("Read only");
  }
  auto* made = new QTreeWidgetItem(
      under, {shownName(row), length("thickness"), length("bend_radius"),
              rules.isEmpty() ? QString() : cmd::sheetRulesAllowanceText(rules),
              text(row.item.value(QStringLiteral("material")).toObject(), "name"),
              version > 0 ? QString::number(version) : QString(), status});
  if (row.place == kBuiltIn) {
    made->setIcon(0, themeIcon(QStringLiteral("lock")));
    made->setToolTip(0, tr("Built-in rules cannot be changed: duplicate them to edit a copy"));
  }
  return made;
}

void SheetRulesLibraryDialog::addPlace(const QString& place, const QJsonArray& items) {
  QVector<Row> rows;
  for (const QJsonValue& value : items) {
    Row row;
    row.place = place;
    row.item = value.toObject();
    row.category = text(row.item, "category");
    if (listed(row)) {
      rows.append(row);
    }
  }
  const auto heading = [this](QTreeWidgetItem* under, const QString& title, const QString& key, const Row& row) {
    auto* made = under == nullptr ? new QTreeWidgetItem(m_tree, {title}) : new QTreeWidgetItem(under, {title});
    made->setFirstColumnSpanned(true);
    made->setData(0, kKeyRole, key);
    m_rows.insert(key, row);
    return made;
  };
  Row placeRow;
  placeRow.place = place;
  placeRow.heading = true;
  QTreeWidgetItem* top =
      heading(nullptr, placeHeading(place == kBuiltIn ? QStringLiteral("mitcad") : place, static_cast<int>(rows.size())),
              placeKey(place), placeRow);
  QFont bold = top->font(0);
  bold.setBold(true);
  top->setFont(0, bold);
  // The query's order: by category, those without one first, then by name.
  QHash<QString, QTreeWidgetItem*> categories;
  for (const Row& row : std::as_const(rows)) {
    QTreeWidgetItem* under = top;
    if (!row.category.isEmpty()) {
      under = categories.value(row.category);
      if (under == nullptr) {
        Row group;
        group.place = place;
        group.category = row.category;
        group.categoryHeading = true;
        under = heading(top, categoryTitle(place, row.category), categoryKey(place, row.category), group);
        under->setForeground(0, themeColor(ColorRole::TextSecondary, m_tree->palette()));
        categories.insert(row.category, under);
      }
    }
    const QString key = rulesKey(place, text(row.item, place == kDesign ? "feature" : "id"));
    QTreeWidgetItem* made = addRules(under, row);
    made->setData(0, kKeyRole, key);
    m_rows.insert(key, row);
  }
}

void SheetRulesLibraryDialog::showList() {
  m_building = true;
  m_tree->clear();
  m_rows.clear();
  if (m_hosts.onDesign()) {
    addPlace(kDesign, m_library.value(QStringLiteral("design")).toArray());
  }
  for (const QJsonValue& value : m_library.value(QStringLiteral("places")).toArray()) {
    const QJsonObject place = value.toObject();
    const QString library = text(place, "library");
    if (library != kProject || inProject()) {
      addPlace(library, place.value(QStringLiteral("rules")).toArray());
    }
  }
  m_tree->expandAll();
  // The row selected before, as long as it is listed.
  if (!m_rows.contains(m_current)) {
    m_current.clear();
  }
  for (QTreeWidgetItemIterator each(m_tree); !m_current.isEmpty() && *each != nullptr; ++each) {
    if ((*each)->data(0, kKeyRole).toString() == m_current) {
      m_tree->setCurrentItem(*each);
      m_tree->scrollToItem(*each);
      break;
    }
  }
  if (m_current.isEmpty()) {
    m_tree->setCurrentItem(nullptr);
  }
  m_building = false;
}

void SheetRulesLibraryDialog::showUpdates() {
  m_updatesPart->setVisible(m_hosts.onDesign());
  m_updates->clear();
  for (const QJsonValue& value : m_library.value(QStringLiteral("design")).toArray()) {
    const QJsonObject own = value.toObject();
    const QJsonObject update = own.value(QStringLiteral("update")).toObject();
    if (update.isEmpty()) {
      continue;
    }
    auto* item = new QTreeWidgetItem(
        m_updates,
        {text(own, "name"),
         tr("%1 (%2)").arg(text(update, "name"), sheetRulesPlaceName(text(update, "library"))),
         tr("%1 to %2")
             .arg(own.value(QStringLiteral("origin")).toObject().value(QStringLiteral("version")).toInt())
             .arg(update.value(QStringLiteral("version")).toInt())});
    item->setData(0, kKeyRole, text(own, "feature"));
  }
}

SheetRulesLibraryDialog::Row SheetRulesLibraryDialog::selected() const { return m_rows.value(m_current); }

void SheetRulesLibraryDialog::updateButtons() {
  const Row row = selected();
  const bool library = row.isRules() && !row.ofDesign();
  m_edit->setEnabled(row.isRules() && row.place != kBuiltIn);
  m_rename->setEnabled(row.isRules() && row.writable());
  m_duplicate->setEnabled(library);
  m_delete->setEnabled(row.isRules() && row.writable());
  // To the other libraries: none for My library's outside a project.
  m_copy->setEnabled(row.isRules() && (row.place != kUser || inProject()));
  m_detach->setVisible(m_hosts.onDesign());
  m_detach->setEnabled(row.isRules() && row.ofDesign() && row.item.value(QStringLiteral("origin")).isObject());
  // A design's rules go to a library first.
  bool any = library;
  for (const Row& each : std::as_const(m_rows)) {
    any = any || (each.isRules() && !each.ofDesign() && each.place == row.place &&
                  (row.heading || (row.categoryHeading && each.category == row.category)));
  }
  m_export->setEnabled(any);
  m_folder->setEnabled(row.writable());
  const bool chosen = !m_updates->selectedItems().isEmpty();
  m_update->setEnabled(chosen);
  m_updateAll->setEnabled(m_updates->topLevelItemCount() > 0);
  m_keep->setEnabled(chosen);
}

void SheetRulesLibraryDialog::logList() const {
  // `Sheet rules library: This design: SheetRules1 | My library: Press [Shop
  // 1.5 v2]; Loose v1 | Built-in: 12 rules | 1 not loaded | 1 update(s)`,
  // as listed; the built-in ones by their number.
  QStringList places;
  for (int i = 0; i < m_tree->topLevelItemCount(); ++i) {
    const QTreeWidgetItem* top = m_tree->topLevelItem(i);
    const QString place = m_rows.value(top->data(0, kKeyRole).toString()).place;
    const auto name = [this](const QTreeWidgetItem* item) {
      const Row row = m_rows.value(item->data(0, kKeyRole).toString());
      const QString shown = text(row.item, "name");
      const QJsonObject origin = row.item.value(QStringLiteral("origin")).toObject();
      if (!row.ofDesign()) {
        return QStringLiteral("%1 v%2").arg(shown).arg(row.item.value(QStringLiteral("version")).toInt());
      }
      return origin.isEmpty() ? shown
                              : QStringLiteral("%1 from %2 v%3")
                                    .arg(shown, text(origin, "library"))
                                    .arg(origin.value(QStringLiteral("version")).toInt());
    };
    QStringList shown;
    int count = 0;
    for (int j = 0; j < top->childCount(); ++j) {
      const QTreeWidgetItem* child = top->child(j);
      if (child->childCount() == 0) {
        shown << name(child);
        ++count;
        continue;
      }
      QStringList group;
      for (int k = 0; k < child->childCount(); ++k) {
        group << name(child->child(k));
        ++count;
      }
      shown << QStringLiteral("%1 [%2]").arg(m_rows.value(child->data(0, kKeyRole).toString()).category,
                                             group.join(QStringLiteral(", ")));
    }
    places << QStringLiteral("%1: %2").arg(placeLog(place), place == kBuiltIn ? QStringLiteral("%1 rules").arg(count)
                                                            : shown.isEmpty() ? QStringLiteral("none")
                                                                              : shown.join(QStringLiteral("; ")));
  }
  if (const qsizetype problems = m_library.value(QStringLiteral("problems")).toArray().size(); problems > 0) {
    places << QStringLiteral("%1 not loaded").arg(problems);
  }
  if (const int updates = m_updates->topLevelItemCount(); updates > 0) {
    places << QStringLiteral("%1 update(s)").arg(updates);
  }
  qDebug().noquote() << QStringLiteral("Sheet rules library: %1").arg(places.join(QStringLiteral(" | ")));
}

void SheetRulesLibraryDialog::logSelection() const {
  // `Sheet rules library selected: My library / Press / Shop 1.5`, or none.
  const Row row = selected();
  QStringList path;
  if (!row.place.isEmpty()) {
    path << placeLog(row.place);
    if (!row.category.isEmpty()) {
      path << row.category;
    }
    if (row.isRules()) {
      path << text(row.item, "name");
    }
  }
  qDebug().noquote() << QStringLiteral("Sheet rules library selected: %1")
                            .arg(path.isEmpty() ? QStringLiteral("none") : path.join(QStringLiteral(" / ")));
}

void SheetRulesLibraryDialog::askChanged() {
  const Row row = selected();
  const QJsonObject update = row.item.value(QStringLiteral("update")).toObject();
  if (!row.ofDesign() || update.isEmpty() || !isVisible()) {
    return;
  }
  const QString feature = text(row.item, "feature");
  const QString asked =
      feature + QLatin1Char(' ') + QString::number(update.value(QStringLiteral("version")).toInt());
  if (m_asked.contains(asked)) {
    return;
  }
  m_asked.insert(asked);
  qDebug().noquote() << QStringLiteral("Sheet rules library changed: %1").arg(text(row.item, "name"));
  QMessageBox box(QMessageBox::Question, tr("Changed in the Library"),
                  tr("%1 was changed in %2. Use the changes or keep this design's settings?")
                      .arg(text(update, "name"), sheetRulesPlaceName(text(update, "library"))),
                  QMessageBox::NoButton, this);
  QPushButton* use = box.addButton(tr("&Use the Changes"), QMessageBox::AcceptRole);
  QPushButton* keep = box.addButton(tr("&Keep This Design's Settings"), QMessageBox::RejectRole);
  box.setDefaultButton(keep);
  box.setEscapeButton(keep);
  prepareModal(&box);
  execDialog(&box);
  const bool take = box.clickedButton() == use;
  run({{QStringLiteral("cmd"),
        take ? QStringLiteral("sheet_rules_library.update") : QStringLiteral("sheet_rules_library.keep")},
       {QStringLiteral("features"), QJsonArray{feature}}});
}

QString SheetRulesLibraryDialog::targetPlace(QPushButton* button, const QString& logName) {
  const Row row = selected();
  if (row.writable()) {
    return row.place;
  }
  return choosePlaceAmong(button, logName, writablePlaces(false, inProject()), kUser);
}

bool SheetRulesLibraryDialog::openForm(const QString& title, const QString& place, const QJsonObject& item) {
  const CommandContext& model = m_hosts.current().model();
  SheetRulesForm::Setup setup;
  setup.unit = model.lengthUnit();
  setup.millimetres = model.unitMillimetres();
  for (const QJsonValue& value : m_library.value(QStringLiteral("places")).toArray()) {
    for (const QJsonValue& rules : value.toObject().value(QStringLiteral("rules")).toArray()) {
      const QString category = text(rules.toObject(), "category");
      if (!category.isEmpty() && !setup.categories.contains(category)) {
        setup.categories << category;
      }
    }
  }
  setup.categories.sort(Qt::CaseInsensitive);
  // One entry of each material's name, the nearest place's.
  QSet<QString> names;
  for (const LibraryItem& material : queryPlaceItems(model, QStringLiteral("material"), m_project)) {
    if (names.contains(material.name.toLower()) || setup.materialNames.contains(material.id)) {
      continue;
    }
    names.insert(material.name.toLower());
    setup.materials.append({material.id, material.shownName()});
    setup.materialNames.insert(material.id, material.name);
  }
  std::sort(setup.materials.begin(), setup.materials.end(), [](const auto& a, const auto& b) {
    return a.second.compare(b.second, Qt::CaseInsensitive) < 0;
  });
  setup.bendTable = [&model](const QJsonObject& allowance) {
    try {
      return model.queryObject({{QStringLiteral("query"), QStringLiteral("sheet_bend_table")},
                                {QStringLiteral("allowance"), allowance}});
    } catch (const std::exception& error) {
      return QJsonObject{{QStringLiteral("error"), modelMessage(QString::fromUtf8(error.what()))}};
    }
  };
  setup.save = [this, &place, &item](const QJsonObject& fields) {
    QJsonObject command{{QStringLiteral("library"), place}, {QStringLiteral("rules"), fields}};
    const QString id = text(item, "id");
    if (id.isEmpty()) {
      command.insert(QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.new"));
    } else {
      command.insert(QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.edit"));
      command.insert(QStringLiteral("id"), id);
      command.insert(QStringLiteral("stamp"), item.value(QStringLiteral("stamp")));
    }
    QJsonObject made;
    if (run(command, &made)) {
      if (id.isEmpty()) {
        selectNext(rulesKey(place, text(made, "id")));
      }
      return QString();
    }
    // The form says it; the window behind it need not.
    setMessage(QString());
    return m_refusal.isEmpty() ? tr("The rules were not saved.") : m_refusal;
  };
  SheetRulesForm form(title, item, std::move(setup), this);
  prepareModal(&form);
  return execDialog(&form) == QDialog::Accepted;
}

void SheetRulesLibraryDialog::newRules() {
  const QString place = targetPlace(m_new, QStringLiteral("Sheet rules new in"));
  if (place.isEmpty()) {
    return;
  }
  const Row row = selected();
  // In the selected category, when it is of that place.
  const QJsonObject item{{QStringLiteral("category"), row.place == place ? row.category : QString()},
                         {QStringLiteral("rules"), SheetRulesForm::startingRules()}};
  if (openForm(tr("New Sheet Rules"), place, item)) {
    refresh(); // the new ones selected
  }
}

void SheetRulesLibraryDialog::editRules() {
  const Row row = selected();
  if (!row.isRules() || row.place == kBuiltIn) {
    return;
  }
  if (row.ofDesign()) {
    // The design's own are edited in their panel, Sheet Rules.
    m_document.editFeature(text(row.item, "feature"));
    return;
  }
  openForm(tr("Edit Sheet Rules"), row.place, row.item);
}

void SheetRulesLibraryDialog::renameRules() {
  const Row row = selected();
  if (!row.isRules() || !row.writable()) {
    return;
  }
  bool ok = false;
  const QString name = dialogText(this, tr("Rename"), tr("Name"), text(row.item, "name"), &ok).trimmed();
  if (!ok || name.isEmpty() || name == text(row.item, "name")) {
    return;
  }
  run({{QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.edit")},
       {QStringLiteral("library"), row.place},
       {QStringLiteral("id"), text(row.item, "id")},
       {QStringLiteral("stamp"), row.item.value(QStringLiteral("stamp"))},
       {QStringLiteral("rules"), QJsonObject{{QStringLiteral("name"), name}}}});
}

void SheetRulesLibraryDialog::duplicateRules() {
  const Row row = selected();
  if (!row.isRules() || row.ofDesign()) {
    return;
  }
  // Beside the original; of a built-in one where the user says.
  const QString to = targetPlace(m_duplicate, QStringLiteral("Sheet rules duplicate to"));
  if (to.isEmpty()) {
    return;
  }
  QJsonObject made;
  if (run({{QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.duplicate")},
           {QStringLiteral("library"), row.place},
           {QStringLiteral("id"), text(row.item, "id")},
           {QStringLiteral("to"), to}},
          &made)) {
    selectNext(rulesKey(to, text(made, "id")));
    refresh();
  }
}

void SheetRulesLibraryDialog::deleteRules() {
  const Row row = selected();
  if (!row.isRules() || !row.writable()) {
    return;
  }
  if (sheetQuestion(this, tr("Delete"),
                    tr("Delete %1 from %2? Designs that use the rules keep their copies.")
                        .arg(text(row.item, "name"), sheetRulesPlaceName(row.place)),
                    QMessageBox::Yes | QMessageBox::No, QMessageBox::No) != QMessageBox::Yes) {
    return;
  }
  run({{QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.delete")},
       {QStringLiteral("library"), row.place},
       {QStringLiteral("id"), text(row.item, "id")},
       {QStringLiteral("stamp"), row.item.value(QStringLiteral("stamp"))}});
}

void SheetRulesLibraryDialog::copyRules() {
  const Row row = selected();
  if (!row.isRules()) {
    return;
  }
  QStringList places = writablePlaces(false, inProject());
  places.removeAll(row.place);
  const QString to = choosePlaceAmong(m_copy, QStringLiteral("Sheet rules copy to"), places, kUser);
  if (to.isEmpty()) {
    return;
  }
  const bool done =
      row.ofDesign() ? run({{QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.save")},
                            {QStringLiteral("feature"), text(row.item, "feature")},
                            {QStringLiteral("library"), to}})
                     : run({{QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.duplicate")},
                            {QStringLiteral("library"), row.place},
                            {QStringLiteral("id"), text(row.item, "id")},
                            {QStringLiteral("to"), to}});
  if (done) {
    setMessage(tr("Copied %1 to %2.").arg(shownName(row), sheetRulesPlaceName(to)));
  }
}

void SheetRulesLibraryDialog::detachRules() {
  const Row row = selected();
  if (row.isRules() && row.ofDesign()) {
    run({{QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.detach")},
         {QStringLiteral("feature"), text(row.item, "feature")}});
  }
}

void SheetRulesLibraryDialog::exportRules() {
  const Row row = selected();
  if (row.place.isEmpty() || row.ofDesign()) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.export")},
                      {QStringLiteral("library"), row.place}};
  QString name = sheetRulesPlaceName(row.place);
  if (row.isRules()) {
    name = shownName(row);
    command.insert(QStringLiteral("ids"), QJsonArray{text(row.item, "id")});
  } else {
    // What the list shows of the place or the category, in its order.
    QJsonArray ids;
    for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
      const Row each = m_rows.value((*it)->data(0, kKeyRole).toString());
      if (each.isRules() && each.place == row.place && (row.heading || each.category == row.category)) {
        ids.append(text(each.item, "id"));
      }
    }
    command.insert(QStringLiteral("ids"), ids);
    if (row.categoryHeading) {
      name = categoryTitle(row.place, row.category);
    }
  }
  static const QRegularExpression unfit(QStringLiteral(R"([\\/:*?"<>|])"));
  const QString path = dialogSaveFileName(this, tr("Export Sheet Rules"),
                                          name.replace(unfit, QStringLiteral("-")) + QStringLiteral(".json"),
                                          tr("Sheet rules (*.json)"));
  if (path.isEmpty()) {
    return;
  }
  command.insert(QStringLiteral("path"), path);
  QJsonObject written;
  if (run(command, &written)) {
    setMessage(tr("Exported %n sheet rule set(s).", nullptr, written.value(QStringLiteral("count")).toInt()));
  }
}

void SheetRulesLibraryDialog::importRules() {
  const QString place = targetPlace(m_import, QStringLiteral("Sheet rules import into"));
  if (place.isEmpty()) {
    return;
  }
  const QString title = tr("Import Sheet Rules");
  const QString path = dialogOpenFileName(this, title, QString(), tr("Sheet rules (*.json)"));
  if (path.isEmpty()) {
    return;
  }
  // The clashes first: one choice for the whole file.
  QJsonObject plan;
  try {
    plan = m_hosts.current().model().queryObject(
        withProject({{QStringLiteral("query"), QStringLiteral("sheet_rules_library_import")},
                     {QStringLiteral("library"), place},
                     {QStringLiteral("path"), path}}));
  } catch (const std::exception& error) {
    const QString why = modelMessage(QString::fromUtf8(error.what()));
    qDebug().noquote() << QStringLiteral("Sheet rules library import refused: %1").arg(logname::text(why));
    sheetWarning(this, title, tr("Nothing was imported: %1").arg(why));
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.import")},
                      {QStringLiteral("library"), place},
                      {QStringLiteral("path"), path}};
  const int clashes = static_cast<int>(plan.value(QStringLiteral("clashes")).toArray().size());
  if (clashes > 0) {
    qDebug().noquote() << QStringLiteral("Sheet rules library import asked: %1 clash(es)").arg(clashes);
    QMessageBox ask(QMessageBox::Question, title,
                    tr("%1 already has %n of the file's sheet rules with other values. Keep the existing ones, "
                       "replace them with the file's, or keep both?",
                       nullptr, clashes)
                        .arg(sheetRulesPlaceName(place)),
                    QMessageBox::Cancel, this);
    const std::pair<QPushButton*, const char*> answers[] = {
        {ask.addButton(tr("Keep Existing"), QMessageBox::AcceptRole), "keep_existing"},
        {ask.addButton(tr("Replace"), QMessageBox::AcceptRole), "replace"},
        {ask.addButton(tr("Keep Both"), QMessageBox::AcceptRole), "keep_both"}};
    prepareModal(&ask);
    execDialog(&ask);
    for (const auto& [button, answer] : answers) {
      if (ask.clickedButton() == button) {
        command.insert(QStringLiteral("clashes"), QLatin1String(answer));
      }
    }
    if (!command.contains(QStringLiteral("clashes"))) {
      return;
    }
  }
  QJsonObject done;
  if (run(command, &done)) {
    const int added = static_cast<int>(done.value(QStringLiteral("added")).toArray().size() +
                                       done.value(QStringLiteral("replaced")).toArray().size());
    setMessage(tr("Imported %n sheet rule set(s).", nullptr, added));
  }
}

void SheetRulesLibraryDialog::showFolder() {
  const QString place = selected().place;
  for (const QJsonValue& value : m_library.value(QStringLiteral("places")).toArray()) {
    const QJsonObject each = value.toObject();
    const QString folder = text(each, "folder");
    if (text(each, "library") == place && !folder.isEmpty()) {
      QDir().mkpath(folder);
      QDesktopServices::openUrl(QUrl::fromLocalFile(folder));
    }
  }
}

QJsonArray SheetRulesLibraryDialog::selectedUpdates() const {
  QJsonArray features;
  for (const QTreeWidgetItem* item : m_updates->selectedItems()) {
    features.append(item->data(0, kKeyRole).toString());
  }
  return features;
}

void SheetRulesLibraryDialog::takeUpdates(bool all) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.update")}};
  if (!all) {
    command.insert(QStringLiteral("features"), selectedUpdates());
  }
  run(command);
}

void SheetRulesLibraryDialog::keepUpdates() {
  run({{QStringLiteral("cmd"), QStringLiteral("sheet_rules_library.keep")},
       {QStringLiteral("features"), selectedUpdates()}});
}

} // namespace mitcad
